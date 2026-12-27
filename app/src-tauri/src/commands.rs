use crate::daemon::{show_popout, PopoutPayload};
use crate::AppState;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use wtfvault_core::cloud::{AuthStatus, CloudProvider, GoogleDriveProvider, StorageQuota};
use wtfvault_core::config::{
    AddOnsSyncMode, AppConfig, BackupScope, CloudProviderKind, ConfigWtfRestoreMode,
    GoogleDriveSettings, MainCharacterRef,
};
use wtfvault_core::lua_parser::editor::{clear_addon_settings, ClearScope, ClearSettingsResult};
use wtfvault_core::lua_parser::parser::{parse_saved_variables, LuaTreeNode};
use wtfvault_core::lua_parser::profiles::{detect_profiles, DetectedProfileInfo};
use wtfvault_core::safety::conflict::SyncDiff;
use wtfvault_core::safety::guards::{ProcessChecker, SysinfoProcessChecker};
use wtfvault_core::safety::restore::{
    list_rollbacks, undo_rollback, RestoreOptions, RollbackReceipt,
};
use wtfvault_core::storage::atomic::atomic_write_bytes;
use wtfvault_core::storage::crypto::CryptoConfig;
use wtfvault_core::wow::addons::{scan_addons_dir, AddOnsScanResult};
use wtfvault_core::storage::bundle::SyncProgress;
use wtfvault_core::updater::{check_latest_release, download_and_verify_update, fetch_changelog, ChangelogRelease, UpdateInfo, UpdateProgress};
use wtfvault_core::wow::char_clone::{
    cleanup_characters, copy_character_settings,
    prune_applied_template_entries, CharCloneResult, CharacterCleanupResult,
};
use wtfvault_core::wow::discovery::{
    discover_accounts, discover_flavors, discover_wow_installations, AccountSummary,
    DetectedWowInstallation, FlavorInfo,
};
use wtfvault_core::{
    backup_account_with_options, compare_account_with_cloud, delete_cloud_account,
    get_backup_preview, list_cloud_accounts, pull_portable_settings, push_portable_settings,
    restore_account_from_cloud_with_progress, BackupOptions, BackupPreview, BackupResult,
    CloudAccountSummary, CloudDeleteResult,
};

pub const EMBEDDED_ADDON_VERSION: &str = "0.2.5";

pub const ADDON_FILES: &[(&str, &str)] = &[
    ("WTFVault.toc", include_str!("../../../addon/WTFVault/WTFVault.toc")),
    ("WTFVault.lua", include_str!("../../../addon/WTFVault/WTFVault.lua")),
    (
        "WTFVault_Metadata.lua",
        include_str!("../../../addon/WTFVault/WTFVault_Metadata.lua"),
    ),
    (
        "WTFVault_Exports.lua",
        include_str!("../../../addon/WTFVault/WTFVault_Exports.lua"),
    ),
    (
        "WTFVault_UI.lua",
        include_str!("../../../addon/WTFVault/WTFVault_UI.lua"),
    ),
];


pub fn ensure_companion_addon_for_root(wow_root: &std::path::Path) -> Vec<PathBuf> {
    let mut installed = Vec::new();
    for flavor in discover_flavors(wow_root) {
        if flavor.id == "_forever_" { continue; } // Do not install the Retail TOC here.
        let addon_dir = flavor
            .path
            .join("Interface")
            .join("AddOns")
            .join("WTFVault");
        let toc_path = addon_dir.join("WTFVault.toc");
        let needs_install = match std::fs::read_to_string(&toc_path) {
            Ok(txt) => !txt.contains(&format!("Version: {EMBEDDED_ADDON_VERSION}"))
                || ADDON_FILES.iter().any(|(name, _)| !addon_dir.join(name).is_file()),
            Err(_) => true,
        };
        if needs_install {
            if std::fs::create_dir_all(&addon_dir).is_ok() {
                let mut ok = true;
                for &(name, contents) in ADDON_FILES {
                    if atomic_write_bytes(&addon_dir.join(name), contents.as_bytes()).is_err() {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    installed.push(addon_dir);
                }
            }
        }
    }
    installed
}

#[derive(Debug, Clone, Serialize)]
pub struct AppBootstrapState {
    pub app_version: String,
    pub config: AppConfig,
    pub detected_wow_roots: Vec<PathBuf>,
    pub detected_installations: Vec<DetectedWowInstallation>,
    pub flavors: Vec<FlavorInfo>,
    pub running_wow_process: Option<String>,
    pub cloud_auth: AuthStatus,
    pub mega_auth: AuthStatus,
    pub google_auth: AuthStatus,
    pub cloud_quota: Option<StorageQuota>,
    pub e2ee_unlocked: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LuaInspectionResult {
    pub revision: String,
    pub file_path: PathBuf,
    pub file_bytes: u64,
    pub roots: Vec<LuaTreeNode>,
    pub profiles: Vec<DetectedProfileInfo>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SettingsPatch {
    pub wow_root: Option<PathBuf>,
    pub onboarding_completed: Option<bool>,
    pub main_account_key: Option<String>,
    pub clear_main_account: Option<bool>,
    pub backup_scope: Option<BackupScope>,
    pub auto_install_addon: Option<bool>,
    pub active_cloud_provider: Option<CloudProviderKind>,
    pub local_vault_dir: Option<PathBuf>,
    pub clear_local_vault_dir: Option<bool>,
    pub addons_sync_mode: Option<AddOnsSyncMode>,
    pub default_config_restore_mode: Option<ConfigWtfRestoreMode>,
    pub auto_sync_enabled: Option<bool>,
    pub auto_sync_require_confirmation: Option<bool>,
    pub auto_update_enabled: Option<bool>,
    pub sync_interval_minutes: Option<u64>,
    pub auto_start_enabled: Option<bool>,
    pub quiet_popouts: Option<bool>,
    pub e2ee_enabled: Option<bool>,
    pub google_drive: Option<GoogleDriveSettings>,
}

fn map_err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[tauri::command]
pub async fn get_app_state(state: State<'_, Arc<AppState>>) -> Result<AppBootstrapState, String> {
    let _operation = state.operation.lock().await;
    let (mut cfg, pass, _) = state.snapshot_context().await;
    let detected_installations = discover_wow_installations(cfg.wow_root.as_deref());
    let detected_wow_roots: Vec<PathBuf> = detected_installations
        .iter()
        .map(|i| i.path.clone())
        .collect();

    if cfg.wow_root.is_none() {
        if let Some(first) = detected_wow_roots.first() {
            cfg.wow_root = Some(first.clone());
            state.save_config(cfg.clone()).await?;
        }
    }
    if cfg.auto_install_addon && SysinfoProcessChecker.running_wow_process().is_none() {
        if let Some(root) = cfg.wow_root.as_deref() {
            let _ = ensure_companion_addon_for_root(root);
        }
    }
    let flavors = cfg
        .wow_root
        .as_deref()
        .map(discover_flavors)
        .unwrap_or_default();

    let running_wow_process = SysinfoProcessChecker.running_wow_process();
    let disconnected = || AuthStatus {
        connected: false,
        account_email: None,
        account_name: None,
    };

    let mega_auth = state
        .mega_provider
        .auth_status()
        .await
        .unwrap_or_else(|_| disconnected());
    let gd = GoogleDriveProvider::new(cfg.google_drive.clone());
    let google_auth = gd.auth_status().await.unwrap_or_else(|_| disconnected());

    let (cloud_auth, cloud_quota) = match state.resolve_provider(&cfg) {
        Ok(provider) => {
            let auth = provider.auth_status().await.unwrap_or_else(|_| disconnected());
            let quota = if auth.connected {
                provider.quota().await.ok()
            } else {
                None
            };
            (auth, quota)
        }
        Err(_) => (disconnected(), None),
    };

    Ok(AppBootstrapState {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        e2ee_unlocked: pass.is_some(),
        config: cfg,
        detected_wow_roots,
        detected_installations,
        flavors,
        running_wow_process,
        cloud_auth,
        mega_auth,
        google_auth,
        cloud_quota,
    })
}

#[tauri::command]
pub async fn set_active_cloud_provider(
    state: State<'_, Arc<AppState>>,
    provider: String,
) -> Result<AppConfig, String> {
    let _operation = state.operation.lock().await;
    let kind = match provider.as_str() {
        "mega" => CloudProviderKind::Mega,
        "google_drive" => CloudProviderKind::GoogleDrive,
        "local" => CloudProviderKind::Local,
        other => return Err(format!("Unknown cloud provider: {other}")),
    };
    let mut cfg = state.config.lock().await.clone();
    cfg.active_cloud_provider = kind;
    state.save_config(cfg.clone()).await?;
    Ok(cfg)
}

#[tauri::command]
pub async fn mega_login(
    state: State<'_, Arc<AppState>>,
    email: String,
    password: String,
    mfa_code: Option<String>,
) -> Result<AuthStatus, String> {
    let _operation = state.operation.lock().await;
    let auth = state
        .mega_provider
        .login(&email, &password, mfa_code.as_deref())
        .await
        .map_err(map_err)?;
    let mut cfg = state.config.lock().await.clone();
    cfg.active_cloud_provider = CloudProviderKind::Mega;
    let _ = pull_portable_settings(&state.mega_provider, &mut cfg).await;
    state.save_config(cfg).await?;
    Ok(auth)
}

#[tauri::command]
pub async fn mega_logout(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let _operation = state.operation.lock().await;
    state.mega_provider.logout().await.map_err(map_err)
}

#[tauri::command]
pub async fn detect_wow_installations(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<DetectedWowInstallation>, String> {
    let cfg = state.config.lock().await.clone();
    Ok(discover_wow_installations(cfg.wow_root.as_deref()))
}

#[tauri::command]
pub async fn install_companion_addon(
    wow_root: PathBuf,
    flavor: String,
) -> Result<PathBuf, String> {
    if let Some(name) = SysinfoProcessChecker.running_wow_process() {
        return Err(format!("Close {name} before installing the companion."));
    }
    if flavor == "_forever_" {
        return Err("The Retail companion is not installed on WoW Forever.".into());
    }
    let addon_dir = wow_root
        .join(&flavor)
        .join("Interface")
        .join("AddOns")
        .join("WTFVault");
    std::fs::create_dir_all(&addon_dir).map_err(map_err)?;
    for &(name, contents) in ADDON_FILES {
        atomic_write_bytes(&addon_dir.join(name), contents.as_bytes()).map_err(map_err)?;
    }
    Ok(addon_dir)
}

#[tauri::command]
pub async fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    if !url.starts_with("https://") { return Err("Only HTTPS links are supported".into()); }
    app.opener()
        .open_url(&url, None::<&str>)
        .map_err(map_err)
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, Arc<AppState>>,
    patch: SettingsPatch,
) -> Result<AppConfig, String> {
    let _operation = state.operation.lock().await;
    let mut cfg = state.config.lock().await.clone();
    if let Some(v) = patch.wow_root {
        if cfg.wow_root.as_ref() != Some(&v) {
            cfg.account_sync_states.clear();
            cfg.base_manifest_hashes.clear();
            cfg.applied_template_characters.clear();
        }
        cfg.wow_root = Some(v);
    }
    if let Some(v) = patch.onboarding_completed {
        cfg.onboarding_completed = v;
    }
    if patch.clear_main_account == Some(true) {
        cfg.main_account_key = None;
    } else if let Some(v) = patch.main_account_key {
        cfg.main_account_key = Some(v);
    }
    if let Some(v) = patch.backup_scope {
        cfg.backup_scope = v;
    }
    if let Some(v) = patch.auto_install_addon {
        cfg.auto_install_addon = v;
    }
    if let Some(v) = patch.active_cloud_provider {
        cfg.active_cloud_provider = v;
    }
    if patch.clear_local_vault_dir == Some(true) {
        cfg.local_vault_dir = None;
    } else if let Some(v) = patch.local_vault_dir {
        cfg.local_vault_dir = Some(v);
    }
    if let Some(v) = patch.addons_sync_mode {
        cfg.addons_sync_mode = v;
    }
    if let Some(v) = patch.default_config_restore_mode {
        cfg.default_config_restore_mode = v;
    }
    if let Some(v) = patch.auto_sync_enabled {
        cfg.auto_sync_enabled = v;
    }
    if let Some(v) = patch.auto_sync_require_confirmation {
        cfg.auto_sync_require_confirmation = v;
    }
    if let Some(v) = patch.auto_update_enabled {
        cfg.auto_update_enabled = v;
    }
    if let Some(v) = patch.sync_interval_minutes {
        cfg.sync_interval_minutes = v.max(5);
    }
    if let Some(v) = patch.auto_start_enabled {
        cfg.auto_start_enabled = v;
    }
    if let Some(v) = patch.quiet_popouts {
        cfg.quiet_popouts = v;
    }
    if let Some(v) = patch.e2ee_enabled {
        cfg.e2ee_enabled = v;
    }
    if let Some(v) = patch.google_drive {
        cfg.google_drive = v;
    }
    cfg.settings_updated_utc = Some(chrono::Utc::now());
    state.save_config(cfg.clone()).await?;
    spawn_push_portable_settings(state.inner().clone(), cfg.clone());
    Ok(cfg)
}

#[tauri::command]
pub async fn discover_all_accounts(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<AccountSummary>, String> {
    let cfg = state.config.lock().await.clone();
    let Some(wow_root) = cfg.wow_root.as_deref() else {
        return Ok(Vec::new());
    };
    let mut all = Vec::new();
    for flavor in discover_flavors(wow_root) {
        let mut accs = discover_accounts(wow_root, &flavor.id, &cfg).map_err(map_err)?;
        all.append(&mut accs);
    }
    Ok(all)
}

#[tauri::command]
pub async fn rename_account(
    state: State<'_, Arc<AppState>>,
    flavor: String,
    account_id: String,
    nickname: String,
) -> Result<AppConfig, String> {
    let _operation = state.operation.lock().await;
    let mut cfg = state.config.lock().await.clone();
    cfg.set_nickname(&flavor, &account_id, nickname);
    cfg.settings_updated_utc = Some(chrono::Utc::now());
    state.save_config(cfg.clone()).await?;
    spawn_push_portable_settings(state.inner().clone(), cfg.clone());
    Ok(cfg)
}

#[tauri::command]
pub async fn scan_flavor_addons(
    state: State<'_, Arc<AppState>>,
    flavor: String,
) -> Result<AddOnsScanResult, String> {
    let cfg = state.config.lock().await.clone();
    let wow_root = cfg
        .wow_root
        .ok_or_else(|| "WoW installation path is not configured".to_string())?;
    Ok(scan_addons_dir(&wow_root.join(flavor)))
}

fn setting_file(root:&std::path::Path, flavor:&str, id:&str, rel:&str) -> Result<PathBuf,String> {
    let parts:Vec<_>=rel.split('/').collect();
    if !matches!(parts.as_slice(), ["SavedVariables",_] | [_,_,"SavedVariables",_])
        || !rel.to_lowercase().ends_with(".lua") {
        return Err("Choose a SavedVariables file.".into());
    }
    let mut file=root.to_path_buf();
    for part in [flavor,"WTF","Account",id].into_iter().chain(parts) {
        if part.is_empty() || part.ends_with(['.',' ']) || part.contains(['/', '\\', ':','\0']) {
            return Err("Invalid component.".into());
        }
        file.push(part);
        if std::fs::symlink_metadata(&file).map_err(map_err)?.file_type().is_symlink() {
            return Err("Linked directories cannot be edited.".into());
        }
    }
    if !file.is_file() || !file.canonicalize().map_err(map_err)?.starts_with(root.canonicalize().map_err(map_err)?) {
        return Err("File outside the installation.".into());
    }
    Ok(file)
}

#[tauri::command]
pub async fn edit_saved_setting(
    state: State<'_,Arc<AppState>>, flavor:String, account_id:String, rel_path:String,
    path:Vec<String>, revision:String, replacement:Option<String>,
) -> Result<String,String> {
    let _operation=state.operation.lock().await;
    let (cfg,_,data)=state.snapshot_context().await;
    let root=cfg.wow_root.ok_or("Choose a WoW installation.")?;
    let file=setting_file(&root,&flavor,&account_id,&rel_path)?;
    let raw=std::fs::read_to_string(&file).map_err(map_err)?;
    if wtfvault_core::storage::crypto::sha256_hex(raw.as_bytes())!=revision {
        return Err("File changed. Reopen it before editing.".into());
    }
    let output=wtfvault_core::lua_parser::parser::edit_setting(&raw,&path,replacement.as_deref()).map_err(map_err)?;
    if output==raw {return Err("Value unchanged.".into())}
    let id=chrono::Utc::now().format("%Y%m%dT%H%M%S%fZ_edit").to_string();
    let dir=data.join("rollbacks").join(&id);
    let rel=format!("WTF/Account/{account_id}/{rel_path}");
    let receipt=RollbackReceipt {
        rollback_id:id.clone(),created_utc:chrono::Utc::now(),flavor:flavor.clone(),account_id,
        source_manifest_hash:format!("edit:{revision}"),target_flavor_root:root.join(&flavor),
        backup_dir:dir.clone(),restored_files:vec![rel.clone()],backed_up_files:vec![rel.clone()],skipped_locked_files:vec![]
    };
    if SysinfoProcessChecker.running_wow_process().is_some() {return Err("Close WoW before editing.".into())}
    atomic_write_bytes(&dir.join("files").join(&rel),raw.as_bytes()).map_err(map_err)?;
    atomic_write_bytes(&dir.join("receipt.json"),&serde_json::to_vec_pretty(&receipt).map_err(map_err)?).map_err(map_err)?;
    if std::fs::read_to_string(&file).map_err(map_err)?!=raw || SysinfoProcessChecker.running_wow_process().is_some() {
        return Err("File changed or WoW started. Edit cancelled.".into());
    }
    atomic_write_bytes(&file,output.as_bytes()).map_err(map_err)?;
    Ok(id)
}

#[tauri::command]
pub async fn inspect_saved_variables(
    state: State<'_, Arc<AppState>>,
    flavor: String,
    account_id: String,
    rel_path: String,
) -> Result<LuaInspectionResult, String> {
    let cfg = state.config.lock().await.clone();
    let wow_root = cfg
        .wow_root
        .ok_or_else(|| "WoW installation path is not configured".to_string())?;
    let target = setting_file(&wow_root,&flavor,&account_id,&rel_path)?;
    let meta = std::fs::metadata(&target).map_err(map_err)?;
    let raw_bytes = std::fs::read(&target).map_err(map_err)?;
    let raw = String::from_utf8_lossy(&raw_bytes);
    let vars = parse_saved_variables(&raw).map_err(map_err)?;
    let profiles = detect_profiles(&vars);
    let roots = vars
        .iter()
        .map(|(k, v)| v.to_tree_node(k.clone(), vec![k.clone()], 8))
        .collect();

    Ok(LuaInspectionResult {
        revision: wtfvault_core::storage::crypto::sha256_hex(&raw_bytes),
        file_path: target,
        file_bytes: meta.len(),
        roots,
        profiles,
    })
}

#[tauri::command]
pub async fn clear_addon_settings_cmd(
    state: State<'_, Arc<AppState>>,
    flavor: String,
    account_id: String,
    rel_path: String,
    scope: ClearScope,
) -> Result<ClearSettingsResult, String> {
    let _operation = state.operation.lock().await;
    if let Some(proc_name) = SysinfoProcessChecker.running_wow_process() {
        return Err(format!(
            "Cannot clear addon settings while {proc_name} is running."
        ));
    }
    let (cfg, _, data_dir) = state.snapshot_context().await;
    let wow_root = cfg
        .wow_root
        .ok_or_else(|| "WoW installation path is not configured".to_string())?;
    let target = setting_file(&wow_root,&flavor,&account_id,&rel_path)?;
    clear_addon_settings(&target, &data_dir.join("rollbacks"), scope).map_err(map_err)
}

#[tauri::command]
pub async fn compare_with_cloud(
    state: State<'_, Arc<AppState>>,
    flavor: String,
    account_id: String,
) -> Result<SyncDiff, String> {
    let cfg = state.config.lock().await.clone();
    let wow_root = cfg
        .wow_root
        .clone()
        .ok_or_else(|| "WoW installation path is not configured".to_string())?;
    let provider = state.resolve_provider(&cfg)?;
    compare_account_with_cloud(provider.as_ref(), &wow_root, &flavor, &account_id, &cfg)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn get_backup_preview_cmd(
    state: State<'_, Arc<AppState>>,
    flavor: String,
    account_id: String,
) -> Result<BackupPreview, String> {
    let cfg = state.config.lock().await.clone();
    let wow_root = cfg
        .wow_root
        .clone()
        .ok_or_else(|| "WoW installation path is not configured".to_string())?;
    let provider = state.resolve_provider(&cfg)?;
    get_backup_preview(provider.as_ref(), &wow_root, &flavor, &account_id, &cfg)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn list_cloud_accounts_cmd(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<CloudAccountSummary>, String> {
    let cfg = state.config.lock().await.clone();
    let provider = state.resolve_provider(&cfg)?;
    list_cloud_accounts(provider.as_ref(), cfg.wow_root.as_deref())
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn delete_cloud_account_cmd(
    state: State<'_, Arc<AppState>>,
    flavor: String,
    account_id: String,
) -> Result<CloudDeleteResult, String> {
    let _operation = state.operation.lock().await;
    let mut cfg = state.config.lock().await.clone();
    let provider = state.resolve_provider(&cfg)?;
    let res = delete_cloud_account(provider.as_ref(), &flavor, &account_id)
        .await
        .map_err(map_err)?;
    let key = AppConfig::account_key(&flavor, &account_id);
    cfg.account_sync_states.remove(&key);
    cfg.base_manifest_hashes.remove(&key);
    state.save_config(cfg).await?;
    Ok(res)
}

#[tauri::command]
pub async fn run_backup(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    flavor: String,
    account_id: String,
    options: BackupOptions,
    reviewed_cloud_path: Option<String>,
) -> Result<BackupResult, String> {
    let _operation = state.operation.lock().await;
    let (mut cfg, pass, data_dir) = state.snapshot_context().await;
    let wow_root = cfg
        .wow_root
        .clone()
        .ok_or_else(|| "WoW installation path is not configured".to_string())?;
    let provider = state.resolve_provider(&cfg)?;
    let crypto = pass
        .map(CryptoConfig::with_passphrase)
        .unwrap_or_else(CryptoConfig::none);
    let app_emit = app.clone();
    let progress_cb = Arc::new(move |p: SyncProgress| {
        let _ = app_emit.emit("sync-progress", &p);
    });
    if let Some(name) = SysinfoProcessChecker.running_wow_process() {
        return Err(format!("Close {name} before uploading."));
    }
    if options.force_overwrite {
        let current = provider.get_index().await.map_err(map_err)?
            .and_then(|idx| idx.accounts.get(&AppConfig::account_key(&flavor, &account_id)).map(|e| e.latest_manifest_path.clone()));
        if current.is_none() || current != reviewed_cloud_path {
            return Err("Cloud changed. Review the backup again.".into());
        }
    }
    let res = backup_account_with_options(
        provider.as_ref(),
        &wow_root,
        &flavor,
        &account_id,
        Some(&data_dir),
        &mut cfg,
        &crypto,
        options,
        Some(progress_cb),
    )
    .await;
    match res {
        Ok(ok) => {
            state.save_config(cfg).await?;
            Ok(ok)
        }
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
pub async fn run_restore(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    flavor: String,
    account_id: String,
    manifest_path: Option<String>,
    options: RestoreOptions,
    queue_if_wow_running: bool,
    reviewed_local: Option<String>,
    reviewed_cloud: Option<String>,
) -> Result<Option<RollbackReceipt>, String> {
    let _operation = state.operation.lock().await;
    let checker = SysinfoProcessChecker;
    let _ = queue_if_wow_running;
    if let Some(name) = checker.running_wow_process() {
        return Err(format!("Close {name}, then compare again."));
    }
    let (mut cfg, pass, data_dir) = state.snapshot_context().await;
    let wow_root = cfg
        .wow_root
        .clone()
        .ok_or_else(|| "WoW installation path is not configured".to_string())?;
    let provider = state.resolve_provider(&cfg)?;
    let crypto = pass
        .map(CryptoConfig::with_passphrase)
        .unwrap_or_else(CryptoConfig::none);
    let app_emit = app.clone();
    let progress_cb = Arc::new(move |p: SyncProgress| {
        let _ = app_emit.emit("sync-progress", &p);
    });
    if let Some(local) = reviewed_local {
        let diff = compare_account_with_cloud(provider.as_ref(), &wow_root, &flavor, &account_id, &cfg).await.map_err(map_err)?;
        if local != diff.local_hash || reviewed_cloud != diff.cloud_hash {
            return Err("Files changed since review. Compare again.".into());
        }
    } else if manifest_path.is_none() {
        return Err("Compare before restoring.".into());
    }
    let res = restore_account_from_cloud_with_progress(
        provider.as_ref(),
        &wow_root,
        &flavor,
        &account_id,
        manifest_path.as_deref(),
        &data_dir,
        &mut cfg,
        &crypto,
        &checker,
        &options,
        Some(progress_cb),
    )
    .await;
    match res {
        Ok(receipt) => {
            state.save_config(cfg).await?;
            Ok(Some(receipt))
        }
        Err(e) => {
            let msg = e.to_string();
            let _ = app.emit(
                "sync-progress",
                &SyncProgress {
                    account_key: AppConfig::account_key(&flavor, &account_id),
                    operation: "restore".into(),
                    phase: "error".into(),
                    percent: 0.0,
                    completed_bytes: 0,
                    total_bytes: 0,
                    completed_items: 0,
                    total_items: 0,
                    speed_bytes_per_sec: 0,
                    eta_seconds: None,
                    message: msg.clone(),
                },
            );
            Err(msg)
        }
    }
}

#[tauri::command]
pub async fn list_rollbacks_cmd(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<RollbackReceipt>, String> {
    list_rollbacks(&state.data_dir).map_err(map_err)
}

#[tauri::command]
pub async fn undo_rollback_cmd(
    state: State<'_, Arc<AppState>>,
    rollback_id: String,
) -> Result<RollbackReceipt, String> {
    let _operation = state.operation.lock().await;
    undo_rollback(&state.data_dir, &rollback_id, &SysinfoProcessChecker).map_err(map_err)
}

#[tauri::command]
pub async fn google_drive_login(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<AuthStatus, String> {
    let _operation = state.operation.lock().await;
    let mut cfg = state.config.lock().await.clone();
    let provider = GoogleDriveProvider::new(cfg.google_drive.clone());
    let app_opener = app.clone();
    let tokens = provider
        .run_loopback_oauth(|url| {
            app_opener
                .opener()
                .open_url(url, None::<&str>)
                .map_err(|e| wtfvault_core::error::VaultError::Auth(e.to_string()))
        })
        .await
        .map_err(map_err)?;
    cfg.active_cloud_provider = CloudProviderKind::GoogleDrive;
    state.save_config(cfg).await?;
    Ok(AuthStatus {
        connected: true,
        account_email: tokens.email,
        account_name: tokens.display_name,
    })
}

#[tauri::command]
pub async fn google_drive_logout() -> Result<(), String> {
    GoogleDriveProvider::clear_tokens().map_err(map_err)
}

#[tauri::command]
pub async fn set_e2ee_passphrase(
    state: State<'_, Arc<AppState>>,
    passphrase: Option<String>,
) -> Result<bool, String> {
    let mut guard = state.e2ee_passphrase.lock().await;
    *guard = passphrase.filter(|p| !p.is_empty());
    Ok(guard.is_some())
}

#[tauri::command]
pub async fn trigger_popout(app: AppHandle, payload: PopoutPayload) -> Result<(), String> {
    show_popout(&app, payload);
    Ok(())
}

#[tauri::command]
pub async fn dismiss_popout(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("popout") {
        let _ = win.hide();
    }
    Ok(())
}

#[tauri::command]
pub async fn set_main_account(
    state: State<'_, Arc<AppState>>,
    key: Option<String>,
) -> Result<AppConfig, String> {
    let _operation = state.operation.lock().await;
    let mut cfg = state.config.lock().await.clone();
    cfg.main_account_key = key.filter(|k| !k.trim().is_empty());
    cfg.settings_updated_utc = Some(chrono::Utc::now());
    state.save_config(cfg.clone()).await?;
    spawn_push_portable_settings(state.inner().clone(), cfg.clone());
    Ok(cfg)
}

#[tauri::command]
pub async fn set_main_character_template(
    state: State<'_, Arc<AppState>>,
    flavor: String,
    account_id: String,
    realm: String,
    character_name: String,
    auto_apply: bool,
) -> Result<AppConfig, String> {
    let _operation = state.operation.lock().await;
    let mut cfg = state.config.lock().await.clone();
    let acc_key = AppConfig::account_key(&flavor, &account_id);
    if let Some(name) = SysinfoProcessChecker.running_wow_process() {
        return Err(format!("Close {name} before changing the template."));
    }
    let root = cfg.wow_root.as_ref().ok_or("Select a WoW installation first")?;
    let account = discover_accounts(root, &flavor, &cfg).map_err(map_err)?.into_iter()
        .find(|a| a.account_id == account_id).ok_or("Account not found")?;
    if !character_name.is_empty() && !account.characters.iter().any(|ch| ch.name == character_name && ch.realm == realm) {
        return Err("Select an existing main character.".into());
    }
    let db = root.join(&flavor).join("WTF/Account").join(&account_id).join("SavedVariables/WTFVault.lua");
    let existing = match std::fs::read_to_string(&db) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let mut keys = String::new();
    for ch in &account.characters {
        keys.push_str(&format!("[{}] = true, ", serde_json::to_string(&format!("{} - {}", ch.name, ch.realm)).map_err(map_err)?));
    }
    let key = if character_name.is_empty() { String::new() } else { format!("{character_name} - {realm}") };
    let pending = format!("\nWTFVaultPendingMain = {{ key = {}, enabled = {}, existing = {{ {} }} }}\n",
        serde_json::to_string(&key).map_err(map_err)?, auto_apply && !key.is_empty(), keys);
    atomic_write_bytes(&db, format!("{existing}{pending}").as_bytes()).map_err(map_err)?;
    if character_name.trim().is_empty() {
        cfg.main_character_per_account.remove(&acc_key);
    } else {
        cfg.main_character_per_account.insert(
            acc_key.clone(),
            MainCharacterRef {
                realm: realm.clone(),
                character_name: character_name.clone(),
                auto_apply_to_new_chars: auto_apply,
            },
        );
        // Seed existing characters as already initialized so we only auto-apply to genuinely NEW characters
        if let Some(wow_root) = cfg.wow_root.as_deref() {
            if let Ok(accs) = discover_accounts(wow_root, &flavor, &cfg) {
                if let Some(acc) = accs.into_iter().find(|a| a.account_id == account_id) {
                    let entry = cfg.applied_template_characters.entry(acc_key).or_default();
                    for ch in acc.characters {
                        let ck = format!("{}::{}", ch.realm, ch.name);
                        if !entry.contains(&ck) {
                            entry.push(ck);
                        }
                    }
                }
            }
        }
    }
    cfg.settings_updated_utc = Some(chrono::Utc::now());
    state.save_config(cfg.clone()).await?;
    spawn_push_portable_settings(state.inner().clone(), cfg.clone());
    Ok(cfg)
}

#[tauri::command]
pub async fn copy_character_settings_cmd(
    state: State<'_, Arc<AppState>>,
    flavor: String,
    account_id: String,
    source_realm: String,
    source_char: String,
    target_realm: String,
    target_char: String,
) -> Result<CharCloneResult, String> {
    let _operation = state.operation.lock().await;
    let (mut cfg, _, data_dir) = state.snapshot_context().await;
    let wow_root = cfg
        .wow_root
        .clone()
        .ok_or_else(|| "WoW installation path is not configured".to_string())?;
    let res = copy_character_settings(
        &wow_root,
        &flavor,
        &account_id,
        &source_realm,
        &source_char,
        &target_realm,
        &target_char,
        &data_dir.join("rollbacks"),
        &SysinfoProcessChecker,
    )
    .map_err(map_err)?;

    let acc_key = AppConfig::account_key(&flavor, &account_id);
    let ck = format!("{target_realm}::{target_char}");
    let entry = cfg.applied_template_characters.entry(acc_key).or_default();
    if !entry.contains(&ck) {
        entry.push(ck);
        state.save_config(cfg).await?;
    }
    Ok(res)
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhostCharTarget {
    pub realm: String,
    pub name: String,
}


#[tauri::command]
pub async fn cleanup_characters_cmd(
    state: State<'_, Arc<AppState>>,
    flavor: String,
    account_id: String,
    targets: Vec<GhostCharTarget>,
) -> Result<CharacterCleanupResult, String> {
    let _operation = state.operation.lock().await;
    let (mut cfg, _, data_dir) = state.snapshot_context().await;
    let wow_root = cfg
        .wow_root
        .clone()
        .ok_or_else(|| "WoW installation path is not configured".to_string())?;
    let acc_key = AppConfig::account_key(&flavor, &account_id);
    let protected_main = cfg
        .main_character_per_account
        .get(&acc_key)
        .map(|m| (m.realm.as_str(), m.character_name.as_str()));
    let pairs: Vec<(String, String)> = targets.into_iter().map(|t| (t.realm, t.name)).collect();
    let res = cleanup_characters(
        &wow_root,
        &flavor,
        &account_id,
        &pairs,
        protected_main,
        &data_dir,
        &SysinfoProcessChecker,
    )
    .map_err(map_err)?;

    let deleted_pairs: Vec<(String, String)> = res
        .deleted_keys
        .iter()
        .filter_map(|k| k.split_once("::").map(|(r, c)| (r.to_string(), c.to_string())))
        .collect();
    if let Some(applied) = cfg.applied_template_characters.get_mut(&acc_key) {
        if prune_applied_template_entries(applied, &deleted_pairs) > 0 {
            state.save_config(cfg).await?;
        }
    }
    Ok(res)
}


#[tauri::command]
pub async fn check_for_update() -> Result<UpdateInfo, String> {
    check_latest_release(env!("CARGO_PKG_VERSION"))
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn install_update_and_relaunch(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    info: Option<UpdateInfo>,
) -> Result<String, String> {
    let target_info = match info {
        Some(i) => i,
        None => check_latest_release(env!("CARGO_PKG_VERSION"))
            .await
            .map_err(map_err)?,
    };
    if !target_info.update_available {
        return Ok("Already up to date.".into());
    }

    let updates_dir = state.data_dir.join("updates");
    let app_emit = app.clone();
    let cb = Arc::new(move |p: UpdateProgress| {
        let _ = app_emit.emit("update-progress", &p);
    });

    let downloaded_exe = match download_and_verify_update(&target_info, &updates_dir, Some(cb)).await {
        Ok(p) => p,
        Err(e) => {
            let msg = e.to_string();
            let _ = app.emit(
                "update-progress",
                &UpdateProgress {
                    phase: "error".into(),
                    percent: 0.0,
                    downloaded_bytes: 0,
                    total_bytes: 0,
                    message: msg.clone(),
                },
            );
            return Err(msg);
        }
    };

    let current_exe = std::env::current_exe().map_err(|e| format!("Failed to locate current exe: {e}"))?;
    let pid = std::process::id();
    let script_path = updates_dir.join("apply_update.cmd");

    let script = format!(
        "@echo off\r\nsetlocal\r\nset \"PID={pid}\"\r\nset \"SRC={}\"\r\nset \"DST={}\"\r\nfor /L %%i in (1,1,30) do (\r\n  tasklist /FI \"PID eq %PID%\" 2>NUL | find /I \"%PID%\" >NUL\r\n  if errorlevel 1 goto replace\r\n  timeout /t 1 /nobreak >NUL\r\n)\r\n:replace\r\nmove /Y \"%SRC%\" \"%DST%\" >NUL\r\nif errorlevel 1 (\r\n  timeout /t 1 /nobreak >NUL\r\n  move /Y \"%SRC%\" \"%DST%\" >NUL\r\n)\r\nstart \"\" \"%DST%\"\r\n(goto) 2>nul & del \"%~f0\"\r\n",
        downloaded_exe.display(),
        current_exe.display()
    );
    std::fs::write(&script_path, script.as_bytes())
        .map_err(|e| format!("Failed to write update helper script: {e}"))?;

    let _ = app.emit(
        "update-progress",
        &UpdateProgress {
            phase: "restarting".into(),
            percent: 100.0,
            downloaded_bytes: target_info.exe_size_bytes.unwrap_or(0),
            total_bytes: target_info.exe_size_bytes.unwrap_or(0),
            message: format!("Installing v{} and restarting WTFVault...", target_info.latest_version),
        },
    );

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", &script_path.to_string_lossy()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to spawn updater script: {e}"))?;
    }

    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    app.exit(0);
    Ok(format!("Updating to v{}", target_info.latest_version))
}

#[tauri::command]
pub async fn get_changelog() -> Result<Vec<ChangelogRelease>, String> {
    fetch_changelog(env!("CARGO_PKG_VERSION"))
        .await
        .map_err(map_err)
}


fn spawn_push_portable_settings(state: Arc<AppState>, cfg: AppConfig) {
    tauri::async_runtime::spawn(async move {
        let _operation = state.operation.lock().await;
        if state.config.lock().await.settings_updated_utc != cfg.settings_updated_utc { return; }
        if let Ok(provider) = state.resolve_provider(&cfg) {
            if matches!(provider.auth_status().await, Ok(s) if s.connected) {
                let _ = push_portable_settings(provider.as_ref(), &cfg).await;
            }
        }
    });
}

#[tauri::command]
pub async fn sync_cloud_settings(state: State<'_, Arc<AppState>>) -> Result<bool, String> {
    let _operation = state.operation.lock().await;
    let mut cfg = state.config.lock().await.clone();
    let Ok(provider) = state.resolve_provider(&cfg) else {
        return Ok(false);
    };
    if !matches!(provider.auth_status().await, Ok(s) if s.connected) {
        return Ok(false);
    }
    let merged = pull_portable_settings(provider.as_ref(), &mut cfg)
        .await
        .map_err(map_err)?;
    if merged {
        state.save_config(cfg).await?;
    }
    Ok(merged)
}


#[tauri::command]
pub async fn get_armory_profile(
    state: State<'_, Arc<AppState>>,
    region: String,
    realm: String,
    name: String,
    force_refresh: Option<bool>,
) -> Result<wtfvault_core::armory::types::ArmoryProfile, String> {
    let cfg = state.config.lock().await.clone();
    let local_data = cfg.wow_root.as_deref().and_then(|root| {
        wtfvault_core::wow::discovery::read_companion_armory_data(
            std::path::Path::new(root),
            &realm,
            &name,
        )
    });
    let cache_dir = state.data_dir.join("cache");
    wtfvault_core::armory::fetch_armory_profile(
        &region,
        &realm,
        &name,
        &cache_dir,
        local_data,
        force_refresh.unwrap_or(false),
    )
    .await
    .map_err(map_err)
}

#[tauri::command]
pub fn list_wow_realms(region: String) -> Vec<wtfvault_core::armory::realms_data::RealmInfo> {
    wtfvault_core::armory::realms_data::list_realms_for_region(&region)
}

#[tauri::command]
pub async fn check_character_name_realms_cmd(
    app: AppHandle,
    region: String,
    name: String,
    realms: Vec<wtfvault_core::armory::realms_data::RealmInfo>,
) -> Result<Vec<wtfvault_core::armory::types::NameCheckResult>, String> {
    let app_emit = app.clone();
    wtfvault_core::armory::name_check::check_character_name_realms(
        &region,
        &name,
        realms,
        move |res| {
            let _ = app_emit.emit("name-check-result", res);
        },
    )
    .await
}
