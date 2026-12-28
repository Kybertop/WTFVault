use crate::{
    error::{Result, VaultError},
    lua_parser::parser::{parse_saved_variables, transfer_profile},
    safety::{guards::ProcessChecker, restore::RollbackReceipt},
    storage::{atomic::atomic_write_bytes, crypto::sha256_hex},
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, path::{Path}};

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct Request {
    pub flavor: String,
    pub source: String,
    pub target: String,
    pub from: Option<[String; 2]>,
    pub to: Option<[String; 2]>,
    pub files: Vec<Selection>,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct Selection {
    pub name: String,
    pub mode: Mode,
}

#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode { Account, Profile, Character }

#[derive(Serialize)]
pub struct Preview {
    pub revision: String,
    pub actions: Vec<String>,
}

struct Change {
    rel: String,
    old: Option<Vec<u8>>,
    new: Vec<u8>,
}

fn invalid(message: &str) -> VaultError {
    VaultError::Rollback(message.into())
}

fn validate(part: &str) -> Result<()> {
    if part.is_empty() || part.ends_with(['.', ' ']) || part.contains(['/', '\\', ':', '\0']) {
        return Err(invalid("Invalid folder or file name."));
    }
    Ok(())
}

// Require exact on-disk names (including case), excluding NTFS aliases and junctions.
fn check(root: &Path, rel: &str, optional: bool) -> Result<()> {
    let mut path = root.to_owned();
    for part in rel.split('/') {
        validate(part)?;
        let exact = fs::read_dir(&path)?.any(|e| e.is_ok_and(|e| e.file_name() == part));
        path.push(part);
        let meta = match path.symlink_metadata() {
            Err(e) if optional && e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            other => other?,
        };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 { return Err(invalid("Linked folders are unsupported.")); }
        }
        if !exact || meta.is_symlink() { return Err(invalid("Unexpected file name or link.")); }
    }
    Ok(())
}

fn location(root: &Path, account: &str, ch: Option<&[String; 2]>) -> Result<String> {
    validate(account)?;
    let mut base = format!("WTF/Account/{account}");
    if let Some([realm, name]) = ch {
        validate(realm)?;
        validate(name)?;
        if realm.eq_ignore_ascii_case("SavedVariables") { return Err(invalid("Invalid realm.")); }
        base.push_str(&format!("/{realm}/{name}"));
    }
    check(root, &base, false)?;
    if !root.join(&base).is_dir() { return Err(invalid("Missing account or character.")); }
    Ok(format!("{base}/SavedVariables"))
}

fn plan(root: &Path, req: &Request) -> Result<(Preview, Vec<Change>)> {
    if !super::KNOWN_FLAVORS.iter().any(|(f,_)| *f == req.flavor)
        || req.source.to_lowercase() == req.target.to_lowercase() || req.files.is_empty() {
        return Err(invalid("Choose different accounts in one game version and at least one file."));
    }
    check(root, &req.flavor, false)?;
    let base = root.join(&req.flavor);
    let mut fingerprint = serde_json::to_vec(&(root, req))?;
    let mut seen = HashSet::new();
    let mut changes = vec![];
    let mut actions = vec![];
    let mut total = 0u64;
    for item in &req.files {
        let name = &item.name;
        validate(name)?;
        let character = item.mode == Mode::Character;
        if !name.ends_with(".lua") || name.eq_ignore_ascii_case("WTFVault.lua")
            || !seen.insert((character, name.to_lowercase())) {
            return Err(invalid("Invalid or duplicate AddOn selection."));
        }
        let src = location(&base, &req.source, character.then_some(req.from.as_ref()).flatten())?;
        let dst = location(&base, &req.target, character.then_some(req.to.as_ref()).flatten())?;
        if item.mode != Mode::Account {
            if req.from.is_none() || req.to.is_none() { return Err(invalid("Choose both characters.")); }
            if !character {
                location(&base, &req.source, req.from.as_ref())?;
                location(&base, &req.target, req.to.as_ref())?;
            }
        }
        let source = format!("{src}/{name}");
        let rel = format!("{dst}/{name}");
        check(&base, &source, false)?;
        check(&base, &rel, true)?;
        let dest = base.join(&rel);
        let path = base.join(source);
        total += path.metadata()?.len();
        if dest.try_exists()? { total += dest.metadata()?.len(); }
        if total > 128 * 1024 * 1024 { return Err(invalid("Select fewer files (128 MB per batch).")); }
        let raw = fs::read_to_string(path)?;
        let old = if dest.try_exists()? { Some(fs::read(&dest)?) } else { None };
        fingerprint.extend(serde_json::to_vec(&(sha256_hex(raw.as_bytes()), old.as_deref().map(sha256_hex)))?);
        let lua = raw.trim_start_matches('\u{feff}');
        let new = if item.mode == Mode::Profile {
            let key = |[realm, name]: &[String;2]| format!("{name} - {realm}");
            let existing = std::str::from_utf8(old.as_deref().unwrap_or_default())
                .map_err(|_| invalid("Unsupported destination encoding."))?;
            let body = existing.trim_start_matches('\u{feff}');
            let profile = transfer_profile(lua, body, &key(req.from.as_ref().unwrap()), &key(req.to.as_ref().unwrap()))
                .ok_or_else(|| invalid(&format!("{name}: no compatible saved profile for this character. Deselect it or explicitly choose the full account file.")))?;
            format!("{}{profile}", &existing[..existing.len()-body.len()]).into_bytes()
        } else {
            if !parse_saved_variables(lua).is_ok_and(|v| !v.is_empty()) {
                return Err(invalid(&format!("{name}: empty or unsupported settings. Deselect this file.")));
            }
            raw.into_bytes()
        };
        if old.as_ref() == Some(&new) {
            actions.push("Unchanged".into());
            continue;
        }
        actions.push(if item.mode == Mode::Profile { "Assign new profile" }
            else if old.is_some() { "Replace file" } else { "Create file" }.into());
        changes.push(Change { rel, old, new });
    }
    Ok((Preview { revision: sha256_hex(&fingerprint), actions }, changes))
}

pub fn preview(root: &Path, req: &Request) -> Result<Preview> {
    Ok(plan(root, req)?.0)
}

fn offline(checker: &dyn ProcessChecker) -> Result<()> {
    if let Some(name) = checker.running_wow_process() { return Err(VaultError::WowRunning(name)); }
    Ok(())
}

pub fn apply(root: &Path, data: &Path, req: &Request, revision: &str, checker: &dyn ProcessChecker) -> Result<String> {
    offline(checker)?;
    let (review, changes) = plan(root, req)?;
    if revision != review.revision { return Err(invalid("Settings changed. Review the transfer again.")); }
    if changes.is_empty() { return Err(invalid("Files already match.")); }
    let id = chrono::Utc::now().format("%Y%m%dT%H%M%S%fZ_transfer").to_string();
    let dir = data.join("rollbacks").join(&id);
    let base = root.join(&req.flavor);
    let mut receipt = RollbackReceipt {
        rollback_id: id.clone(), created_utc: chrono::Utc::now(), flavor: req.flavor.clone(),
        account_id: req.target.clone(), source_manifest_hash: format!("transfer:{revision}"),
        target_flavor_root: base.clone(), backup_dir: dir.clone(),
        restored_files: vec![], backed_up_files: vec![], skipped_locked_files: vec![],
    };
    for change in &changes {
        if let Some(bytes) = &change.old {
            atomic_write_bytes(&dir.join("files").join(&change.rel), bytes)?;
        }
    }
    for (i, change) in changes.iter().enumerate() {
        let mut write = || -> Result<()> {
            check(&base, &change.rel, true)?;
            let file = base.join(&change.rel);
            let current = if file.try_exists()? { Some(fs::read(&file)?) } else { None };
            if current != change.old { return Err(invalid("Destination changed. Review again.")); }
            offline(checker)?;
            receipt.restored_files.push(change.rel.clone());
            if current.is_some() { receipt.backed_up_files.push(change.rel.clone()); }
            atomic_write_bytes(&dir.join("receipt.json"), &serde_json::to_vec_pretty(&receipt)?)?;
            atomic_write_bytes(&file, &change.new)
        };
        if let Err(e) = write() {
            return Err(invalid(&format!("{e} · {i} files copied. Check Rollback History before retrying.")));
        }
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::safety::restore::undo_rollback;
    struct Game(bool);
    impl ProcessChecker for Game {
        fn running_wow_process(&self) -> Option<String> { self.0.then(|| "Wow.exe".into()) }
    }

    fn setup(root: &Path) -> Request {
        let base = root.join("_retail_/WTF/Account");
        for path in ["A/SavedVariables", "A/Realm/Main/SavedVariables", "B/SavedVariables", "B/Realm/Alt"] {
            fs::create_dir_all(base.join(path)).unwrap();
        }
        fs::write(base.join("A/SavedVariables/One.lua"), r#"DB={profileKeys={["Main - Realm"]="P"}, profiles={P={ [7]=42 }}, namespaces={Mod={profiles={P={flag=true}}}},secret=12}"#).unwrap();
        fs::write(base.join("B/SavedVariables/One.lua"), r#"DB={profileKeys={["Other - Realm"]="P"},profiles={P={a=1}},keep=5}"#).unwrap();
        fs::write(base.join("A/Realm/Main/SavedVariables/Two.lua"), "X=2").unwrap();
        fs::write(base.join("B/SavedVariables/Other.lua"), "Y=4").unwrap();
        Request {
            flavor: "_retail_".into(), source: "A".into(), target: "B".into(),
            from: Some(["Realm".into(),"Main".into()]), to: Some(["Realm".into(),"Alt".into()]),
            files: vec![Selection{name:"One.lua".into(),mode:Mode::Profile}, Selection{name:"Two.lua".into(),mode:Mode::Character}],
        }
    }

    #[test]
    fn selective_copy_and_undo() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let req = setup(root);
        let base = root.join("_retail_/WTF/Account");
        let src = base.join("A/SavedVariables/One.lua");
        let dest = base.join("B/SavedVariables/One.lua");
        let charfile = base.join("B/Realm/Alt/SavedVariables/Two.lua");
        let before = fs::read(&dest).unwrap();
        let original = fs::read(&src).unwrap();
        let rev = preview(root, &req).unwrap().revision;
        let id = apply(root,root,&req,&rev,&Game(false)).unwrap();
        let out = fs::read_to_string(&dest).unwrap();
        for token in ["Alt - Realm","WTFVault Alt","[7]=42","flag=true","Other - Realm","P={a=1}","keep=5"] {
            assert!(out.contains(token),"{out}");
        }
        assert!(!out.contains("secret"));
        assert_eq!(fs::read(&src).unwrap(),original);
        assert_eq!(fs::read_to_string(&charfile).unwrap(),"X=2");
        assert_eq!(fs::read_to_string(base.join("B/SavedVariables/Other.lua")).unwrap(),"Y=4");
        undo_rollback(root,&id,&Game(false)).unwrap();
        assert_eq!(fs::read(&dest).unwrap(),before);
        assert!(!charfile.exists());
    }

    #[test]
    fn missing_destination_and_profile_collisions() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let mut req = setup(root);
        req.files.truncate(1);
        let dest = root.join("_retail_/WTF/Account/B/SavedVariables/One.lua");
        fs::remove_file(&dest).unwrap();
        for index in 1..=2 {
            let rev = preview(root, &req).unwrap().revision;
            apply(root,root,&req,&rev,&Game(false)).unwrap();
            let out = fs::read_to_string(&dest).unwrap();
            assert!(out.contains(&format!("WTFVault Alt - Realm #{index}")));
            assert!(out.contains("WTFVault Alt - Realm #1"));
            assert!(!out.contains("secret"));
        }
        let rev = preview(root,&req).unwrap().revision;
        fs::write(root.join("_retail_/WTF/Account/A/SavedVariables/One.lua"), "DB={}").unwrap();
        assert!(apply(root,root,&req,&rev,&Game(false)).is_err());
        assert!(preview(root,&req).is_err());
    }

    #[test]
    fn stale_running_and_invalid_requests_do_not_write() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let mut req = setup(root);
        req.files.truncate(1);
        req.files[0].mode = Mode::Account;
        req.from = None;
        req.to = None;
        let rev = preview(root,&req).unwrap().revision;
        assert!(apply(root,root,&req,&rev,&Game(true)).is_err());
        let dest = root.join("_retail_/WTF/Account/B/SavedVariables/One.lua");
        fs::write(&dest,"New=9").unwrap();
        assert!(apply(root,root,&req,&rev,&Game(false)).is_err());
        assert_eq!(fs::read_to_string(&dest).unwrap(),"New=9");
        let fresh = preview(root,&req).unwrap().revision;
        apply(root,root,&req,&fresh,&Game(false)).unwrap();
        assert!(fs::read_to_string(dest).unwrap().contains("secret=12"));
        req.target = "a".into();
        assert!(preview(root,&req).is_err());
        req.target = "B".into();
        req.files[0].name = "../One.lua".into();
        assert!(preview(root,&req).is_err());
    }
}
