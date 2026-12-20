use crate::daemon::{show_popout, PopoutPayload, QueuedRestore};
use crate::AppState;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;
use wtfvault_core::cloud::{AuthStatus, CloudProvider, GoogleDriveProvider, StorageQuota};
use wtfvault_core::config::{AddOnsSyncMode, AppConfig, ConfigWtfRestoreMode, GoogleDriveSettings};
use wtfvault_core::lua_parser::editor::{clear_addon_settings, ClearScope, ClearSettingsResult};
use wtfvault_core::lua_parser::parser::{parse_saved_variables, LuaTreeNode};
use wtfvault_core::lua_parser::profiles::{detect_profiles, DetectedProfileInfo};
use wtfvault_core::safety::conflict::SyncDiff;
use wtfvault_core::safety::guards::{ProcessChecker, SysinfoProcessChecker};
use wtfvault_core::safety::restore::{
    list_rollbacks, undo_rollback, RestoreOptions, RollbackReceipt,
};
use wtfvault_core::storage::crypto::CryptoConfig;
use wtfvault_core::wow::addons::{scan_addons_dir, AddOnsScanResult};
use wtfvault_core::wow::discovery::{
    detect_wow_install_roots, discover_accounts, discover_flavors, AccountSummary, FlavorInfo,
};
use wtfvault_core::{
    backup_account, compare_account_with_cloud, restore_account_from_cloud, BackupResult,
};

#[derive(Debug, Clone, Serialize)]
pub struct AppBootstrapState {
    pub config: AppConfig,
    pub detected_wow_roots: Vec<PathBuf>,
    pub flavors: Vec<FlavorInfo>,
    pub running_wow_process: Option<String>,
    pub cloud_auth: AuthStatus,
    pub cloud_quota: Option<StorageQuota>,
    pub e2ee_unlocked: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LuaInspectionResult {
    pub file_path: PathBuf,
    pub file_bytes: u64,
    pub roots: Vec<LuaTreeNode>,
    pub profiles: Vec<DetectedProfileInfo>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SettingsPatch {
    pub wow_root: Option<PathBuf>,
    pub addons_sync_mode: Option<AddOnsSyncMode>,
    pub default_config_restore_mode: Option<ConfigWtfRestoreMode>,
    pub auto_sync_enabled: Option<bool>,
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
    let (mut cfg, pass, _) = state.snapshot_context().await;
    let detected = detect_wow_install_roots();
    if cfg.wow_root.is_none() {
        if let Some(first) = detected.first() {
            cfg.wow_root = Some(first.clone());
            state.save_config(cfg.clone()).await;
        }
    }

    let flavors = cfg
        .wow_root
        .as_deref()
        .map(discover_flavors)
        .unwrap_or_default();

    let running_wow_process = SysinfoProcessChecker.running_wow_process();
    let provider = GoogleDriveProvider::new(cfg.google_drive.clone());
    let cloud_auth = provider.auth_status().await.unwrap_or(AuthStatus {
        connected: false,
        account_email: None,
        account_name: None,
    });
    let cloud_quota = if cloud_auth.connected {
        provider.quota().await.ok()
    } else {
        None
    };

    Ok(AppBootstrapState {
        e2ee_unlocked: pass.is_some(),
        config: cfg,
        detected_wow_roots: detected,
        flavors,
        running_wow_process,
        cloud_auth,
        cloud_quota,
    })
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, Arc<AppState>>,
    patch: SettingsPatch,
) -> Result<AppConfig, String> {
    let mut cfg = state.config.lock().await.clone();
    if let Some(v) = patch.wow_root {
        cfg.wow_root = Some(v);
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
    state.save_config(cfg.clone()).await;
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
    let mut cfg = state.config.lock().await.clone();
    cfg.set_nickname(&flavor, &account_id, nickname);
    state.save_config(cfg.clone()).await;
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
    let mut target = wow_root
        .join(&flavor)
        .join("WTF")
        .join("Account")
        .join(&account_id);
    for part in rel_path.split('/') {
        if !part.is_empty() && part != "." && part != ".." {
            target.push(part);
        }
    }
    let meta = std::fs::metadata(&target).map_err(map_err)?;
    let raw_bytes = std::fs::read(&target).map_err(map_err)?;
    let raw = String::from_utf8_lossy(&raw_bytes);
    let vars = parse_saved_variables(&raw).map_err(map_err)?;
    let profiles = detect_profiles(&vars);
    let roots = vars
        .iter()
        .map(|(k, v)| v.to_tree_node(k.clone(), vec![k.clone()], 4))
        .collect();

    Ok(LuaInspectionResult {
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
    if let Some(proc_name) = SysinfoProcessChecker.running_wow_process() {
        return Err(format!(
            "Cannot clear addon settings while {proc_name} is running."
        ));
    }
    let (cfg, _, data_dir) = state.snapshot_context().await;
    let wow_root = cfg
        .wow_root
        .ok_or_else(|| "WoW installation path is not configured".to_string())?;
    let mut target = wow_root
        .join(&flavor)
        .join("WTF")
        .join("Account")
        .join(&account_id);
    for part in rel_path.split('/') {
        if !part.is_empty() && part != "." && part != ".." {
            target.push(part);
        }
    }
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
    let provider = GoogleDriveProvider::new(cfg.google_drive.clone());
    compare_account_with_cloud(&provider, &wow_root, &flavor, &account_id, &cfg)
        .await
        .map_err(map_err)
}

#[tauri::command]
pub async fn run_backup(
    state: State<'_, Arc<AppState>>,
    flavor: String,
    account_id: String,
    force_overwrite: bool,
) -> Result<BackupResult, String> {
    let (mut cfg, pass, _) = state.snapshot_context().await;
    let wow_root = cfg
        .wow_root
        .clone()
        .ok_or_else(|| "WoW installation path is not configured".to_string())?;
    let provider = GoogleDriveProvider::new(cfg.google_drive.clone());
    let crypto = pass
        .map(CryptoConfig::with_passphrase)
        .unwrap_or_else(CryptoConfig::none);
    let res = backup_account(
        &provider,
        &wow_root,
        &flavor,
        &account_id,
        &mut cfg,
        &crypto,
        force_overwrite,
    )
    .await
    .map_err(map_err)?;
    state.save_config(cfg).await;
    Ok(res)
}

#[tauri::command]
pub async fn run_restore(
    state: State<'_, Arc<AppState>>,
    flavor: String,
    account_id: String,
    manifest_path: Option<String>,
    options: RestoreOptions,
    queue_if_wow_running: bool,
) -> Result<Option<RollbackReceipt>, String> {
    let checker = SysinfoProcessChecker;
    if let Some(proc_name) = checker.running_wow_process() {
        if queue_if_wow_running {
            state
                .set_queued_restore(QueuedRestore {
                    flavor,
                    account_id,
                    manifest_path,
                    options,
                })
                .await;
            return Ok(None);
        }
        return Err(format!("WoW is currently running ({proc_name}). Close WoW or queue restore."));
    }

    let (mut cfg, pass, data_dir) = state.snapshot_context().await;
    let wow_root = cfg
        .wow_root
        .clone()
        .ok_or_else(|| "WoW installation path is not configured".to_string())?;
    let provider = GoogleDriveProvider::new(cfg.google_drive.clone());
    let crypto = pass
        .map(CryptoConfig::with_passphrase)
        .unwrap_or_else(CryptoConfig::none);
    let receipt = restore_account_from_cloud(
        &provider,
        &wow_root,
        &flavor,
        &account_id,
        manifest_path.as_deref(),
        &data_dir,
        &mut cfg,
        &crypto,
        &checker,
        &options,
    )
    .await
    .map_err(map_err)?;
    state.save_config(cfg).await;
    Ok(Some(receipt))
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
    undo_rollback(&state.data_dir, &rollback_id, &SysinfoProcessChecker).map_err(map_err)
}

#[tauri::command]
pub async fn google_drive_login(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<AuthStatus, String> {
    let cfg = state.config.lock().await.clone();
    let provider = GoogleDriveProvider::new(cfg.google_drive);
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
