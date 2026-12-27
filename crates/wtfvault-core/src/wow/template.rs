use super::discovery::AccountSummary;
use crate::config::MainCharacterRef;
use crate::error::{Result, VaultError};
use crate::lua_parser::parser::{parse_saved_variables, LuaValue};
use crate::safety::guards::ProcessChecker;
use crate::storage::atomic::atomic_write_bytes;
use std::fs;

/// Hand off only the template choice. The addon owns the actual profile copy.
/// Repair older installations that have a desktop main but no in-game choice.
pub fn prepare_choice(
    account: &AccountSummary,
    main: &MainCharacterRef,
    repair_only: bool,
    checker: &dyn ProcessChecker,
) -> Result<bool> {
    let path = account.path.join("SavedVariables/WTFVault.lua");
    if !main.character_name.is_empty() && !account.characters.iter().any(|ch| {
        ch.realm == main.realm && ch.name == main.character_name
    }) {
        return Err(VaultError::AccountNotFound("Select an existing main character.".into()));
    }
    let raw = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let vars = parse_saved_variables(&raw)?;
    if repair_only {
        if matches!(vars.get("WTFVaultPendingMain"), Some(LuaValue::Table(_))) {
            return Ok(false);
        }
        if let Some(LuaValue::Table(db)) = vars.get("WTFVaultDB") {
            if db.get_str("mainCharacterKey").is_some_and(|s| !s.is_empty()) {
                return Ok(false);
            }
        }
        if !main.auto_apply_to_new_chars || main.character_name.is_empty() {
            return Ok(false);
        }
    }
    let mut keys = String::new();
    for ch in &account.characters {
        let name = format!("{} - {}", ch.name, ch.realm);
        keys.push_str(&format!("[{}] = true, ", serde_json::to_string(&name)?));
    }
    let key = if main.character_name.is_empty() { String::new() }
        else { format!("{} - {}", main.character_name, main.realm) };
    let enabled = main.auto_apply_to_new_chars && !key.is_empty();
    let pending = format!(
        "\nWTFVaultPendingMain = {{ key = {}, enabled = {enabled}, existing = {{ {keys} }} }}\n",
        serde_json::to_string(&key)?
    );
    let next = format!("{raw}{pending}");
    parse_saved_variables(&next)?;
    if let Some(name) = checker.running_wow_process() {
        return Err(VaultError::Conflict(format!("Close {name} before changing the template.")));
    }
    let latest = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    if raw != latest {
        return Err(VaultError::Conflict("Companion data changed. Retry.".into()));
    }
    atomic_write_bytes(&path, next.as_bytes())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wow::discover_accounts;

    struct Game(bool);
    impl ProcessChecker for Game {
        fn running_wow_process(&self) -> Option<String> { self.0.then(|| "WoW".into()) }
    }

    #[test]
    fn repair_is_idempotent_and_protects_existing_alts() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().join("_retail_/WTF/Account/TEST");
        fs::create_dir_all(base.join("Realm/Main/SavedVariables")).unwrap();
        fs::create_dir_all(base.join("Realm/Alt/SavedVariables")).unwrap();
        fs::create_dir_all(base.join("SavedVariables")).unwrap();
        let db = base.join("SavedVariables/WTFVault.lua");
        let original = "WTFVaultDB = { other = 42 }\nWTFVaultPendingMain = nil\n";
        fs::write(&db, original).unwrap();
        let account = discover_accounts(tmp.path(), "_retail_", &Default::default()).unwrap().remove(0);
        let main = MainCharacterRef { character_name: "Main".into(), realm: "Realm".into(), auto_apply_to_new_chars: true };
        assert!(prepare_choice(&account, &main, true, &Game(true)).is_err());
        assert_eq!(fs::read_to_string(&db).unwrap(), original);
        assert!(prepare_choice(&account, &main, true, &Game(false)).unwrap());
        let next = fs::read_to_string(&db).unwrap();
        assert!(next.starts_with(original));
        assert!(next.contains("[\"Alt - Realm\"] = true"));
        assert!(!prepare_choice(&account, &main, true, &Game(false)).unwrap());
        fs::write(&db, "WTFVaultDB={mainCharacterKey=\"Other - Realm\"}").unwrap();
        assert!(!prepare_choice(&account, &main, true, &Game(false)).unwrap());
    }
}
