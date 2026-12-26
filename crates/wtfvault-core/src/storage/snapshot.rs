use crate::config::{AddOnsSyncMode, AppConfig};
use crate::error::{Result, VaultError};
use crate::lua_parser::parser::{parse_saved_variables, LuaValue};
use crate::storage::bundle::BundleChunk;
use crate::storage::crypto::{
    compress_zstd, decompress_zstd, decrypt_bytes, encrypt_bytes, sha256_hex, CryptoConfig,
};
use crate::wow::addons::{scan_addons_dir, AddOnClassification, AddOnInfo};
use crate::wow::discovery::is_excluded_wtf_file;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    ConfigWtf,
    AccountSavedVar,
    CharacterSavedVar,
    AccountWtf,
    CharacterWtf,
    CustomAddon,
    MirrorAddon,
    CustomMedia,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestFileEntry {
    pub rel_path: String,
    pub sha256: String,
    pub uncompressed_bytes: u64,
    pub kind: FileKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotManifest {
    pub schema_version: u32,
    pub flavor: String,
    pub account_id: String,
    pub machine_id: String,
    pub machine_name: String,
    pub created_utc: DateTime<Utc>,
    pub addons_sync_mode: AddOnsSyncMode,
    pub encrypted: bool,
    pub saved_vars_count: usize,
    pub total_uncompressed_bytes: u64,
    pub companion_populated: bool,
    pub files: BTreeMap<String, ManifestFileEntry>,
    pub addons_manifest: Vec<AddOnInfo>,
    #[serde(default)]
    pub chunks: Vec<BundleChunk>,
    pub manifest_hash: String,
}

impl SnapshotManifest {
    pub fn blob_remote_path(sha256: &str) -> String {
        let prefix = &sha256[..2.min(sha256.len())];
        format!("blobs/{prefix}/{sha256}.zst")
    }

    pub fn compute_content_hash(&self) -> String {
        let mut buf = String::new();
        for (path, entry) in &self.files {
            buf.push_str(path);
            buf.push(':');
            buf.push_str(&entry.sha256);
            buf.push('\n');
        }
        sha256_hex(buf.as_bytes())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotHistoryEntry {
    pub manifest_path: String,
    pub manifest_hash: String,
    pub created_utc: DateTime<Utc>,
    pub machine_name: String,
    pub saved_vars_count: usize,
    pub total_uncompressed_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountIndexEntry {
    pub flavor: String,
    pub account_id: String,
    pub nickname: Option<String>,
    pub latest_manifest_path: String,
    pub latest_manifest_hash: String,
    pub last_updated_utc: DateTime<Utc>,
    pub source_machine_id: String,
    pub source_machine_name: String,
    pub saved_vars_count: usize,
    pub total_uncompressed_bytes: u64,
    pub companion_populated: bool,
    pub addon_names: Vec<String>,
    pub history: Vec<SnapshotHistoryEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CloudIndex {
    pub schema_version: u32,
    pub updated_utc: DateTime<Utc>,
    pub accounts: BTreeMap<String, AccountIndexEntry>,
}

impl CloudIndex {
    pub fn new() -> Self {
        Self {
            schema_version: 1,
            updated_utc: Utc::now(),
            accounts: BTreeMap::new(),
        }
    }
}

#[derive(Debug)]
pub struct BuiltSnapshot {
    pub manifest: SnapshotManifest,
    pub raw_files: BTreeMap<String, Vec<u8>>,
}

pub fn encode_blob(raw: &[u8], crypto: &CryptoConfig) -> Result<Vec<u8>> {
    let compressed = compress_zstd(raw, 3)?;
    if let Some(pass) = crypto.passphrase.as_deref().filter(|p| !p.is_empty()) {
        encrypt_bytes(&compressed, pass)
    } else {
        Ok(compressed)
    }
}

pub fn decode_blob(encoded: &[u8], encrypted: bool, crypto: &CryptoConfig) -> Result<Vec<u8>> {
    let compressed = if encrypted {
        let pass = crypto
            .passphrase
            .as_deref()
            .filter(|p| !p.is_empty())
            .ok_or_else(|| VaultError::Crypto("E2EE passphrase required to decrypt snapshot".into()))?;
        decrypt_bytes(encoded, pass)?
    } else {
        encoded.to_vec()
    };
    decompress_zstd(&compressed)
}

fn normalize_rel_path(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn add_file(
    flavor_root: &Path,
    abs_path: &Path,
    kind: FileKind,
    files: &mut BTreeMap<String, ManifestFileEntry>,
    raw_files: &mut BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    let rel = abs_path
        .strip_prefix(flavor_root)
        .map_err(|e| VaultError::Io(std::io::Error::new(std::io::ErrorKind::InvalidInput, e)))?;
    let rel_str = normalize_rel_path(rel);
    let data = std::fs::read(abs_path)?;
    let hash = sha256_hex(&data);
    let len = data.len() as u64;
    files.insert(
        rel_str.clone(),
        ManifestFileEntry {
            rel_path: rel_str.clone(),
            sha256: hash,
            uncompressed_bytes: len,
            kind,
        },
    );
    raw_files.insert(rel_str, data);
    Ok(())
}

fn check_companion_populated(account_dir: &Path) -> bool {
    let db_path = account_dir.join("SavedVariables").join("WTFVault.lua");
    let Ok(raw_bytes) = std::fs::read(&db_path) else {
        return false;
    };
    let raw = String::from_utf8_lossy(&raw_bytes);
    let Ok(vars) = parse_saved_variables(&raw) else {
        return false;
    };
    match vars.get("WTFVaultDB") {
        Some(LuaValue::Table(t)) => t
            .get_table("integrity")
            .and_then(|i| i.get_bool("populated"))
            .unwrap_or(false),
        _ => false,
    }
}

pub fn build_local_snapshot(
    wow_root: &Path,
    flavor: &str,
    account_id: &str,
    config: &AppConfig,
    encrypted: bool,
) -> Result<BuiltSnapshot> {
    let flavor_root = wow_root.join(flavor);
    let account_dir = flavor_root.join("WTF").join("Account").join(account_id);
    if !account_dir.is_dir() {
        return Err(VaultError::AccountNotFound(format!(
            "{flavor}/{account_id} at {}",
            account_dir.display()
        )));
    }

    let mut files = BTreeMap::new();
    let mut raw_files = BTreeMap::new();

    let scope = &config.backup_scope;

    // 1. Config.wtf
    let config_wtf = flavor_root.join("WTF").join("Config.wtf");
    if scope.wow_settings && config_wtf.is_file() {
        add_file(
            &flavor_root,
            &config_wtf,
            FileKind::ConfigWtf,
            &mut files,
            &mut raw_files,
        )?;
    }

    // 2. Account WTF tree (excluding .lua.bak and cache.md5)
    let mut saved_vars_count = 0usize;
    for entry in WalkDir::new(&account_dir).into_iter() {
        let entry = entry.map_err(std::io::Error::from)?;
        let path = entry.path();
        if !path.is_file() || is_excluded_wtf_file(path) {
            continue;
        }
        let rel_to_acc = path.strip_prefix(&account_dir).unwrap_or(path);
        let rel_str = normalize_rel_path(rel_to_acc);
        let fname_lower = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_keybind_or_macro = fname_lower == "bindings-cache.wtf" || fname_lower == "macros-cache.txt";
        let is_companion_db = fname_lower == "wtfvault.lua";

        let kind = if rel_str.starts_with("SavedVariables/") && rel_str.ends_with(".lua") {
            if !(scope.addon_settings || (is_companion_db && scope.character_stats_and_data)) {
                continue;
            }
            saved_vars_count += 1;
            FileKind::AccountSavedVar
        } else if rel_str.contains("/SavedVariables/") && rel_str.ends_with(".lua") {
            if !(scope.addon_settings || (is_companion_db && scope.character_stats_and_data)) {
                continue;
            }
            saved_vars_count += 1;
            FileKind::CharacterSavedVar
        } else if rel_str.matches('/').count() >= 2 {
            if is_keybind_or_macro {
                if !scope.keybinds_and_macros {
                    continue;
                }
            } else if !(scope.character_stats_and_data || scope.wow_settings) {
                continue;
            }
            FileKind::CharacterWtf
        } else {
            if is_keybind_or_macro {
                if !scope.keybinds_and_macros {
                    continue;
                }
            } else if !scope.wow_settings {
                continue;
            }
            FileKind::AccountWtf
        };
        add_file(&flavor_root, path, kind, &mut files, &mut raw_files)?;
    }

    // 3. Interface/AddOns (Hybrid or FullMirror) + Custom media
    let addons_scan = scan_addons_dir(&flavor_root);
    let addons_dir = flavor_root.join("Interface").join("AddOns");
    if scope.addons_files {
    for addon in &addons_scan.addons {
        let include_files = match config.addons_sync_mode {
            AddOnsSyncMode::FullMirror => true,
            AddOnsSyncMode::Hybrid => addon.classification == AddOnClassification::Custom,
        };
        if include_files {
            let folder_path = addons_dir.join(&addon.folder_name);
            let kind = if config.addons_sync_mode == AddOnsSyncMode::FullMirror {
                FileKind::MirrorAddon
            } else {
                FileKind::CustomAddon
            };
            for entry in WalkDir::new(&folder_path)
                .into_iter()
                .filter_entry(|e| e.file_name().to_str() != Some(".git"))

            {
        let entry = entry.map_err(std::io::Error::from)?;
                let p = entry.path();
                if p.is_file() {
                    add_file(&flavor_root, p, kind, &mut files, &mut raw_files)?;
                }
            }
        }
    }

    for media_dir in &addons_scan.custom_media_paths {
        for entry in WalkDir::new(media_dir).into_iter() {
        let entry = entry.map_err(std::io::Error::from)?;
            let p = entry.path();
            if p.is_file() {
                add_file(
                    &flavor_root,
                    p,
                    FileKind::CustomMedia,
                    &mut files,
                    &mut raw_files,
                )?;
            }
        }
    }

    }

    let total_uncompressed_bytes: u64 = files.values().map(|f| f.uncompressed_bytes).sum();
    let companion_populated = check_companion_populated(&account_dir);

    let mut manifest = SnapshotManifest {
        schema_version: 1,
        flavor: flavor.to_string(),
        account_id: account_id.to_string(),
        machine_id: config.machine_id.clone(),
        machine_name: config.machine_name.clone(),
        created_utc: Utc::now(),
        addons_sync_mode: config.addons_sync_mode,
        encrypted,
        saved_vars_count,
        total_uncompressed_bytes,
        companion_populated,
        files,
        addons_manifest: addons_scan.addons,
        chunks: Vec::new(),
        manifest_hash: String::new(),
    };
    manifest.manifest_hash = manifest.compute_content_hash();

    Ok(BuiltSnapshot {
        manifest,
        raw_files,
    })
}

pub fn account_dir_path(wow_root: &Path, flavor: &str, account_id: &str) -> PathBuf {
    wow_root.join(flavor).join("WTF").join("Account").join(account_id)
}
