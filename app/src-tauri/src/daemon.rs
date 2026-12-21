use crate::AppState;
use notify::RecursiveMode;
use notify_debouncer_mini::new_debouncer;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};
use wtfvault_core::safety::guards::{ProcessChecker, SysinfoProcessChecker};
use wtfvault_core::safety::restore::RestoreOptions;
use wtfvault_core::storage::crypto::CryptoConfig;
use wtfvault_core::config::AppConfig;
use wtfvault_core::wow::char_clone::copy_character_settings;
use wtfvault_core::wow::discovery::{discover_accounts, discover_flavors};
use wtfvault_core::storage::bundle::SyncProgress;
use wtfvault_core::safety::conflict::SyncState;
use wtfvault_core::{backup_account, compare_account_with_cloud, restore_account_from_cloud_with_progress};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConfirmationPayload {
    pub flavor: String,
    pub account_id: String,
    pub state: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PopoutPayload {
    pub severity: String,
    pub title: String,
    pub message: String,
    pub account_id: Option<String>,
}

pub fn show_popout(app: &AppHandle, payload: PopoutPayload) {
    if let Some(win) = app.get_webview_window("popout") {
        if let Ok(Some(monitor)) = win.current_monitor() {
            let size = monitor.size();
            let x = (size.width as i32) - 380;
            let y = (size.height as i32) - 180;
            let _ = win.set_position(PhysicalPosition::new(x.max(16), y.max(16)));
        }
        let _ = win.emit("popout-alert", &payload);
        let _ = win.show();
    }
}

pub fn start_background_daemon(app: AppHandle, state: Arc<AppState>) {
    let app_loop = app.clone();
    let state_loop = state.clone();
    tauri::async_runtime::spawn(async move {
        let checker = SysinfoProcessChecker;
        let mut was_wow_running = false;
        let mut ticks_since_sync: u64 = 0;

        loop {
            tokio::time::sleep(Duration::from_secs(10)).await;
            let running = checker.running_wow_process();
            let is_running = running.is_some();

            if is_running != was_wow_running {
                let _ = app_loop.emit("wow-process-changed", &running);
            }

            if was_wow_running && !is_running {
                tokio::time::sleep(Duration::from_secs(3)).await;
                if let Some(queued) = state_loop.take_queued_restore().await {
                    let (cfg_snapshot, passphrase, data_dir) = state_loop.snapshot_context().await;
                    if let (Some(wow_root), Ok(provider)) = (
                        cfg_snapshot.wow_root.clone(),
                        state_loop.resolve_provider(&cfg_snapshot),
                    ) {
                        let crypto = passphrase
                            .map(CryptoConfig::with_passphrase)
                            .unwrap_or_else(CryptoConfig::none);
                        let mut cfg_mut = cfg_snapshot;
                        let acc_key = AppConfig::account_key(&queued.flavor, &queued.account_id);
                        let _ = app_loop.emit(
                            "sync-progress",
                            &SyncProgress {
                                account_key: acc_key.clone(),
                                operation: "restore".into(),
                                phase: "downloading".into(),
                                percent: 2.0,
                                completed_bytes: 0,
                                total_bytes: 0,
                                completed_items: 0,
                                total_items: 0,
                                speed_bytes_per_sec: 0,
                                eta_seconds: None,
                                message: "WoW closed - starting automatic download from cloud...".into(),
                            },
                        );
                        let app_emit = app_loop.clone();
                        let progress_cb = Arc::new(move |p: SyncProgress| {
                            let _ = app_emit.emit("sync-progress", &p);
                        });
                        let res = restore_account_from_cloud_with_progress(
                            provider.as_ref(),
                            &wow_root,
                            &queued.flavor,
                            &queued.account_id,
                            queued.manifest_path.as_deref(),
                            &data_dir,
                            &mut cfg_mut,
                            &crypto,
                            &checker,
                            &queued.options,
                            Some(progress_cb),
                        )
                        .await;
                        match res {
                            Ok(_) => {
                                state_loop.save_config(cfg_mut).await;
                                let _ = app_loop.emit("wtf-files-changed", ());
                                show_popout(
                                    &app_loop,
                                    PopoutPayload {
                                        severity: "success".into(),
                                        title: "Queued restore completed".into(),
                                        message: format!(
                                            "Account {} restored cleanly after WoW exited.",
                                            queued.account_id
                                        ),
                                        account_id: Some(queued.account_id),
                                    },
                                );
                            }
                            Err(e) => {
                                let msg = e.to_string();
                                let _ = app_loop.emit(
                                    "sync-progress",
                                    &SyncProgress {
                                        account_key: acc_key,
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
                                show_popout(
                                    &app_loop,
                                    PopoutPayload {
                                        severity: "error".into(),
                                        title: "Queued restore failed".into(),
                                        message: msg,
                                        account_id: Some(queued.account_id),
                                    },
                                );
                            }
                        }
                    }
                } else {
                    auto_apply_main_templates(&app_loop, &state_loop).await;
                    run_auto_sync_cycle(&app_loop, &state_loop).await;
                    ticks_since_sync = 0;
                }
            }

            was_wow_running = is_running;
            ticks_since_sync += 10;

            let interval_secs = {
                let cfg = state_loop.config.lock().await;
                if cfg.auto_sync_enabled {
                    cfg.sync_interval_minutes.max(5) * 60
                } else {
                    u64::MAX
                }
            };

            if !is_running && ticks_since_sync >= interval_secs {
                ticks_since_sync = 0;
                run_auto_sync_cycle(&app_loop, &state_loop).await;
            }
        }
    });

    let app_watch = app;
    let state_watch = state;
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let Ok(rt) = rt else { return };

        // Wait until wow_root is configured (handles fresh installs where user picks path in wizard)
        let watch_target = loop {
            let wow_root = rt.block_on(async { state_watch.config.lock().await.wow_root.clone() });
            if let Some(root) = wow_root {
                let acc_dir = root.join("_retail_").join("WTF").join("Account");
                if acc_dir.is_dir() {
                    break acc_dir;
                }
                let wtf_dir = root.join("_retail_").join("WTF");
                if wtf_dir.is_dir() {
                    break wtf_dir;
                }
            }
            std::thread::sleep(Duration::from_secs(5));
        };

        let app_emit = app_watch.clone();
        if let Ok(mut debouncer) = new_debouncer(
            Duration::from_millis(1500),
            move |res: notify_debouncer_mini::DebounceEventResult| {
                if let Ok(events) = res {
                    let relevant = events.iter().any(|ev| {
                        let name = ev
                            .path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        if name.ends_with(".bak") || name.ends_with(".tmp") || name == "cache.md5" {
                            return false;
                        }
                        name.ends_with(".lua") || ev.path.is_dir() || name.is_empty()
                    });
                    if relevant {
                        let _ = app_emit.emit("wtf-files-changed", ());
                    }
                }
            },
        ) {
            let _ = debouncer
                .watcher()
                .watch(&watch_target, RecursiveMode::Recursive);
            loop {
                std::thread::sleep(Duration::from_secs(60));
            }
        }
    });
}

async fn run_auto_sync_cycle(app: &AppHandle, state: &Arc<AppState>) {
    let (mut cfg, passphrase, _) = state.snapshot_context().await;
    let Some(wow_root) = cfg.wow_root.clone() else {
        return;
    };
    let Ok(provider) = state.resolve_provider(&cfg) else {
        return;
    };
    if !matches!(provider.auth_status().await, Ok(s) if s.connected) {
        return;
    }
    let crypto = passphrase
        .map(CryptoConfig::with_passphrase)
        .unwrap_or_else(CryptoConfig::none);

    let cloud_index = provider.get_index().await.ok().flatten();
    for flavor in discover_flavors(&wow_root) {
        if let Ok(accounts) = discover_accounts(&wow_root, &flavor.id, &cfg) {
            for acc in accounts {
                let acc_key = AppConfig::account_key(&flavor.id, &acc.account_id);
                let is_tracked_in_cloud = cloud_index
                    .as_ref()
                    .map(|idx| idx.accounts.contains_key(&acc_key))
                    .unwrap_or(false);
                let is_main = cfg.main_account_key.as_deref() == Some(acc_key.as_str());
                if !is_tracked_in_cloud && !is_main {
                    continue;
                }
                let Ok(diff) = compare_account_with_cloud(
                    provider.as_ref(),
                    &wow_root,
                    &flavor.id,
                    &acc.account_id,
                    &cfg,
                )
                .await
                else {
                    continue;
                };

                if diff.state == SyncState::InSync {
                    continue;
                }

                // Never silently overwrite cloud if confirmation is required (default), if cloud is ahead/conflicting, or if guard fired
                let must_confirm = cfg.auto_sync_require_confirmation
                    || matches!(diff.state, SyncState::CloudAhead | SyncState::Conflict)
                    || diff.guard_alert.is_some();

                if must_confirm {
                    let label = acc.nickname.as_deref().unwrap_or(&acc.account_id);
                    let state_str = match diff.state {
                        SyncState::CloudAhead => "cloud_ahead",
                        SyncState::LocalAhead => "local_ahead",
                        SyncState::Conflict => "conflict",
                        SyncState::NoCloudSnapshot => "no_cloud_snapshot",
                        SyncState::InSync => "in_sync",
                    };
                    let summary = match diff.state {
                        SyncState::CloudAhead => format!(
                            "Newer cloud backup found for {label} ({} files). Review before downloading.",
                            diff.cloud_saved_vars_count.unwrap_or(0)
                        ),
                        SyncState::Conflict => format!(
                            "Both this PC and Cloud changed for {label}. Review and choose direction."
                        ),
                        _ => format!(
                            "Local changes detected for {label} ({} files). Confirm before uploading to Cloud.",
                            diff.local_saved_vars_count
                        ),
                    };
                    let _ = app.emit(
                        "sync-confirmation-needed",
                        &SyncConfirmationPayload {
                            flavor: flavor.id.clone(),
                            account_id: acc.account_id.clone(),
                            state: state_str.into(),
                            summary,
                        },
                    );
                    continue;
                }

                match backup_account(
                    provider.as_ref(),
                    &wow_root,
                    &flavor.id,
                    &acc.account_id,
                    &mut cfg,
                    &crypto,
                    false,
                )
                .await
                {
                    Ok(res) if res.uploaded_blobs > 0 && !cfg.quiet_popouts => {
                        show_popout(
                            app,
                            PopoutPayload {
                                severity: "success".into(),
                                title: "Backup synced".into(),
                                message: format!(
                                    "Account {} synced ({} updated blobs).",
                                    acc.nickname.as_deref().unwrap_or(&acc.account_id),
                                    res.uploaded_blobs
                                ),
                                account_id: Some(acc.account_id),
                            },
                        );
                    }
                    _ => {}
                }
            }
        }
    }
    state.save_config(cfg).await;
}

#[derive(Debug, Clone)]
pub struct QueuedRestore {
    pub flavor: String,
    pub account_id: String,
    pub manifest_path: Option<String>,
    pub options: RestoreOptions,
}

async fn auto_apply_main_templates(app: &AppHandle, state: &Arc<AppState>) {
    let checker = SysinfoProcessChecker;
    if checker.running_wow_process().is_some() {
        return;
    }
    let (mut cfg, _, data_dir) = state.snapshot_context().await;
    let Some(wow_root) = cfg.wow_root.clone() else {
        return;
    };
    let templates = cfg.main_character_per_account.clone();
    let mut changed = false;

    for (acc_key, tmpl) in templates {
        if !tmpl.auto_apply_to_new_chars {
            continue;
        }
        let Some((flavor, account_id)) = acc_key.split_once("::") else {
            continue;
        };
        let Ok(accounts) = discover_accounts(&wow_root, flavor, &cfg) else {
            continue;
        };
        let Some(acc) = accounts.into_iter().find(|a| a.account_id == account_id) else {
            continue;
        };
        for ch in acc.characters {
            if ch.realm.eq_ignore_ascii_case(&tmpl.realm)
                && ch.name.eq_ignore_ascii_case(&tmpl.character_name)
            {
                continue;
            }
            let ck = format!("{}::{}", ch.realm, ch.name);
            let already = cfg
                .applied_template_characters
                .get(&acc_key)
                .map(|v| v.contains(&ck))
                .unwrap_or(false);
            if already {
                continue;
            }
            if let Ok(res) = copy_character_settings(
                &wow_root,
                flavor,
                account_id,
                &tmpl.realm,
                &tmpl.character_name,
                &ch.realm,
                &ch.name,
                &data_dir.join("rollbacks"),
                &checker,
            ) {
                cfg.applied_template_characters
                    .entry(acc_key.clone())
                    .or_default()
                    .push(ck);
                changed = true;
                show_popout(
                    app,
                    PopoutPayload {
                        severity: "success".into(),
                        title: "New character template applied".into(),
                        message: format!(
                            "Copied {} settings & {} addon profiles to {}.",
                            res.source,
                            res.updated_profile_addons.len(),
                            res.target
                        ),
                        account_id: Some(account_id.to_string()),
                    },
                );
            }
        }
    }

    if changed {
        state.save_config(cfg).await;
    }
}
