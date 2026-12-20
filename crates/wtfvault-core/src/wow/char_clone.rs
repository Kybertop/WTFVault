use crate::error::{Result, VaultError};
use crate::safety::guards::ProcessChecker;
use crate::storage::atomic::atomic_write_bytes;
use crate::wow::discovery::is_excluded_wtf_file;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const PER_CHAR_FILES: &[&str] = &[
    "AddOns.txt",
    "bindings-cache.wtf",
    "chat-cache.txt",
    "config-cache.wtf",
    "layout-local.txt",
    "macros-cache.txt",
    "edit-mode-cache-character.txt",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharCloneResult {
    pub source: String,
    pub target: String,
    pub copied_files: usize,
    pub updated_profile_addons: Vec<String>,
    pub rollback_dir: PathBuf,
}

fn lua_escape_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn profile_key_variants(char_name: &str, realm: &str) -> Vec<String> {
    let mut out = vec![format!("{char_name} - {realm}")];
    let compact = realm.replace(' ', "");
    if compact != realm {
        out.push(format!("{char_name} - {compact}"));
    }
    out
}

/// Surgically clones an entry inside profileKeys tables for a Lua SavedVariables file.
/// Preserves all other profiles, comments, and formatting intact.
pub fn clone_profile_keys_in_lua(
    raw: &str,
    source_char: &str,
    source_realm: &str,
    target_char: &str,
    target_realm: &str,
) -> Option<String> {
    let pk_marker = "[\"profileKeys\"]";
    let mut search_from = 0usize;
    let mut output = raw.to_string();
    let mut changed = false;

    let src_variants = profile_key_variants(source_char, source_realm);
    let target_key = format!("{target_char} - {target_realm}");
    let target_key_escaped = lua_escape_str(&target_key);

    while let Some(rel_pos) = output[search_from..].find(pk_marker) {
        let marker_pos = search_from + rel_pos;
        let after_marker = marker_pos + pk_marker.len();
        let Some(open_rel) = output[after_marker..].find('{') else {
            break;
        };
        let open_pos = after_marker + open_rel;

        let bytes = output.as_bytes();
        let mut depth = 0i32;
        let mut in_str = false;
        let mut escaped = false;
        let mut close_pos = None;
        for i in open_pos..bytes.len() {
            let b = bytes[i];
            if in_str {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_str = false;
                }
            } else if b == b'"' {
                in_str = true;
            } else if b == b'{' {
                depth += 1;
            } else if b == b'}' {
                depth -= 1;
                if depth == 0 {
                    close_pos = Some(i);
                    break;
                }
            }
        }
        let Some(close_pos) = close_pos else {
            break;
        };

        let block = &output[open_pos + 1..close_pos];
        let mut matched_profile: Option<String> = None;

        for line in block.lines() {
            let trimmed = line.trim();
            for sv in &src_variants {
                let prefix = format!("[\"{}\"]", lua_escape_str(sv));
                if let Some(rest) = trimmed.strip_prefix(&prefix) {
                    if let Some(eq_idx) = rest.find('=') {
                        let rhs = rest[eq_idx + 1..].trim().trim_end_matches(',').trim();
                        if rhs.starts_with('"') && rhs.ends_with('"') && rhs.len() >= 2 {
                            matched_profile = Some(rhs[1..rhs.len() - 1].to_string());
                            break;
                        }
                    }
                }
            }
            if matched_profile.is_some() {
                break;
            }
        }

        if let Some(profile_val) = matched_profile {
            let target_prefix = format!("[\"{target_key_escaped}\"]");
            let new_entry_line = format!("\t\t{target_prefix} = \"{profile_val}\",");

            let mut new_block_lines: Vec<String> = Vec::new();
            let mut replaced = false;
            for line in block.lines() {
                if line.trim_start().starts_with(&target_prefix) {
                    let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
                    new_block_lines.push(format!("{indent}{target_prefix} = \"{profile_val}\","));
                    replaced = true;
                } else {
                    new_block_lines.push(line.to_string());
                }
            }

            let new_block = if replaced {
                let mut joined = new_block_lines.join("\n");
                if block.ends_with('\n') {
                    joined.push('\n');
                }
                joined
            } else {
                let mut b = block.to_string();
                if !b.ends_with('\n') {
                    b.push('\n');
                }
                b.push_str(&new_entry_line);
                b.push('\n');
                b
            };

            let old_len = close_pos - (open_pos + 1);
            output.replace_range(open_pos + 1..close_pos, &new_block);
            changed = true;
            search_from = close_pos + 1 + new_block.len() - old_len;
        } else {
            search_from = close_pos + 1;
        }
    }

    if changed {
        Some(output)
    } else {
        None
    }
}

pub fn copy_character_settings(
    wow_root: &Path,
    flavor: &str,
    account_id: &str,
    source_realm: &str,
    source_char: &str,
    target_realm: &str,
    target_char: &str,
    rollback_base_dir: &Path,
    process_checker: &dyn ProcessChecker,
) -> Result<CharCloneResult> {
    if let Some(proc_name) = process_checker.running_wow_process() {
        return Err(VaultError::WowRunning(proc_name));
    }
    if source_realm.eq_ignore_ascii_case(target_realm)
        && source_char.eq_ignore_ascii_case(target_char)
    {
        return Err(VaultError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Source and target character cannot be the same.",
        )));
    }

    let account_dir = wow_root
        .join(flavor)
        .join("WTF")
        .join("Account")
        .join(account_id);
    let src_dir = account_dir.join(source_realm).join(source_char);
    let dst_dir = account_dir.join(target_realm).join(target_char);

    if !src_dir.is_dir() {
        return Err(VaultError::AccountNotFound(format!(
            "Source character folder not found: {}",
            src_dir.display()
        )));
    }

    let ts = Utc::now().format("%Y%m%dT%H%M%SZ");
    let safe_realm: String = target_realm
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    let safe_char: String = target_char
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    let rollback_dir = rollback_base_dir.join(format!("char_clone_{ts}_{safe_realm}_{safe_char}"));
    std::fs::create_dir_all(&rollback_dir)?;

    if dst_dir.is_dir() {
        for entry in WalkDir::new(&dst_dir).into_iter().filter_map(|e| e.ok()) {
            let p = entry.path();
            if p.is_file() {
                if let Ok(rel) = p.strip_prefix(&dst_dir) {
                    let bkp = rollback_dir.join("target_char").join(rel);
                    if let Some(parent) = bkp.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::copy(p, &bkp)?;
                }
            }
        }
    }

    std::fs::create_dir_all(&dst_dir)?;
    let mut copied_files = 0usize;

    for fname in PER_CHAR_FILES {
        let src_file = src_dir.join(fname);
        if src_file.is_file() {
            let data = std::fs::read(&src_file)?;
            atomic_write_bytes(&dst_dir.join(fname), &data)?;
            copied_files += 1;
        }
    }

    let src_sv = src_dir.join("SavedVariables");
    let dst_sv = dst_dir.join("SavedVariables");
    if src_sv.is_dir() {
        std::fs::create_dir_all(&dst_sv)?;
        for entry in std::fs::read_dir(&src_sv)?.flatten() {
            let p = entry.path();
            if !p.is_file() || is_excluded_wtf_file(&p) {
                continue;
            }
            if p.extension().and_then(|e| e.to_str()) != Some("lua") {
                continue;
            }
            if let Some(fname) = p.file_name() {
                let data = std::fs::read(&p)?;
                atomic_write_bytes(&dst_sv.join(fname), &data)?;
                copied_files += 1;
            }
        }
    }

    let mut updated_profile_addons = Vec::new();
    let acc_sv = account_dir.join("SavedVariables");
    if acc_sv.is_dir() {
        for entry in std::fs::read_dir(&acc_sv)?.flatten() {
            let p = entry.path();
            if !p.is_file() || is_excluded_wtf_file(&p) {
                continue;
            }
            if p.extension().and_then(|e| e.to_str()) != Some("lua") {
                continue;
            }
            let raw_bytes = std::fs::read(&p)?;
            let raw = String::from_utf8_lossy(&raw_bytes);
            if !raw.contains("[\"profileKeys\"]") {
                continue;
            }
            if let Some(updated) =
                clone_profile_keys_in_lua(&raw, source_char, source_realm, target_char, target_realm)
            {
                if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                    let bkp = rollback_dir.join("account_sv").join(fname);
                    if let Some(parent) = bkp.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::write(&bkp, &raw_bytes)?;
                    atomic_write_bytes(&p, updated.as_bytes())?;
                    updated_profile_addons.push(fname.trim_end_matches(".lua").to_string());
                }
            }
        }
    }
    updated_profile_addons.sort();

    Ok(CharCloneResult {
        source: format!("{source_char} - {source_realm}"),
        target: format!("{target_char} - {target_realm}"),
        copied_files,
        updated_profile_addons,
        rollback_dir,
    })
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GhostCleanupResult {
    pub deleted_count: usize,
    pub bytes_freed: u64,
    pub rollback_dir: PathBuf,
}

pub fn delete_ghost_characters(
    wow_root: &Path,
    flavor: &str,
    account_id: &str,
    targets: &[(String, String)],
    rollback_base_dir: &Path,
    process_checker: &dyn ProcessChecker,
) -> Result<GhostCleanupResult> {
    if let Some(proc_name) = process_checker.running_wow_process() {
        return Err(VaultError::WowRunning(proc_name));
    }
    if targets.is_empty() {
        return Err(VaultError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "No characters selected for deletion.",
        )));
    }
    let account_dir = wow_root
        .join(flavor)
        .join("WTF")
        .join("Account")
        .join(account_id);
    let ts = Utc::now().format("%Y%m%dT%H%M%SZ");
    let rollback_dir = rollback_base_dir.join(format!("{ts}_char_cleanup"));
    std::fs::create_dir_all(&rollback_dir)?;

    let mut deleted_count = 0usize;
    let mut bytes_freed = 0u64;

    for (realm, char_name) in targets {
        let char_dir = account_dir.join(realm).join(char_name);
        if !char_dir.is_dir() {
            continue;
        }
        for entry in WalkDir::new(&char_dir).into_iter().filter_map(|e| e.ok()) {
            let p = entry.path();
            if p.is_file() {
                if let Ok(m) = entry.metadata() {
                    bytes_freed += m.len();
                }
                if let Ok(rel) = p.strip_prefix(&account_dir) {
                    let bkp = rollback_dir.join(rel);
                    if let Some(parent) = bkp.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::copy(p, &bkp)?;
                }
            }
        }
        std::fs::remove_dir_all(&char_dir)?;
        deleted_count += 1;

        let realm_dir = account_dir.join(realm);
        if let Ok(mut rd) = std::fs::read_dir(&realm_dir) {
            if rd.next().is_none() {
                let _ = std::fs::remove_dir(&realm_dir);
            }
        }
    }

    Ok(GhostCleanupResult {
        deleted_count,
        bytes_freed,
        rollback_dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    struct NoWowChecker;
    impl ProcessChecker for NoWowChecker {
        fn running_wow_process(&self) -> Option<String> { None }
    }
    use tempfile::tempdir;

    #[test]
    fn clones_per_char_files_and_acedb_profile_keys_with_rollback() {
        let dir = tempdir().unwrap();
        let wow_root = dir.path();
        let acc = wow_root.join("_retail_/WTF/Account/999#1");
        let src = acc.join("Silvermoon/Kayle");
        let dst = acc.join("Twisting Nether/NewAlt");
        let acc_sv = acc.join("SavedVariables");
        std::fs::create_dir_all(src.join("SavedVariables")).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::create_dir_all(&acc_sv).unwrap();

        std::fs::write(src.join("layout-local.txt"), "Frame: Test").unwrap();
        std::fs::write(src.join("bindings-cache.wtf"), "bind Q JUMP").unwrap();
        std::fs::write(src.join("SavedVariables/WeakAuras.lua"), "WA = { ok = true }").unwrap();
        std::fs::write(dst.join("layout-local.txt"), "OLD_TARGET_LAYOUT").unwrap();

        let elvui_lua = r#"
ElvDB = {
	["profileKeys"] = {
		["Kayle - Silvermoon"] = "KyberMain",
		["Other - Realm"] = "Default",
	},
	["profiles"] = {
		["KyberMain"] = { ["scale"] = 0.71 },
	},
}
"#;
        std::fs::write(acc_sv.join("ElvUI.lua"), elvui_lua).unwrap();

        let checker = NoWowChecker;
        let res = copy_character_settings(
            wow_root,
            "_retail_",
            "999#1",
            "Silvermoon",
            "Kayle",
            "Twisting Nether",
            "NewAlt",
            &dir.path().join("rollbacks"),
            &checker,
        )
        .unwrap();

        assert_eq!(res.copied_files, 3);
        assert_eq!(res.updated_profile_addons, vec!["ElvUI"]);
        assert_eq!(
            std::fs::read_to_string(dst.join("layout-local.txt")).unwrap(),
            "Frame: Test"
        );
        assert!(dst.join("SavedVariables/WeakAuras.lua").is_file());
        let updated_elv = std::fs::read_to_string(acc_sv.join("ElvUI.lua")).unwrap();
        assert!(updated_elv.contains("[\"NewAlt - Twisting Nether\"] = \"KyberMain\""));
        assert!(updated_elv.contains("[\"Kayle - Silvermoon\"] = \"KyberMain\""));
        assert!(res.rollback_dir.join("target_char/layout-local.txt").is_file());
        assert!(res.rollback_dir.join("account_sv/ElvUI.lua").is_file());
    }

    #[test]
    fn deletes_ghost_characters_with_rollback() {
        let dir = tempdir().unwrap();
        let wow_root = dir.path();
        let ghost = wow_root.join("_retail_/WTF/Account/999#1/OldRealm/DeletedAlt");
        std::fs::create_dir_all(&ghost).unwrap();
        std::fs::write(ghost.join("layout-local.txt"), "old").unwrap();

        let res = delete_ghost_characters(
            wow_root,
            "_retail_",
            "999#1",
            &[("OldRealm".into(), "DeletedAlt".into())],
            &dir.path().join("rollbacks"),
            &NoWowChecker,
        )
        .unwrap();

        assert_eq!(res.deleted_count, 1);
        assert!(res.bytes_freed >= 3);
        assert!(!ghost.exists());
        assert!(res.rollback_dir.join("OldRealm/DeletedAlt/layout-local.txt").is_file());
    }
}
