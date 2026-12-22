mod commands;
mod model_proxy;
mod daemon;
mod tray;

use daemon::QueuedRestore;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{RunEvent, WindowEvent};
use tokio::sync::Mutex;
use wtfvault_core::auction::AuctionEngine;
use wtfvault_core::cloud::{CloudProvider, GoogleDriveProvider, LocalDirProvider, MegaProvider};
use wtfvault_core::config::{default_data_dir, AppConfig, CloudProviderKind};

pub struct AppState {
    pub data_dir: PathBuf,
    pub config_path: PathBuf,
    pub config: Mutex<AppConfig>,
    pub mega_provider: MegaProvider,
    pub e2ee_passphrase: Mutex<Option<String>>,
    pub queued_restore: Mutex<Option<QueuedRestore>>,
    pub auction: Arc<AuctionEngine>,
}

impl AppState {
    pub fn new() -> Self {
        let data_dir = default_data_dir();
        let config_path = data_dir.join("config.json");
        let config = AppConfig::load_or_default(&config_path).unwrap_or_default();
        let auction = Arc::new(AuctionEngine::new(data_dir.clone()));
        Self {
            data_dir,
            config_path,
            config: Mutex::new(config),
            mega_provider: MegaProvider::new(),
            e2ee_passphrase: Mutex::new(None),
            queued_restore: Mutex::new(None),
            auction,
        }
    }

    pub fn resolve_provider(&self, cfg: &AppConfig) -> Result<Box<dyn CloudProvider>, String> {
        match cfg.active_cloud_provider {
            CloudProviderKind::Mega => Ok(Box::new(self.mega_provider.clone())),
            CloudProviderKind::GoogleDrive => {
                Ok(Box::new(GoogleDriveProvider::new(cfg.google_drive.clone())))
            }
            CloudProviderKind::Local => {
                let dir = cfg
                    .local_vault_dir
                    .as_deref()
                    .ok_or_else(|| "Local backup vault folder is not configured".to_string())?;
                let local = LocalDirProvider::new(dir).map_err(|e| e.to_string())?;
                Ok(Box::new(local))
            }
        }
    }

    pub async fn snapshot_context(&self) -> (AppConfig, Option<String>, PathBuf) {
        let cfg = self.config.lock().await.clone();
        let pass = self.e2ee_passphrase.lock().await.clone();
        (cfg, pass, self.data_dir.clone())
    }

    pub async fn save_config(&self, cfg: AppConfig) {
        let _ = cfg.save(&self.config_path);
        *self.config.lock().await = cfg;
    }

    pub async fn set_queued_restore(&self, queued: QueuedRestore) {
        *self.queued_restore.lock().await = Some(queued);
    }

    pub async fn take_queued_restore(&self) -> Option<QueuedRestore> {
        self.queued_restore.lock().await.take()
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt::try_init();
    let app_state = Arc::new(AppState::new());

    let zam_cache_dir = app_state.data_dir.join("cache");
    let app = tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("zam", move |_ctx, request, responder| {
            model_proxy::handle_zam_request(zam_cache_dir.clone(), request, responder);
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .manage(app_state.clone())
        .invoke_handler(tauri::generate_handler![
            commands::get_app_state,
            commands::detect_wow_installations,
            commands::install_companion_addon,
            commands::open_external_url,
            commands::update_settings,
            commands::set_active_cloud_provider,
            commands::set_main_account,
            commands::set_main_character_template,
            commands::copy_character_settings_cmd,
            commands::delete_ghost_characters_cmd,
            commands::cleanup_characters_cmd,
            commands::mega_login,
            commands::mega_logout,
            commands::discover_all_accounts,
            commands::rename_account,
            commands::scan_flavor_addons,
            commands::inspect_saved_variables,
            commands::clear_addon_settings_cmd,
            commands::compare_with_cloud,
            commands::get_backup_preview_cmd,
            commands::list_cloud_accounts_cmd,
            commands::delete_cloud_account_cmd,
            commands::run_backup,
            commands::run_restore,
            commands::list_rollbacks_cmd,
            commands::undo_rollback_cmd,
            commands::google_drive_login,
            commands::google_drive_logout,
            commands::set_e2ee_passphrase,
            commands::trigger_popout,
            commands::dismiss_popout,
            commands::check_for_update,
            commands::install_update_and_relaunch,
            commands::get_changelog,
            commands::sync_cloud_settings,
            commands::get_armory_profile,
            commands::list_wow_realms,
            commands::check_character_name_realms_cmd,
            commands::get_auction_status,
            commands::save_blizzard_api_credentials,
            commands::clear_blizzard_api_credentials,
            commands::sync_auction_region,
            commands::search_auction_items,
            commands::get_auction_item_details,
            commands::toggle_auction_favorite,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            tray::setup_tray(&handle)?;
            let st_init = app_state.clone();
            tauri::async_runtime::spawn(async move {
                let cfg = st_init.config.lock().await.clone();
                if cfg.auto_install_addon {
                    if let Some(root) = cfg.wow_root.as_deref() {
                        let _ = commands::ensure_companion_addon_for_root(root);
                    }
                }
            });
            daemon::start_background_daemon(handle, app_state.clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "popout" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("failed to build WTFVault Tauri application");

    app.run(|_app_handle, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() {
                api.prevent_exit();
            }
        }
    });
}
