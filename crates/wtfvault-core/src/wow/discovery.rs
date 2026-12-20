use crate::config::AppConfig;
use crate::error::Result;
use crate::lua_parser::parser::{parse_saved_variables, LuaValue};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const KNOWN_FLAVORS: &[(&str, &str)] = &[
    ("_retail_", "Retail (Midnight)"),
    ("_ptr_", "Retail PTR"),
    ("_xptr_", "Retail XPTR"),
    ("_classic_", "Classic Progression"),
    ("_classic_era_", "Classic Era"),
    ("_anniversary_", "Classic Anniversary"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlavorInfo {
    pub id: String,
    pub display_name: String,
    pub path: PathBuf,
    pub account_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionIntegrity {
    pub populated: bool,
    pub addon_version: Option<String>,
    pub last_saved_utc: Option<i64>,
    pub client_build: Option<String>,
    pub interface_version: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedVarFileInfo {
    pub name: String,
    pub rel_path: String,
    pub bytes: u64,
    pub modified_utc: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterSummary {
    pub name: String,
    pub realm: String,
    pub class_file: Option<String>,
    pub level: Option<u32>,
    pub spec_name: Option<String>,
    pub faction: Option<String>,
    pub last_seen_utc: Option<i64>,
    pub saved_vars_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountSummary {
    pub flavor: String,
    pub account_id: String,
    pub nickname: Option<String>,
    pub path: PathBuf,
    pub characters: Vec<CharacterSummary>,
    pub account_saved_vars: Vec<SavedVarFileInfo>,
    pub total_saved_vars_count: usize,
    pub total_bytes: u64,
    pub companion_integrity: Option<CompanionIntegrity>,
}

pub fn is_excluded_wtf_file(path: &Path) -> bool {
    let name = match path.file_name().and_then(|s| s.to_str()) {
        Some(n) => n,
        None => return true,
    };
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".lua.bak") || lower == "cache.md5" || lower.ends_with(".tmp")
}

pub fn detect_wow_install_roots() -> Vec<PathBuf> {
    let candidates = [
        r"C:Program Files (x86)World of Warcraft",
        r"C:Program FilesWorld of Warcraft",
        r"D:World of Warcraft",
        r"D:GamesWorld of Warcraft",
        r"E:World of Warcraft",
    ];
    candidates
        .iter()
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .collect()
}

pub fn discover_flavors(wow_root: &Path) -> Vec<FlavorInfo> {
    let mut flavors = Vec::new();
    for &(folder, label) in KNOWN_FLAVORS {
        let p = wow_root.join(folder);
        if p.is_dir() && p.join("WTF").is_dir() {
            let acc_dir = p.join("WTF").join("Account");
            let account_count = std::fs::read_dir(&acc_dir)
                .ok()
                .map(|rd| {
                    rd.flatten()
                        .filter(|e| {
                            e.path().is_dir()
                                && e.file_name()
                                    .to_str()
                                    .map(|n| n != "SavedVariables" && !n.starts_with('.'))
                                    .unwrap_or(false)
                        })
                        .count()
                })
                .unwrap_or(0);
            flavors.push(FlavorInfo {
                id: folder.to_string(),
                display_name: label.to_string(),
                path: p,
                account_count,
            });
        }
    }
    flavors
}

fn read_companion_db(
    account_path: &Path,
) -> (
    Option<CompanionIntegrity>,
    BTreeMap<String, (Option<String>, Option<u32>, Option<String>, Option<String>, Option<i64>)>,
) {
    let db_path = account_path.join("SavedVariables").join("WTFVault.lua");
    let raw = match std::fs::read(&db_path).map(|b| String::from_utf8_lossy(&b).into_owned()) {
        Ok(s) => s,
        Err(_) => return (None, BTreeMap::new()),
    };
    let parsed = match parse_saved_variables(&raw) {
        Ok(v) => v,
        Err(_) => return (None, BTreeMap::new()),
    };
    let db = match parsed.get("WTFVaultDB") {
        Some(LuaValue::Table(t)) => t,
        _ => return (None, BTreeMap::new()),
    };

    let integrity = db.get_table("integrity").map(|int_tbl| CompanionIntegrity {
        populated: int_tbl.get_bool("populated").unwrap_or(false),
        addon_version: int_tbl.get_str("addonVersion").map(String::from),
        last_saved_utc: int_tbl.get_number("lastSavedUtc").map(|n| n as i64),
        client_build: int_tbl.get_str("clientBuild").map(String::from),
        interface_version: int_tbl.get_number("interfaceVersion").map(|n| n as i64),
    });

    let mut char_meta = BTreeMap::new();
    if let Some(chars_tbl) = db.get_table("characters") {
        for (_k, val) in &chars_tbl.map {
            if let LuaValue::Table(ct) = val {
                let name = ct.get_str("name").unwrap_or_default();
                let realm = ct.get_str("realm").unwrap_or_default();
                if !name.is_empty() && !realm.is_empty() {
                    let lookup = format!("{}::{}", realm.to_lowercase(), name.to_lowercase());
                    char_meta.insert(
                        lookup,
                        (
                            ct.get_str("classFile").map(String::from),
                            ct.get_number("level").map(|n| n as u32),
                            ct.get_str("specName").map(String::from),
                            ct.get_str("faction").map(String::from),
                            ct.get_number("lastSeenUtc").map(|n| n as i64),
                        ),
                    );
                }
            }
        }
    }

    (integrity, char_meta)
}

fn scan_saved_vars_dir(sv_dir: &Path, rel_prefix: &str) -> Vec<SavedVarFileInfo> {
    let mut files = Vec::new();
    if !sv_dir.is_dir() {
        return files;
    }
    if let Ok(entries) = std::fs::read_dir(sv_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || is_excluded_wtf_file(&path) {
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("lua") {
                continue;
            }
            let name = match path.file_name().and_then(|s| s.to_str()) {
                Some(n) => n.to_string(),
                None => continue,
            };
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let modified_utc = meta.modified().ok().map(DateTime::<Utc>::from);
            files.push(SavedVarFileInfo {
                rel_path: format!("{rel_prefix}/{name}"),
                name,
                bytes: meta.len(),
                modified_utc,
            });
        }
    }
    files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    files
}

pub fn discover_accounts(
    wow_root: &Path,
    flavor: &str,
    config: &AppConfig,
) -> Result<Vec<AccountSummary>> {
    let accounts_root = wow_root.join(flavor).join("WTF").join("Account");
    if !accounts_root.is_dir() {
        return Ok(Vec::new());
    }

    let mut accounts = Vec::new();
    for entry in std::fs::read_dir(&accounts_root)?.flatten() {
        let acc_path = entry.path();
        if !acc_path.is_dir() {
            continue;
        }
        let account_id = match acc_path.file_name().and_then(|s| s.to_str()) {
            Some(n) if n != "SavedVariables" && !n.starts_with('.') => n.to_string(),
            _ => continue,
        };

        let (companion_integrity, char_meta) = read_companion_db(&acc_path);
        let account_saved_vars =
            scan_saved_vars_dir(&acc_path.join("SavedVariables"), "SavedVariables");
        let mut total_saved_vars_count = account_saved_vars.len();
        let mut total_bytes: u64 = account_saved_vars.iter().map(|f| f.bytes).sum();

        let mut characters = Vec::new();
        if let Ok(realm_entries) = std::fs::read_dir(&acc_path) {
            for realm_entry in realm_entries.flatten() {
                let realm_path = realm_entry.path();
                if !realm_path.is_dir() {
                    continue;
                }
                let realm_name = match realm_path.file_name().and_then(|s| s.to_str()) {
                    Some(n) if n != "SavedVariables" && !n.starts_with('.') => n.to_string(),
                    _ => continue,
                };
                if let Ok(char_entries) = std::fs::read_dir(&realm_path) {
                    for char_entry in char_entries.flatten() {
                        let char_path = char_entry.path();
                        if !char_path.is_dir() {
                            continue;
                        }
                        let char_name = match char_path.file_name().and_then(|s| s.to_str()) {
                            Some(n) if !n.starts_with('.') => n.to_string(),
                            _ => continue,
                        };
                        let char_sv = scan_saved_vars_dir(
                            &char_path.join("SavedVariables"),
                            &format!("{realm_name}/{char_name}/SavedVariables"),
                        );
                        let char_bytes: u64 = char_sv.iter().map(|f| f.bytes).sum();
                        total_saved_vars_count += char_sv.len();
                        total_bytes += char_bytes;

                        let lookup =
                            format!("{}::{}", realm_name.to_lowercase(), char_name.to_lowercase());
                        let (class_file, level, spec_name, faction, last_seen_utc) = char_meta
                            .get(&lookup)
                            .cloned()
                            .unwrap_or((None, None, None, None, None));

                        characters.push(CharacterSummary {
                            name: char_name,
                            realm: realm_name.clone(),
                            class_file,
                            level,
                            spec_name,
                            faction,
                            last_seen_utc,
                            saved_vars_count: char_sv.len(),
                            total_bytes: char_bytes,
                        });
                    }
                }
            }
        }

        characters.sort_by(|a, b| a.realm.cmp(&b.realm).then(a.name.cmp(&b.name)));

        accounts.push(AccountSummary {
            flavor: flavor.to_string(),
            nickname: config.nickname_for(flavor, &account_id).map(String::from),
            account_id,
            path: acc_path,
            characters,
            account_saved_vars,
            total_saved_vars_count,
            total_bytes,
            companion_integrity,
        });
    }

    accounts.sort_by(|a, b| a.account_id.cmp(&b.account_id));
    Ok(accounts)
}
