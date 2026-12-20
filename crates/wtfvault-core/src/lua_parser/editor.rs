use crate::error::{Result, VaultError};
use crate::lua_parser::parser::{format_lua_file, parse_saved_variables, LuaTable, LuaValue};
use crate::storage::atomic::atomic_write_bytes;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum ClearScope {
    WholeFile,
    Profile { root_var: String, profile_name: String },
    RootVariable { root_var: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClearSettingsResult {
    pub target_file: PathBuf,
    pub backup_path: PathBuf,
    pub action: String,
}

pub fn clear_addon_settings(
    sv_file_path: &Path,
    rollback_root: &Path,
    scope: ClearScope,
) -> Result<ClearSettingsResult> {
    if !sv_file_path.exists() {
        return Err(VaultError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("SavedVariables file not found: {}", sv_file_path.display()),
        )));
    }

    let ts = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let file_name = sv_file_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown.lua");
    let backup_dir = rollback_root.join(format!("clear_{ts}"));
    std::fs::create_dir_all(&backup_dir)?;
    let backup_path = backup_dir.join(file_name);
    std::fs::copy(sv_file_path, &backup_path)?;

    match scope {
        ClearScope::WholeFile => {
            std::fs::remove_file(sv_file_path)?;
            let bak = sv_file_path.with_extension("lua.bak");
            if bak.exists() {
                let _ = std::fs::remove_file(&bak);
            }
            Ok(ClearSettingsResult {
                target_file: sv_file_path.to_path_buf(),
                backup_path,
                action: format!("Removed {file_name}"),
            })
        }
        ClearScope::RootVariable { root_var } => {
            let content = String::from_utf8_lossy(&std::fs::read(sv_file_path)?).into_owned();
            let mut vars = parse_saved_variables(&content)?;
            vars.remove(&root_var);
            let out = format_lua_file(&vars);
            atomic_write_bytes(sv_file_path, out.as_bytes())?;
            Ok(ClearSettingsResult {
                target_file: sv_file_path.to_path_buf(),
                backup_path,
                action: format!("Cleared root variable {root_var} in {file_name}"),
            })
        }
        ClearScope::Profile {
            root_var,
            profile_name,
        } => {
            let content = String::from_utf8_lossy(&std::fs::read(sv_file_path)?).into_owned();
            let mut vars = parse_saved_variables(&content)?;
            if let Some(LuaValue::Table(root_tbl)) = vars.get_mut(&root_var) {
                if let Some(LuaValue::Table(profs)) = root_tbl.map.get_mut("profiles") {
                    profs.map.remove(&profile_name);
                }
                if let Some(LuaValue::Table(pkeys)) = root_tbl.map.get_mut("profileKeys") {
                    pkeys
                        .map
                        .retain(|_, v| !matches!(v, LuaValue::String(s) if s == &profile_name));
                }
            } else {
                return Err(VaultError::LuaParse(format!(
                    "Root variable '{root_var}' not found in {file_name}"
                )));
            }
            let out = format_lua_file(&vars);
            atomic_write_bytes(sv_file_path, out.as_bytes())?;
            Ok(ClearSettingsResult {
                target_file: sv_file_path.to_path_buf(),
                backup_path,
                action: format!("Cleared profile '{profile_name}' from {root_var}"),
            })
        }
    }
}

pub fn set_restore_pending_sync_cvars(
    wtfvault_db_path: &Path,
    previous_cvars: &BTreeMap<String, String>,
) -> Result<()> {
    let mut vars = if wtfvault_db_path.exists() {
        let raw = std::fs::read_to_string(wtfvault_db_path)?;
        parse_saved_variables(&raw).unwrap_or_default()
    } else {
        BTreeMap::new()
    };

    let mut flag_table = LuaTable::default();
    for (k, v) in previous_cvars {
        flag_table.map.insert(k.clone(), LuaValue::String(v.clone()));
    }

    let db_entry = vars
        .entry("WTFVaultDB".to_string())
        .or_insert_with(|| LuaValue::Table(LuaTable::default()));

    if let LuaValue::Table(db_tbl) = db_entry {
        db_tbl.map.insert(
            "restorePendingSyncCVars".to_string(),
            LuaValue::Table(flag_table),
        );
    }

    let out = format_lua_file(&vars);
    atomic_write_bytes(wtfvault_db_path, out.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn surgical_profile_clear_creates_backup_and_preserves_other_profiles() {
        let dir = tempdir().unwrap();
        let sv = dir.path().join("ElvUI.lua");
        let rollbacks = dir.path().join("rollbacks");
        std::fs::write(
            &sv,
            r#"
ElvDB = {
    ["profileKeys"] = {
        ["Main - Silvermoon"] = "Raid",
        ["Alt - Silvermoon"] = "Default",
    },
    ["profiles"] = {
        ["Default"] = { ["scale"] = 0.7 },
        ["Raid"] = { ["scale"] = 0.65 },
    },
}
"#,
        )
        .unwrap();

        let res = clear_addon_settings(
            &sv,
            &rollbacks,
            ClearScope::Profile {
                root_var: "ElvDB".into(),
                profile_name: "Raid".into(),
            },
        )
        .unwrap();

        assert!(res.backup_path.exists());
        let updated = parse_saved_variables(&std::fs::read_to_string(&sv).unwrap()).unwrap();
        let elv = match updated.get("ElvDB").unwrap() {
            LuaValue::Table(t) => t,
            _ => panic!("expected table"),
        };
        assert!(elv.get_table("profiles").unwrap().get("Raid").is_none());
        assert!(elv.get_table("profiles").unwrap().get("Default").is_some());
        assert!(elv
            .get_table("profileKeys")
            .unwrap()
            .get("Main - Silvermoon")
            .is_none());
        assert_eq!(
            elv.get_table("profileKeys")
                .unwrap()
                .get_str("Alt - Silvermoon"),
            Some("Default")
        );
    }
}
