use std::path::Path;
use tempfile::tempdir;
use wtfvault_core::cloud::{CloudProvider, LocalDirProvider};
use wtfvault_core::config::{AddOnsSyncMode, AppConfig, ConfigWtfRestoreMode};
use wtfvault_core::error::VaultError;
use wtfvault_core::lua_parser::parse_saved_variables;
use wtfvault_core::safety::conflict::SyncState;
use wtfvault_core::safety::guards::ProcessChecker;
use wtfvault_core::safety::restore::{list_rollbacks, undo_rollback, RestoreOptions};
use wtfvault_core::storage::crypto::CryptoConfig;
use wtfvault_core::wow::config_wtf::parse_config_wtf;
use wtfvault_core::wow::discovery::discover_accounts;
use wtfvault_core::{backup_account, compare_account_with_cloud, restore_account_from_cloud};

struct MockProcessChecker {
    running: Option<String>,
}

impl ProcessChecker for MockProcessChecker {
    fn running_wow_process(&self) -> Option<String> {
        self.running.clone()
    }
}

fn create_fake_wow(root: &Path, gpu: &str, ui_scale: &str, elv_profile: &str) {
    let retail = root.join("_retail_");
    let wtf = retail.join("WTF");
    let acc = wtf.join("Account").join("12345678#1");
    let acc_sv = acc.join("SavedVariables");
    let char_dir = acc.join("Silvermoon").join("Kayle");
    let char_sv = char_dir.join("SavedVariables");
    let addons = retail.join("Interface").join("AddOns");

    std::fs::create_dir_all(&acc_sv).unwrap();
    std::fs::create_dir_all(&char_sv).unwrap();
    std::fs::create_dir_all(addons.join("ElvUI")).unwrap();
    std::fs::create_dir_all(addons.join("MyCustomAddon")).unwrap();
    std::fs::create_dir_all(retail.join("Interface").join("Fonts")).unwrap();

    std::fs::write(
        wtf.join("Config.wtf"),
        format!(
            "SET gxAdapter \"{gpu}\"\nSET gxFullscreenResolution \"2560x1440\"\nSET uiScale \"{ui_scale}\"\nSET synchronizeConfig \"1\"\nSET synchronizeBindings \"1\"\n"
        ),
    )
    .unwrap();

    std::fs::write(
        acc_sv.join("WTFVault.lua"),
        r#"
WTFVaultDB = {
    ["integrity"] = {
        ["populated"] = true,
        ["addonVersion"] = "0.1.0",
        ["lastSavedUtc"] = 1766240000,
    },
    ["characters"] = {
        ["Silvermoon-Kayle"] = {
            ["name"] = "Kayle",
            ["realm"] = "Silvermoon",
            ["classFile"] = "PALADIN",
            ["level"] = 80,
            ["specName"] = "Retribution",
            ["faction"] = "Alliance",
        },
    },
}
"#,
    )
    .unwrap();

    std::fs::write(
        acc_sv.join("ElvUI.lua"),
        format!(
            "ElvDB = {{\n\t[\"profileKeys\"] = {{\n\t\t[\"Kayle - Silvermoon\"] = \"{elv_profile}\",\n\t}},\n\t[\"profiles\"] = {{\n\t\t[\"{elv_profile}\"] = {{ [\"scale\"] = 0.71 }},\n\t}},\n}}\n"
        ),
    )
    .unwrap();
    // Excluded files that must NEVER be uploaded
    std::fs::write(acc_sv.join("ElvUI.lua.bak"), "STALE_BAK").unwrap();
    std::fs::write(acc.join("cache.md5"), "STALE_MD5").unwrap();

    std::fs::write(
        char_sv.join("Mounto.lua"),
        "MountoCharDB = { [\"fav\"] = true }\n",
    )
    .unwrap();
    std::fs::write(char_dir.join("chat-cache.txt"), "WINDOW 1\n").unwrap();

    // Public addon (has Curse ID)
    std::fs::write(
        addons.join("ElvUI").join("ElvUI.toc"),
        "## Interface: 120107\n## Title: ElvUI\n## Version: 14.0\n## X-Curse-Project-ID: 99999\n",
    )
    .unwrap();
    std::fs::write(addons.join("ElvUI").join("Core.lua"), "-- public addon code").unwrap();

    // Custom addon (no Curse/Wago ID -> backed up in Hybrid mode)
    std::fs::write(
        addons.join("MyCustomAddon").join("MyCustomAddon.toc"),
        "## Interface: 120107\n## Title: MyCustomAddon\n## Version: 1.0\n",
    )
    .unwrap();
    std::fs::write(
        addons.join("MyCustomAddon").join("Main.lua"),
        "-- my custom local addon",
    )
    .unwrap();

    // Custom font
    std::fs::write(
        retail.join("Interface").join("Fonts").join("custom.ttf"),
        b"FONTBYTES",
    )
    .unwrap();
}

#[tokio::test]
async fn full_e2e_backup_restore_rollback_and_guards() {
    let pc1_dir = tempdir().unwrap();
    let pc2_dir = tempdir().unwrap();
    let cloud_dir = tempdir().unwrap();
    let data_dir = tempdir().unwrap();

    create_fake_wow(pc1_dir.path(), "NVIDIA RTX 4090", "0.71", "RaidMain");
    create_fake_wow(pc2_dir.path(), "AMD RX 7800 XT", "1.00", "OldDefault");

    let provider = LocalDirProvider::new(cloud_dir.path()).unwrap();
    let crypto = CryptoConfig::with_passphrase("vault-test-passphrase");
    let no_wow = MockProcessChecker { running: None };
    let wow_running = MockProcessChecker {
        running: Some("Wow.exe".to_string()),
    };

    let mut pc1_cfg = AppConfig::default();
    pc1_cfg.machine_name = "PC-1".into();
    pc1_cfg.e2ee_enabled = true;
    pc1_cfg.addons_sync_mode = AddOnsSyncMode::Hybrid;
    pc1_cfg.set_nickname("_retail_", "12345678#1", "Main EU".into());

    // Discovery enriches character from companion WTFVault.lua
    let discovered = discover_accounts(pc1_dir.path(), "_retail_", &pc1_cfg).unwrap();
    assert_eq!(discovered.len(), 1);
    assert_eq!(discovered[0].nickname.as_deref(), Some("Main EU"));
    assert_eq!(discovered[0].characters[0].class_file.as_deref(), Some("PALADIN"));
    assert_eq!(discovered[0].characters[0].level, Some(80));

    // 1. First backup from PC-1
    let b1 = backup_account(
        &provider,
        pc1_dir.path(),
        "_retail_",
        "12345678#1",
        &mut pc1_cfg,
        &crypto,
        false,
    )
    .await
    .unwrap();
    assert!(b1.uploaded_blobs > 0);
    assert_eq!(b1.deduplicated_blobs, 0);

    // Second backup with no changes -> 100% deduplicated
    let b2 = backup_account(
        &provider,
        pc1_dir.path(),
        "_retail_",
        "12345678#1",
        &mut pc1_cfg,
        &crypto,
        false,
    )
    .await
    .unwrap();
    assert_eq!(b2.uploaded_blobs, 0);
    assert_eq!(b2.deduplicated_blobs, b1.uploaded_blobs);

    // Verify excluded files were NOT backed up, and public addon code was NOT uploaded in Hybrid
    let idx = provider.get_index().await.unwrap().unwrap();
    let acc_idx = idx.accounts.get("_retail_::12345678#1").unwrap();
    let manifest = wtfvault_core::fetch_cloud_manifest(&provider, &acc_idx.latest_manifest_path)
        .await
        .unwrap();
    assert!(!manifest.files.keys().any(|k| k.ends_with(".lua.bak")));
    assert!(!manifest.files.keys().any(|k| k.ends_with("cache.md5")));
    assert!(manifest
        .files
        .contains_key("Interface/AddOns/MyCustomAddon/Main.lua"));
    assert!(manifest.files.contains_key("Interface/Fonts/custom.ttf"));
    assert!(!manifest
        .files
        .contains_key("Interface/AddOns/ElvUI/Core.lua"));

    // 2. Guard 2: Restore MUST be blocked while Wow.exe is running
    let mut pc2_cfg = AppConfig::default();
    pc2_cfg.machine_name = "PC-2".into();
    pc2_cfg.e2ee_enabled = true;

    let opts = RestoreOptions {
        config_wtf_mode: ConfigWtfRestoreMode::PortableOnly,
        override_blizzard_server_sync: true,
        restore_addons: true,
        rollback_retention: 5,
        force_while_wow_running: false,
    };

    let err = restore_account_from_cloud(
        &provider,
        pc2_dir.path(),
        "_retail_",
        "12345678#1",
        None,
        data_dir.path(),
        &mut pc2_cfg,
        &crypto,
        &wow_running,
        &opts,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, VaultError::WowRunning(_)));

    // 3. Atomic restore to PC-2 with PortableOnly + Blizzard Server Sync Handoff
    let receipt = restore_account_from_cloud(
        &provider,
        pc2_dir.path(),
        "_retail_",
        "12345678#1",
        None,
        data_dir.path(),
        &mut pc2_cfg,
        &crypto,
        &no_wow,
        &opts,
    )
    .await
    .unwrap();

    // PC-2 keeps its own AMD GPU, gets PC-1's uiScale 0.71, and has synchronizeConfig set to 0
    let pc2_cfg_wtf = parse_config_wtf(
        &std::fs::read_to_string(pc2_dir.path().join("_retail_/WTF/Config.wtf")).unwrap(),
    );
    assert_eq!(
        pc2_cfg_wtf.cvars.get("gxAdapter").map(String::as_str),
        Some("AMD RX 7800 XT")
    );
    assert_eq!(
        pc2_cfg_wtf.cvars.get("uiScale").map(String::as_str),
        Some("0.71")
    );
    assert_eq!(
        pc2_cfg_wtf.cvars.get("synchronizeConfig").map(String::as_str),
        Some("0")
    );

    // Companion WTFVault.lua received restorePendingSyncCVars handoff
    let pc2_wv = parse_saved_variables(
        &std::fs::read_to_string(
            pc2_dir
                .path()
                .join("_retail_/WTF/Account/12345678#1/SavedVariables/WTFVault.lua"),
        )
        .unwrap(),
    )
    .unwrap();
    if let wtfvault_core::lua_parser::LuaValue::Table(t) = pc2_wv.get("WTFVaultDB").unwrap() {
        assert!(t.get_table("restorePendingSyncCVars").is_some());
    } else {
        panic!("expected WTFVaultDB table");
    }

    // Stale .lua.bak and cache.md5 were cleaned up on PC-2
    assert!(!pc2_dir
        .path()
        .join("_retail_/WTF/Account/12345678#1/SavedVariables/ElvUI.lua.bak")
        .exists());
    assert!(!pc2_dir
        .path()
        .join("_retail_/WTF/Account/12345678#1/cache.md5")
        .exists());

    // 4. 1-Click Rollback restores PC-2's original OldDefault profile & uiScale 1.00
    let rollbacks = list_rollbacks(data_dir.path()).unwrap();
    assert_eq!(rollbacks.len(), 1);
    undo_rollback(data_dir.path(), &receipt.rollback_id, &no_wow).unwrap();

    let rolled_back_elv = std::fs::read_to_string(
        pc2_dir
            .path()
            .join("_retail_/WTF/Account/12345678#1/SavedVariables/ElvUI.lua"),
    )
    .unwrap();
    assert!(rolled_back_elv.contains("OldDefault"));
    let rolled_back_cfg = parse_config_wtf(
        &std::fs::read_to_string(pc2_dir.path().join("_retail_/WTF/Config.wtf")).unwrap(),
    );
    assert_eq!(
        rolled_back_cfg.cvars.get("uiScale").map(String::as_str),
        Some("1.00")
    );

    // 5. Guard 1: Empty Account Guard blocks auto-upload if SavedVariables are wiped
    std::fs::remove_dir_all(pc1_dir.path().join("_retail_/WTF/Account/12345678#1/SavedVariables"))
        .unwrap();
    std::fs::create_dir_all(pc1_dir.path().join("_retail_/WTF/Account/12345678#1/SavedVariables"))
        .unwrap();
    let guard_err = backup_account(
        &provider,
        pc1_dir.path(),
        "_retail_",
        "12345678#1",
        &mut pc1_cfg,
        &crypto,
        false,
    )
    .await
    .unwrap_err();
    assert!(matches!(guard_err, VaultError::EmptyAccountGuard(_)));

    // 6. Guard 4: 3-Way Conflict Detection when PC-2 has diverged local state
    let diff = compare_account_with_cloud(&provider, pc2_dir.path(), "_retail_", "12345678#1", &pc2_cfg)
        .await
        .unwrap();
    assert_eq!(diff.state, SyncState::LocalAhead);
    assert!(diff.changed_addons.iter().any(|a| a == "ElvUI"));
}


#[tokio::test]
async fn restore_emits_live_progress_phases_and_updates_sync_state() {
    let dir = tempdir().unwrap();
    let pc_a = dir.path().join("pc_a");
    let pc_b = dir.path().join("pc_b");
    let cloud_dir = dir.path().join("cloud");
    let data_dir = dir.path().join("data");
    create_fake_wow(&pc_a, "RTX 4090", "0.65", "Main");
    create_fake_wow(&pc_b, "RTX 4060", "0.80", "Alt");

    let provider = LocalDirProvider::new(&cloud_dir).unwrap();
    let crypto = CryptoConfig::none();
    let mut cfg_a = AppConfig::default();
    cfg_a.machine_name = "KAYLE-PC".into();
    let _ = backup_account(&provider, &pc_a, "_retail_", "12345678#1", &mut cfg_a, &crypto, false)
        .await
        .unwrap();

    let phases = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let phases_clone = phases.clone();
    let cb: wtfvault_core::storage::bundle::ProgressCallback =
        std::sync::Arc::new(move |p| {
            phases_clone.lock().unwrap().push(p.phase);
        });

    let mut cfg_b = AppConfig::default();
    let checker = MockProcessChecker { running: None };
    let receipt = wtfvault_core::restore_account_from_cloud_with_progress(
        &provider,
        &pc_b,
        "_retail_",
        "12345678#1",
        None,
        &data_dir,
        &mut cfg_b,
        &crypto,
        &checker,
        &RestoreOptions::default(),
        Some(cb),
    )
    .await
    .unwrap();

    assert!(!receipt.restored_files.is_empty());
    let recorded = phases.lock().unwrap().clone();
    for expected in ["downloading", "verifying", "rollback", "applying", "done"] {
        assert!(
            recorded.iter().any(|p| p == expected),
            "Missing phase {expected} in {:?}",
            recorded
        );
    }
    let key = AppConfig::account_key("_retail_", "12345678#1");
    assert!(cfg_b.account_sync_states.contains_key(&key));
}


#[tokio::test]
async fn full_addons_mirror_restores_missing_addons_to_second_pc() {
    let dir = tempdir().unwrap();
    let pc_a = dir.path().join("pc_a");
    let pc_b = dir.path().join("pc_b");
    let cloud_dir = dir.path().join("cloud");
    let data_dir = dir.path().join("data");
    create_fake_wow(&pc_a, "RTX 4090", "0.65", "Main");
    create_fake_wow(&pc_b, "RTX 4060", "0.80", "Alt");

    // Add public addons (Details + WeakAuras) on PC1 only
    let addons_a = pc_a.join("_retail_").join("Interface").join("AddOns");
    std::fs::create_dir_all(addons_a.join("Details")).unwrap();
    std::fs::write(
        addons_a.join("Details").join("Details.toc"),
        "## Interface: 120107\n## Title: Details!\n## X-Curse-Project-ID: 61284\nDetails.lua\n",
    )
    .unwrap();
    std::fs::write(
        addons_a.join("Details").join("Details.lua"),
        "DetailsAddon = { version = '12.1.7' }\n",
    )
    .unwrap();

    std::fs::create_dir_all(addons_a.join("WeakAuras")).unwrap();
    std::fs::write(
        addons_a.join("WeakAuras").join("WeakAuras.toc"),
        "## Interface: 120107\n## Title: WeakAuras\n## X-Wago-ID: kGr01234\nWeakAuras.lua\n",
    )
    .unwrap();
    std::fs::write(
        addons_a.join("WeakAuras").join("WeakAuras.lua"),
        "WeakAurasCore = true\n",
    )
    .unwrap();

    // Ensure PC2 has an EMPTY Interface/AddOns folder
    let addons_b = pc_b.join("_retail_").join("Interface").join("AddOns");
    if addons_b.exists() {
        std::fs::remove_dir_all(&addons_b).unwrap();
    }
    std::fs::create_dir_all(&addons_b).unwrap();

    let provider = LocalDirProvider::new(&cloud_dir).unwrap();
    let crypto = CryptoConfig::none();
    let mut cfg_a = AppConfig::default();
    cfg_a.addons_sync_mode = AddOnsSyncMode::FullMirror;
    cfg_a.backup_scope.addons_files = true;

    let _ = backup_account(&provider, &pc_a, "_retail_", "12345678#1", &mut cfg_a, &crypto, false)
        .await
        .unwrap();

    let mut cfg_b = AppConfig::default();
    let checker = MockProcessChecker { running: None };
    let opts = RestoreOptions {
        restore_addons: true,
        ..RestoreOptions::default()
    };
    let _ = restore_account_from_cloud(
        &provider,
        &pc_b,
        "_retail_",
        "12345678#1",
        None,
        &data_dir,
        &mut cfg_b,
        &crypto,
        &checker,
        &opts,
    )
    .await
    .unwrap();

    assert_eq!(
        std::fs::read_to_string(addons_b.join("Details").join("Details.lua")).unwrap(),
        "DetailsAddon = { version = '12.1.7' }\n"
    );
    assert_eq!(
        std::fs::read_to_string(addons_b.join("WeakAuras").join("WeakAuras.lua")).unwrap(),
        "WeakAurasCore = true\n"
    );
}

#[tokio::test]
async fn stale_force_flag_cannot_bypass_process_lock() {
    let dir = tempdir().unwrap();
    let pc_a = dir.path().join("pc_a");
    let pc_b = dir.path().join("pc_b");
    let cloud_dir = dir.path().join("cloud");
    let data_dir = dir.path().join("data");
    create_fake_wow(&pc_a, "RTX 4090", "0.65", "Main");
    create_fake_wow(&pc_b, "RTX 4060", "0.80", "Alt");

    let provider = LocalDirProvider::new(&cloud_dir).unwrap();
    let crypto = CryptoConfig::none();
    let mut cfg_a = AppConfig::default();
    let _ = backup_account(&provider, &pc_a, "_retail_", "12345678#1", &mut cfg_a, &crypto, false)
        .await
        .unwrap();

    let wow_open = MockProcessChecker {
        running: Some("Wow.exe".into()),
    };
    let mut cfg_b = AppConfig::default();

    // Default (force = false) MUST still block while WoW is running
    let blocked = restore_account_from_cloud(
        &provider,
        &pc_b,
        "_retail_",
        "12345678#1",
        None,
        &data_dir,
        &mut cfg_b,
        &crypto,
        &wow_open,
        &RestoreOptions::default(),
    )
    .await;
    assert!(matches!(blocked, Err(VaultError::WowRunning(_))));

    // Older clients may still send the force flag.
    let force_opts = RestoreOptions {
        force_while_wow_running: true,
        ..RestoreOptions::default()
    };
    let result = restore_account_from_cloud(
        &provider,
        &pc_b,
        "_retail_",
        "12345678#1",
        None,
        &data_dir,
        &mut cfg_b,
        &crypto,
        &wow_open,
        &force_opts,
    )
    .await;
    assert!(result.is_err());
}


#[tokio::test]
async fn portable_settings_sync_roundtrip_and_preserves_local_machine_paths() {
    let dir = tempdir().unwrap();
    let cloud_dir = dir.path().join("cloud");
    let provider = LocalDirProvider::new(&cloud_dir).unwrap();

    let mut pc1 = AppConfig::default();
    pc1.machine_id = "pc1-id".into();
    pc1.machine_name = "KAYLE-PC".into();
    pc1.wow_root = Some(std::path::PathBuf::from("D:\\Games\\World of Warcraft"));
    pc1.main_account_key = Some("_retail_::467161687#1".into());
    pc1.addons_sync_mode = AddOnsSyncMode::FullMirror;
    pc1.auto_sync_require_confirmation = true;
    pc1.set_nickname("_retail_", "467161687#1", "Main Account".into());
    pc1.main_character_per_account.insert(
        "_retail_::467161687#1".into(),
        wtfvault_core::config::MainCharacterRef {
            realm: "Tarren Mill".into(),
            character_name: "Yoyoyu".into(),
            auto_apply_to_new_chars: true,
        },
    );
    pc1.settings_updated_utc = Some(chrono::Utc::now());

    wtfvault_core::push_portable_settings(&provider, &pc1)
        .await
        .unwrap();

    let mut pc2 = AppConfig::default();
    pc2.machine_id = "pc2-id".into();
    pc2.machine_name = "LAPTOP-KAYLE".into();
    pc2.wow_root = Some(std::path::PathBuf::from("C:\\Program Files (x86)\\World of Warcraft"));
    pc2.local_vault_dir = Some(std::path::PathBuf::from("C:\\LocalVault"));

    let merged = wtfvault_core::pull_portable_settings(&provider, &mut pc2)
        .await
        .unwrap();
    assert!(merged);

    // Portable settings synced cleanly
    assert_eq!(pc2.main_account_key.as_deref(), Some("_retail_::467161687#1"));
    assert_eq!(pc2.addons_sync_mode, AddOnsSyncMode::FullMirror);
    assert_eq!(pc2.nickname_for("_retail_", "467161687#1"), Some("Main Account"));
    assert_eq!(
        pc2.main_character_per_account
            .get("_retail_::467161687#1")
            .map(|m| m.character_name.as_str()),
        Some("Yoyoyu")
    );

    // Machine-local fields strictly preserved
    assert_eq!(pc2.machine_id, "pc2-id");
    assert_eq!(pc2.machine_name, "LAPTOP-KAYLE");
    assert_eq!(
        pc2.wow_root,
        Some(std::path::PathBuf::from("C:\\Program Files (x86)\\World of Warcraft"))
    );
    assert_eq!(
        pc2.local_vault_dir,
        Some(std::path::PathBuf::from("C:\\LocalVault"))
    );

    // Second pull with same timestamp is a no-op
    let merged_again = wtfvault_core::pull_portable_settings(&provider, &mut pc2)
        .await
        .unwrap();
    assert!(!merged_again);
}


#[tokio::test]
async fn backup_options_conflict_overwrite_scope_and_cloud_pruning() {
    use wtfvault_core::{
        backup_account_with_options, delete_cloud_account, fetch_cloud_manifest,
        get_backup_preview, list_cloud_accounts, BackupMode, BackupOptions,
    };

    let dir = tempdir().unwrap();
    let pc_kayle = dir.path().join("pc_kayle");
    let pc_desktop = dir.path().join("pc_desktop");
    let cloud_dir = dir.path().join("cloud");

    create_fake_wow(&pc_kayle, "RTX 4090", "0.75", "KayleProfile");
    create_fake_wow(&pc_desktop, "RTX 4080", "0.80", "DesktopProfile");

    // Add a second old/unowned account on pc_kayle
    let old_acc_sv = pc_kayle
        .join("_retail_")
        .join("WTF")
        .join("Account")
        .join("99999999#2")
        .join("SavedVariables");
    std::fs::create_dir_all(&old_acc_sv).unwrap();
    std::fs::write(
        old_acc_sv.join("OldAddon.lua"),
        "OldAddonDB = { stale = true }
",
    )
    .unwrap();

    // Add a chunky local addon to pc_kayle
    let old_addon_dir = pc_kayle
        .join("_retail_")
        .join("Interface")
        .join("AddOns")
        .join("OldBigAddon");
    std::fs::create_dir_all(&old_addon_dir).unwrap();
    std::fs::write(old_addon_dir.join("OldBigAddon.toc"), "## Title: OldBigAddon
").unwrap();
    std::fs::write(old_addon_dir.join("data.lua"), vec![b'X'; 64_000]).unwrap();

    let provider = LocalDirProvider::new(&cloud_dir).unwrap();
    let crypto = CryptoConfig::none();

    let mut cfg_kayle = AppConfig::default();
    cfg_kayle.machine_name = "KAYLE".into();
    cfg_kayle.wow_root = Some(pc_kayle.clone());

    // 1. KAYLE backs up both accounts, with Settings + AddOns for 12345678#1
    let r1 = backup_account_with_options(
        &provider,
        &pc_kayle,
        "_retail_",
        "12345678#1",
        None,
        &mut cfg_kayle,
        &crypto,
        BackupOptions {
            mode: BackupMode::SettingsAndAddons,
            force_overwrite: false,
            clean_replace: true,
            prune_other_accounts: vec![],
        },
        None,
    )
    .await
    .unwrap();
    assert!(r1.uploaded_blobs >= 1);

    let m1 = fetch_cloud_manifest(&provider, &r1.manifest_path).await.unwrap();
    assert!(
        m1.files.keys().any(|k| k.contains("Interface/AddOns/OldBigAddon")),
        "SettingsAndAddons must include Interface/AddOns files"
    );

    let _r_old = backup_account_with_options(
        &provider,
        &pc_kayle,
        "_retail_",
        "99999999#2",
        None,
        &mut cfg_kayle,
        &crypto,
        BackupOptions {
            mode: BackupMode::SettingsOnly,
            force_overwrite: false,
            clean_replace: true,
            prune_other_accounts: vec![],
        },
        None,
    )
    .await
    .unwrap();

    let blobs_before = provider.list_blobs().await.unwrap();
    assert!(blobs_before.len() >= 2);

    // 2. Desktop PC (with diverged local state and no base hash) sees conflict in preview and fails without force_overwrite
    let mut cfg_desktop = AppConfig::default();
    cfg_desktop.machine_name = "Kayle-PC".into();
    cfg_desktop.wow_root = Some(pc_desktop.clone());

    let preview = get_backup_preview(&provider, &pc_desktop, "_retail_", "12345678#1", &cfg_desktop)
        .await
        .unwrap();
    assert!(preview.conflict.is_some(), "Expected conflict preview against KAYLE");
    assert_eq!(preview.conflict.as_ref().unwrap().cloud_source_machine, "KAYLE");
    assert_eq!(preview.other_cloud_accounts.len(), 1);
    assert_eq!(preview.other_cloud_accounts[0].account_id, "99999999#2");

    let err = backup_account_with_options(
        &provider,
        &pc_desktop,
        "_retail_",
        "12345678#1",
        None,
        &mut cfg_desktop,
        &crypto,
        BackupOptions {
            mode: BackupMode::SettingsOnly,
            force_overwrite: false,
            clean_replace: true,
            prune_other_accounts: vec![],
        },
        None,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, VaultError::Conflict(_)));

    // 3. Desktop PC confirms overwrite with SettingsOnly + prunes old unowned account 99999999#2
    let r2 = backup_account_with_options(
        &provider,
        &pc_desktop,
        "_retail_",
        "12345678#1",
        None,
        &mut cfg_desktop,
        &crypto,
        BackupOptions {
            mode: BackupMode::SettingsOnly,
            force_overwrite: true,
            clean_replace: true,
            prune_other_accounts: vec!["_retail_::99999999#2".into()],
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(r2.pruned_accounts, 1);
    assert!(r2.pruned_blobs >= 2, "Expected old AddOns & pruned account blobs to be deleted, got {}", r2.pruned_blobs);

    let m2 = fetch_cloud_manifest(&provider, &r2.manifest_path).await.unwrap();
    assert!(
        !m2.files.keys().any(|k| k.starts_with("Interface/AddOns/")),
        "SettingsOnly must NOT include Interface/AddOns files"
    );

    // Only 12345678#1 remains in cloud index and only its current blobs & manifest remain on disk
    let cloud_accs = list_cloud_accounts(&provider, Some(&pc_desktop)).await.unwrap();
    assert_eq!(cloud_accs.len(), 1);
    assert_eq!(cloud_accs[0].account_id, "12345678#1");

    let snaps_main = provider.list_snapshots("_retail_", "12345678#1").await.unwrap();
    assert_eq!(snaps_main.len(), 1);
    let snaps_old = provider.list_snapshots("_retail_", "99999999#2").await.unwrap();
    assert!(snaps_old.is_empty());

    let blobs_after = provider.list_blobs().await.unwrap();
    assert_eq!(blobs_after.len(), m2.chunks.len());

    // 4. Standalone delete_cloud_account removes the remaining account and its blobs cleanly
    let del = delete_cloud_account(&provider, "_retail_", "12345678#1").await.unwrap();
    assert_eq!(del.deleted_account_key, "_retail_::12345678#1");
    assert_eq!(del.pruned_blobs, m2.chunks.len());
    assert!(provider.list_blobs().await.unwrap().is_empty());
    assert!(list_cloud_accounts(&provider, Some(&pc_desktop)).await.unwrap().is_empty());
}

#[tokio::test]
async fn three_pcs_preserve_account_stats_and_restore_history() {
    let dir = tempdir().unwrap();
    let cloud = LocalDirProvider::new(dir.path().join("vault")).unwrap();
    let (a,b,c) = (dir.path().join("main"),dir.path().join("laptop"),dir.path().join("old"));
    let (mut ca,mut cb,mut cc) = (AppConfig::default(),AppConfig::default(),AppConfig::default());
    let crypto = CryptoConfig::none();
    let check = MockProcessChecker { running: None };
    let (f,id) = ("_retail_", "12345678#1");
    let stats = "_retail_/WTF/Account/12345678#1/SavedVariables/Mounto.lua";
    for (pc, gpu) in [(&a,"GPU-A"),(&b,"GPU-B"),(&c,"GPU-C")] {
        create_fake_wow(pc, gpu, "0.8", gpu);
    }
    std::fs::write(a.join(stats), "MountoDB = { km = 10 }").unwrap();
    let first = backup_account(&cloud,&a,f,id,&mut ca,&crypto,false).await.unwrap();
    let data = dir.path().join("receipts");
    restore_account_from_cloud(&cloud,&b,f,id,None,&data,&mut cb,&crypto,&check,&RestoreOptions::default()).await.unwrap();
    assert_eq!(compare_account_with_cloud(&cloud,&b,f,id,&cb).await.unwrap().state, SyncState::InSync);
    assert_eq!(std::fs::read_to_string(b.join(stats)).unwrap(),"MountoDB = { km = 10 }");
    std::fs::write(b.join(stats), "MountoDB = { km = 20 }").unwrap();
    backup_account(&cloud,&b,f,id,&mut cb,&crypto,false).await.unwrap();
    assert_eq!(compare_account_with_cloud(&cloud,&a,f,id,&ca).await.unwrap().state, SyncState::CloudAhead);
    assert!(backup_account(&cloud,&c,f,id,&mut cc,&crypto,false).await.is_err());
    std::fs::write(a.join(stats), "MountoDB = { km = 15 }").unwrap();
    assert_eq!(compare_account_with_cloud(&cloud,&a,f,id,&ca).await.unwrap().state, SyncState::Conflict);
    assert!(backup_account(&cloud,&a,f,id,&mut ca,&crypto,false).await.is_err());
    restore_account_from_cloud(&cloud,&c,f,id,None,&data,&mut cc,&crypto,&check,&RestoreOptions::default()).await.unwrap();
    assert_eq!(std::fs::read_to_string(c.join(stats)).unwrap(),"MountoDB = { km = 20 }");
    restore_account_from_cloud(&cloud,&c,f,id,Some(&first.manifest_path),&data,&mut cc,&crypto,&check,&RestoreOptions::default()).await.unwrap();
    assert_eq!(std::fs::read_to_string(c.join(stats)).unwrap(),"MountoDB = { km = 10 }");
    assert_eq!(compare_account_with_cloud(&cloud,&c,f,id,&cc).await.unwrap().state, SyncState::CloudAhead);
}

#[tokio::test]
async fn encryption_cannot_silently_downgrade_when_locked() {
    let dir = tempdir().unwrap();
    let cloud = LocalDirProvider::new(dir.path().join("vault")).unwrap();
    create_fake_wow(dir.path(),"gpu","1","main");
    let mut cfg = AppConfig::default();
    cfg.e2ee_enabled = true;
    assert!(backup_account(&cloud,dir.path(),"_retail_","12345678#1",&mut cfg,&CryptoConfig::none(),false).await.is_err());
    assert!(cloud.get_index().await.unwrap().is_none());
}
