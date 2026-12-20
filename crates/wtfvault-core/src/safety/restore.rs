use crate::cloud::CloudProvider;
use crate::config::ConfigWtfRestoreMode;
use crate::error::{Result, VaultError};
use crate::lua_parser::editor::set_restore_pending_sync_cvars;
use crate::safety::guards::ProcessChecker;
use crate::storage::atomic::atomic_write_bytes;
use crate::storage::bundle::unpack_bundle_chunks;
use crate::storage::crypto::{sha256_hex, CryptoConfig};
use crate::storage::snapshot::{decode_blob, FileKind, SnapshotManifest};
use crate::wow::config_wtf::{
    merge_portable_config_wtf, parse_config_wtf, serialize_config_wtf, set_sync_cvars_disabled,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreOptions {
    pub config_wtf_mode: ConfigWtfRestoreMode,
    pub override_blizzard_server_sync: bool,
    pub restore_addons: bool,
    pub rollback_retention: usize,
}

impl Default for RestoreOptions {
    fn default() -> Self {
        Self {
            config_wtf_mode: ConfigWtfRestoreMode::PortableOnly,
            override_blizzard_server_sync: false,
            restore_addons: true,
            rollback_retention: 5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackReceipt {
    pub rollback_id: String,
    pub created_utc: DateTime<Utc>,
    pub flavor: String,
    pub account_id: String,
    pub source_manifest_hash: String,
    pub target_flavor_root: PathBuf,
    pub backup_dir: PathBuf,
    pub restored_files: Vec<String>,
    pub backed_up_files: Vec<String>,
}

fn rel_to_path(root: &Path, rel: &str) -> PathBuf {
    let mut p = root.to_path_buf();
    for part in rel.split('/') {
        if !part.is_empty() && part != "." && part != ".." {
            p.push(part);
        }
    }
    p
}

pub async fn restore_snapshot(
    provider: &dyn CloudProvider,
    manifest: &SnapshotManifest,
    wow_root: &Path,
    data_dir: &Path,
    crypto: &CryptoConfig,
    process_checker: &dyn ProcessChecker,
    options: &RestoreOptions,
) -> Result<RollbackReceipt> {
    // Guard 2: Hard-block while WoW is running
    if let Some(proc_name) = process_checker.running_wow_process() {
        return Err(VaultError::WowRunning(proc_name));
    }

    let flavor_root = wow_root.join(&manifest.flavor);
    let job_id = uuid::Uuid::new_v4().to_string();
    let staging_dir = data_dir.join("staging").join(&job_id);
    std::fs::create_dir_all(&staging_dir)?;

    // Step 1 & 2: Download, decode, and verify exact SHA-256 of EVERY file into staging
    let mut verified_files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    if !manifest.chunks.is_empty() {
        // v2 fast chunked tar.zst bundle
        let mut sorted_chunks = manifest.chunks.clone();
        sorted_chunks.sort_by_key(|c| c.index);
        let mut chunks_data = Vec::with_capacity(sorted_chunks.len());
        for chunk in &sorted_chunks {
            let data = provider.download_blob(&chunk.sha256).await?;
            let actual = sha256_hex(&data);
            if actual != chunk.sha256 {
                let _ = std::fs::remove_dir_all(&staging_dir);
                return Err(VaultError::IntegrityMismatch {
                    path: format!("bundle chunk {}", chunk.index),
                    expected: chunk.sha256.clone(),
                    actual,
                });
            }
            chunks_data.push(data);
        }
        let extracted = unpack_bundle_chunks(&chunks_data, manifest.encrypted, crypto)?;
        for (rel_path, entry) in &manifest.files {
            if !options.restore_addons
                && matches!(
                    entry.kind,
                    FileKind::CustomAddon | FileKind::MirrorAddon | FileKind::CustomMedia
                )
            {
                continue;
            }
            let raw = extracted.get(rel_path).ok_or_else(|| {
                VaultError::Cloud(format!("File missing from bundle archive: {rel_path}"))
            })?;
            let actual = sha256_hex(raw);
            if actual != entry.sha256 {
                let _ = std::fs::remove_dir_all(&staging_dir);
                return Err(VaultError::IntegrityMismatch {
                    path: rel_path.clone(),
                    expected: entry.sha256.clone(),
                    actual,
                });
            }
            let staged_path = rel_to_path(&staging_dir, rel_path);
            atomic_write_bytes(&staged_path, raw)?;
            verified_files.insert(rel_path.clone(), raw.clone());
        }
    } else {
        // v1 legacy per-file blobs fallback
        for (rel_path, entry) in &manifest.files {
            if !options.restore_addons
                && matches!(
                    entry.kind,
                    FileKind::CustomAddon | FileKind::MirrorAddon | FileKind::CustomMedia
                )
            {
                continue;
            }
            let encoded = provider.download_blob(&entry.sha256).await?;
            let raw = decode_blob(&encoded, manifest.encrypted, crypto)?;
            let actual = sha256_hex(&raw);
            if actual != entry.sha256 {
                let _ = std::fs::remove_dir_all(&staging_dir);
                return Err(VaultError::IntegrityMismatch {
                    path: rel_path.clone(),
                    expected: entry.sha256.clone(),
                    actual,
                });
            }
            let staged_path = rel_to_path(&staging_dir, rel_path);
            atomic_write_bytes(&staged_path, &raw)?;
            verified_files.insert(rel_path.clone(), raw);
        }
    }

    // Step 3: Snapshot current local files into rollbacks/<ts>_<account>
    let ts = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let safe_acc = manifest.account_id.replace(['#', '/', '\\', ':'], "_");
    let rollback_id = format!("{ts}_{safe_acc}");
    let rollbacks_root = data_dir.join("rollbacks");
    let backup_dir = rollbacks_root.join(&rollback_id);
    let backup_files_dir = backup_dir.join("files");
    std::fs::create_dir_all(&backup_files_dir)?;

    let mut backed_up_files = Vec::new();
    for rel_path in verified_files.keys() {
        let live_path = rel_to_path(&flavor_root, rel_path);
        if live_path.is_file() {
            let dst = rel_to_path(&backup_files_dir, rel_path);
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&live_path, &dst)?;
            backed_up_files.push(rel_path.clone());
        }
    }

    // Step 4: Apply staged files atomically (with Config.wtf split & optional sync CVar handoff)
    let mut restored_files = Vec::new();
    let mut pending_sync_cvars: Option<BTreeMap<String, String>> = None;

    for (rel_path, raw) in &verified_files {
        let live_path = rel_to_path(&flavor_root, rel_path);
        let entry = &manifest.files[rel_path];

        if entry.kind == FileKind::ConfigWtf {
            let backup_cfg = parse_config_wtf(&String::from_utf8_lossy(raw));
            let mut final_cfg = match options.config_wtf_mode {
                ConfigWtfRestoreMode::FullExact => backup_cfg,
                ConfigWtfRestoreMode::PortableOnly => {
                    let existing = std::fs::read_to_string(&live_path)
                        .ok()
                        .map(|s| parse_config_wtf(&s));
                    merge_portable_config_wtf(existing.as_ref(), &backup_cfg)
                }
            };
            if options.override_blizzard_server_sync {
                pending_sync_cvars = Some(set_sync_cvars_disabled(&mut final_cfg));
            }
            let out = serialize_config_wtf(&final_cfg);
            atomic_write_bytes(&live_path, out.as_bytes())?;
        } else {
            atomic_write_bytes(&live_path, raw)?;
        }
        restored_files.push(rel_path.clone());
    }

    if let Some(prev_cvars) = pending_sync_cvars {
        let wtfvault_db = flavor_root
            .join("WTF")
            .join("Account")
            .join(&manifest.account_id)
            .join("SavedVariables")
            .join("WTFVault.lua");
        let _ = set_restore_pending_sync_cvars(&wtfvault_db, &prev_cvars);
    }

    // Step 5: Remove stale *.lua.bak and cache.md5 inside restored account
    let account_dir = flavor_root
        .join("WTF")
        .join("Account")
        .join(&manifest.account_id);
    if account_dir.is_dir() {
        for entry in WalkDir::new(&account_dir).into_iter().filter_map(|e| e.ok()) {
            let p = entry.path();
            if p.is_file() {
                if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                    let lower = name.to_ascii_lowercase();
                    if lower.ends_with(".lua.bak") || lower == "cache.md5" {
                        let _ = std::fs::remove_file(p);
                    }
                }
            }
        }
    }

    // Step 6: Write receipt & clean staging
    let receipt = RollbackReceipt {
        rollback_id,
        created_utc: Utc::now(),
        flavor: manifest.flavor.clone(),
        account_id: manifest.account_id.clone(),
        source_manifest_hash: manifest.manifest_hash.clone(),
        target_flavor_root: flavor_root,
        backup_dir: backup_dir.clone(),
        restored_files,
        backed_up_files,
    };
    let receipt_bytes = serde_json::to_vec_pretty(&receipt)?;
    atomic_write_bytes(&backup_dir.join("receipt.json"), &receipt_bytes)?;
    let _ = std::fs::remove_dir_all(&staging_dir);
    let _ = prune_rollbacks(&rollbacks_root, options.rollback_retention);

    Ok(receipt)
}

pub fn list_rollbacks(data_dir: &Path) -> Result<Vec<RollbackReceipt>> {
    let root = data_dir.join("rollbacks");
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut receipts = Vec::new();
    for entry in std::fs::read_dir(&root)?.flatten() {
        let receipt_path = entry.path().join("receipt.json");
        if receipt_path.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&receipt_path) {
                if let Ok(r) = serde_json::from_str::<RollbackReceipt>(&raw) {
                    receipts.push(r);
                }
            }
        }
    }
    receipts.sort_by(|a, b| b.created_utc.cmp(&a.created_utc));
    Ok(receipts)
}

pub fn undo_rollback(
    data_dir: &Path,
    rollback_id: &str,
    process_checker: &dyn ProcessChecker,
) -> Result<RollbackReceipt> {
    if let Some(proc_name) = process_checker.running_wow_process() {
        return Err(VaultError::WowRunning(proc_name));
    }

    let backup_dir = data_dir.join("rollbacks").join(rollback_id);
    let receipt_path = backup_dir.join("receipt.json");
    if !receipt_path.is_file() {
        return Err(VaultError::Rollback(format!(
            "Rollback '{rollback_id}' not found"
        )));
    }
    let receipt: RollbackReceipt =
        serde_json::from_str(&std::fs::read_to_string(&receipt_path)?)?;
    let files_dir = backup_dir.join("files");

    // Restore files that existed before the restore
    for rel in &receipt.backed_up_files {
        let src = rel_to_path(&files_dir, rel);
        let dst = rel_to_path(&receipt.target_flavor_root, rel);
        if src.is_file() {
            let bytes = std::fs::read(&src)?;
            atomic_write_bytes(&dst, &bytes)?;
        }
    }

    // Remove newly added files that didn't exist before the restore
    for rel in &receipt.restored_files {
        if !receipt.backed_up_files.contains(rel) {
            let dst = rel_to_path(&receipt.target_flavor_root, rel);
            if dst.is_file() {
                let _ = std::fs::remove_file(&dst);
            }
        }
    }

    Ok(receipt)
}

pub fn prune_rollbacks(rollbacks_root: &Path, keep: usize) -> Result<()> {
    if !rollbacks_root.is_dir() {
        return Ok(());
    }
    let mut dirs: Vec<(DateTime<Utc>, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(rollbacks_root)?.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let receipt_path = p.join("receipt.json");
        if receipt_path.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&receipt_path) {
                if let Ok(r) = serde_json::from_str::<RollbackReceipt>(&raw) {
                    dirs.push((r.created_utc, p));
                }
            }
        }
    }
    dirs.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old_dir) in dirs.into_iter().skip(keep) {
        let _ = std::fs::remove_dir_all(old_dir);
    }
    Ok(())
}
