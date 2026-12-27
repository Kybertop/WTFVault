pub mod armory;
pub mod cloud;
pub mod config;
pub mod error;
pub mod lua_parser;
pub mod safety;
pub mod storage;
pub mod updater;
pub mod wow;

use crate::cloud::CloudProvider;
use crate::config::{AccountSyncState, AddOnsSyncMode, AppConfig, PortableVaultSettings};
use crate::error::{Result, VaultError};
use crate::safety::conflict::{compute_sync_diff, SyncDiff, SyncState};
use crate::safety::guards::{evaluate_empty_account_guard, GuardAlert, ProcessChecker};
use crate::safety::restore::{restore_snapshot_with_progress, RestoreOptions, RollbackReceipt};
use crate::storage::bundle::{
    checkpoint_path, load_checkpoint, pack_bundle_chunks, remove_checkpoint, save_checkpoint,
    PendingSyncCheckpoint, ProgressCallback, SyncProgress, CHUNK_SIZE,
};
use crate::storage::crypto::{compress_zstd, decompress_zstd, CryptoConfig};
use crate::storage::snapshot::{
    build_local_snapshot, AccountIndexEntry, CloudIndex, SnapshotHistoryEntry, SnapshotManifest,
};
use crate::wow::addons::scan_addons_dir;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupMode {
    SettingsOnly,
    SettingsAndAddons,
    ConfigDefault,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupOptions {
    pub mode: BackupMode,
    #[serde(default)]
    pub force_overwrite: bool,
    #[serde(default = "default_true")]
    pub clean_replace: bool,
    #[serde(default)]
    pub prune_other_accounts: Vec<String>,
}

impl Default for BackupOptions {
    fn default() -> Self {
        Self {
            mode: BackupMode::SettingsOnly,
            force_overwrite: false,
            clean_replace: false,
            prune_other_accounts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudAccountSummary {
    pub account_key: String,
    pub flavor: String,
    pub account_id: String,
    pub nickname: Option<String>,
    pub source_machine_name: String,
    pub last_updated_utc: DateTime<Utc>,
    pub saved_vars_count: usize,
    pub total_uncompressed_bytes: u64,
    pub addon_count: usize,
    pub addon_names: Vec<String>,
    pub exists_locally: bool,
    pub latest_manifest_path: String,
    pub history: Vec<SnapshotHistoryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupConflictInfo {
    pub state: SyncState,
    pub cloud_hash: String,
    pub cloud_source_machine: String,
    pub cloud_timestamp_utc: DateTime<Utc>,
    pub cloud_saved_vars_count: usize,
    pub cloud_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupPreview {
    pub flavor: String,
    pub account_id: String,
    pub conflict: Option<BackupConflictInfo>,
    pub guard_alert: Option<GuardAlert>,
    pub reviewed_cloud_path: Option<String>,
    pub current_cloud_account: Option<CloudAccountSummary>,
    pub other_cloud_accounts: Vec<CloudAccountSummary>,
    pub default_include_addons: bool,
    pub local_addons_count: usize,
    pub local_addons_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudDeleteResult {
    pub deleted_account_key: String,
    pub pruned_blobs: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupResult {
    pub manifest_path: String,
    pub manifest_hash: String,
    pub uploaded_blobs: usize,
    pub deduplicated_blobs: usize,
    pub total_files: usize,
    pub total_uncompressed_bytes: u64,
    #[serde(default)]
    pub pruned_blobs: usize,
    #[serde(default)]
    pub pruned_manifests: usize,
    #[serde(default)]
    pub pruned_accounts: usize,
}

fn emit_progress(cb: &Option<ProgressCallback>, p: SyncProgress) {
    if let Some(f) = cb {
        f(p);
    }
}

fn summarize_cloud_account(
    key: &str,
    entry: &AccountIndexEntry,
    wow_root: Option<&Path>,
) -> CloudAccountSummary {
    let exists_locally = wow_root
        .map(|root| {
            root.join(&entry.flavor)
                .join("WTF")
                .join("Account")
                .join(&entry.account_id)
                .is_dir()
        })
        .unwrap_or(false);
    CloudAccountSummary {
        account_key: key.to_string(),
        flavor: entry.flavor.clone(),
        account_id: entry.account_id.clone(),
        nickname: entry.nickname.clone(),
        source_machine_name: entry.source_machine_name.clone(),
        last_updated_utc: entry.last_updated_utc,
        saved_vars_count: entry.saved_vars_count,
        total_uncompressed_bytes: entry.total_uncompressed_bytes,
        addon_count: entry.addon_names.len(),
        addon_names: entry.addon_names.clone(),
        exists_locally,
        latest_manifest_path: entry.latest_manifest_path.clone(),
        history: entry.history.clone(),
    }
}

pub async fn fetch_cloud_manifest(
    provider: &dyn CloudProvider,
    manifest_path: &str,
) -> Result<SnapshotManifest> {
    let zst = provider.get_manifest(manifest_path).await?;
    let json = decompress_zstd(&zst)?;
    Ok(serde_json::from_slice(&json)?)
}

pub async fn list_cloud_accounts(
    provider: &dyn CloudProvider,
    wow_root: Option<&Path>,
) -> Result<Vec<CloudAccountSummary>> {
    let Some(index) = provider.get_index().await? else {
        return Ok(Vec::new());
    };
    let mut out: Vec<CloudAccountSummary> = index
        .accounts
        .iter()
        .map(|(k, e)| summarize_cloud_account(k, e, wow_root))
        .collect();
    out.sort_by(|a, b| b.last_updated_utc.cmp(&a.last_updated_utc));
    Ok(out)
}

pub async fn get_backup_preview(
    provider: &dyn CloudProvider,
    wow_root: &Path,
    flavor: &str,
    account_id: &str,
    config: &AppConfig,
) -> Result<BackupPreview> {
    let key = AppConfig::account_key(flavor, account_id);
    let built = build_local_snapshot(wow_root, flavor, account_id, config, config.e2ee_enabled)?;
    let index = provider.get_index().await?;

    let flavor_root = wow_root.join(flavor);
    let addons_scan = scan_addons_dir(&flavor_root);
    let local_addons_count = addons_scan.addons.len();
    let local_addons_bytes: u64 = addons_scan.addons.iter().map(|a| a.total_bytes).sum();

    let mut current_cloud_account = None;
    let mut other_cloud_accounts = Vec::new();
    let mut conflict = None;
    let mut guard_alert = None;

    if let Some(idx) = index.as_ref() {
        for (k, entry) in &idx.accounts {
            let summary = summarize_cloud_account(k, entry, Some(wow_root));
            if k == &key {
                current_cloud_account = Some(summary);
                guard_alert = evaluate_empty_account_guard(&built.manifest, entry);
                let diff = compute_sync_diff(
                    &built.manifest,
                    Some(entry),
                    None,
                    config.base_manifest_hash(flavor, account_id),
                );
                if matches!(diff.state, SyncState::Conflict | SyncState::CloudAhead) {
                    conflict = Some(BackupConflictInfo {
                        state: diff.state,
                        cloud_hash: entry.latest_manifest_hash.clone(),
                        cloud_source_machine: entry.source_machine_name.clone(),
                        cloud_timestamp_utc: entry.last_updated_utc,
                        cloud_saved_vars_count: entry.saved_vars_count,
                        cloud_bytes: entry.total_uncompressed_bytes,
                    });
                }
            } else {
                other_cloud_accounts.push(summary);
            }
        }
    }

    other_cloud_accounts.sort_by(|a, b| b.last_updated_utc.cmp(&a.last_updated_utc));

    Ok(BackupPreview {
        flavor: flavor.to_string(),
        account_id: account_id.to_string(),
        conflict,
        guard_alert,
        reviewed_cloud_path: current_cloud_account.as_ref().map(|a| a.latest_manifest_path.clone()),
        current_cloud_account,
        other_cloud_accounts,
        default_include_addons: config.backup_scope.addons_files,
        local_addons_count,
        local_addons_bytes,
    })
}

/// Safely garbage-collects any blobs in the cloud that are not referenced by any remaining
/// account's latest manifest in `index`. If any remaining account's manifest cannot be
/// fetched, aborts blob deletion cleanly so live data is never harmed.
async fn prune_orphaned_cloud_blobs(
    provider: &dyn CloudProvider,
    index: &CloudIndex,
    known_manifests: &BTreeMap<String, &SnapshotManifest>,
) -> Result<usize> {
    let mut referenced = BTreeSet::new();

    for (acc_key, entry) in &index.accounts {
        for version in &entry.history {
            if version.manifest_path == entry.latest_manifest_path { continue; }
            let Ok(previous) = fetch_cloud_manifest(provider, &version.manifest_path).await else { return Ok(0) };
            if previous.chunks.is_empty() {
                referenced.extend(previous.files.values().map(|f| f.sha256.clone()));
            } else {
                referenced.extend(previous.chunks.iter().map(|c| c.sha256.clone()));
            }
        }
        let fetched_manifest;
        let manifest: &SnapshotManifest = if let Some(m) = known_manifests.get(acc_key) {
            m
        } else {
            match fetch_cloud_manifest(provider, &entry.latest_manifest_path).await {
                Ok(m) => {
                    fetched_manifest = m;
                    &fetched_manifest
                }
                Err(_) => {
                    // Safety first: if we cannot inspect a remaining account's manifest,
                    // skip blob GC rather than risking deleting a blob it needs.
                    return Ok(0);
                }
            }
        };

        if !manifest.chunks.is_empty() {
            for chunk in &manifest.chunks {
                referenced.insert(chunk.sha256.clone());
            }
        } else {
            for file in manifest.files.values() {
                referenced.insert(file.sha256.clone());
            }
        }
    }

    let all_blobs = provider.list_blobs().await?;
    let orphans: Vec<String> = all_blobs
        .into_iter()
        .filter(|sha| !referenced.contains(sha))
        .collect();

    if orphans.is_empty() {
        return Ok(0);
    }

    provider.delete_blobs(&orphans).await
}

pub async fn delete_cloud_account(
    provider: &dyn CloudProvider,
    flavor: &str,
    account_id: &str,
) -> Result<CloudDeleteResult> {
    let key = AppConfig::account_key(flavor, account_id);
    let mut index = provider
        .get_index()
        .await?
        .unwrap_or_else(CloudIndex::new);

    index.accounts.remove(&key);
    index.updated_utc = Utc::now();
    provider.put_index(&index).await?;

    let _ = provider
        .delete_account_snapshots_dir(flavor, account_id)
        .await;

    let known = BTreeMap::new();
    let pruned_blobs = prune_orphaned_cloud_blobs(provider, &index, &known)
        .await
        .unwrap_or(0);

    Ok(CloudDeleteResult {
        deleted_account_key: key,
        pruned_blobs,
    })
}

pub async fn compare_account_with_cloud(
    provider: &dyn CloudProvider,
    wow_root: &Path,
    flavor: &str,
    account_id: &str,
    config: &AppConfig,
) -> Result<SyncDiff> {
    let built = build_local_snapshot(wow_root, flavor, account_id, config, config.e2ee_enabled)?;
    let index = provider.get_index().await?;
    let key = AppConfig::account_key(flavor, account_id);
    let cloud_entry = index.as_ref().and_then(|idx| idx.accounts.get(&key));
    let cloud_manifest = match cloud_entry {
        Some(entry) => fetch_cloud_manifest(provider, &entry.latest_manifest_path)
            .await.map(Some)?,
        None => None,
    };
    let base_hash = config.base_manifest_hash(flavor, account_id);
    let latest_write = built.manifest.files.keys()
        .filter(|rel| rel.starts_with("WTF/"))
        .filter_map(|rel| std::fs::metadata(wow_root.join(flavor).join(rel)).ok()?.modified().ok()).max();
    let mut diff = compute_sync_diff(
        &built.manifest,
        cloud_entry,
        cloud_manifest.as_ref(),
        base_hash,
    );
    if let Some(time) = latest_write { diff.local_timestamp_utc = time.into(); }
    // A portable restore deliberately preserves local GPU / monitor settings.
    if let (Some(last), Some(base), Some(remote)) = (config.account_sync_states.get(&key), base_hash, cloud_entry) {
        if last.last_snapshot_hash == diff.local_hash && last.provider == provider.display_name() {
            diff.state = if base == remote.latest_manifest_hash || diff.local_hash == remote.latest_manifest_hash {
                SyncState::InSync
            } else {
                SyncState::CloudAhead
            };
        }
    }
    Ok(diff)
}

pub async fn backup_account(
    provider: &dyn CloudProvider,
    wow_root: &Path,
    flavor: &str,
    account_id: &str,
    config: &mut AppConfig,
    crypto: &CryptoConfig,
    force_overwrite: bool,
) -> Result<BackupResult> {
    backup_account_with_options(
        provider,
        wow_root,
        flavor,
        account_id,
        None,
        config,
        crypto,
        BackupOptions {
            mode: BackupMode::ConfigDefault,
            force_overwrite,
            clean_replace: false,
            prune_other_accounts: Vec::new(),
        },
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn backup_account_with_progress(
    provider: &dyn CloudProvider,
    wow_root: &Path,
    flavor: &str,
    account_id: &str,
    checkpoint_dir: Option<&Path>,
    config: &mut AppConfig,
    crypto: &CryptoConfig,
    force_overwrite: bool,
    progress: Option<ProgressCallback>,
) -> Result<BackupResult> {
    backup_account_with_options(
        provider,
        wow_root,
        flavor,
        account_id,
        checkpoint_dir,
        config,
        crypto,
        BackupOptions {
            mode: BackupMode::ConfigDefault,
            force_overwrite,
            clean_replace: false,
            prune_other_accounts: Vec::new(),
        },
        progress,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn backup_account_with_options(
    provider: &dyn CloudProvider,
    wow_root: &Path,
    flavor: &str,
    account_id: &str,
    checkpoint_dir: Option<&Path>,
    config: &mut AppConfig,
    crypto: &CryptoConfig,
    options: BackupOptions,
    progress: Option<ProgressCallback>,
) -> Result<BackupResult> {
    let key = AppConfig::account_key(flavor, account_id);
    if config.e2ee_enabled && !crypto.is_enabled() {
        return Err(VaultError::Cloud("Unlock encryption before uploading.".into()));
    }
    let encrypted = config.e2ee_enabled;

    let mut effective_cfg = config.clone();
    match options.mode {
        BackupMode::SettingsOnly => {
            effective_cfg.backup_scope.addons_files = false;
        }
        BackupMode::SettingsAndAddons => {
            effective_cfg.backup_scope.addons_files = true;
            effective_cfg.addons_sync_mode = AddOnsSyncMode::FullMirror;
        }
        BackupMode::ConfigDefault => {}
    }

    let scan_msg = match options.mode {
        BackupMode::SettingsOnly => "Scanning WTF settings & SavedVariables...",
        BackupMode::SettingsAndAddons | BackupMode::ConfigDefault => {
            "Scanning WTF settings & Interface/AddOns..."
        }
    };

    emit_progress(
        &progress,
        SyncProgress {
            account_key: key.clone(),
            operation: "backup".into(),
            phase: "scanning".into(),
            percent: 5.0,
            completed_bytes: 0,
            total_bytes: 0,
            completed_items: 0,
            total_items: 0,
            speed_bytes_per_sec: 0,
            eta_seconds: None,
            message: scan_msg.into(),
        },
    );

    let mut built = build_local_snapshot(wow_root, flavor, account_id, &effective_cfg, encrypted)?;
    if built.manifest.files.is_empty() {
        return Err(VaultError::EmptyAccountGuard("No files selected for backup.".into()));
    }
    let mut index = provider
        .get_index()
        .await?
        .unwrap_or_else(CloudIndex::new);

    let initial_accounts = serde_json::to_value(&index.accounts)?;
    let accounts_to_prune: Vec<String> = options
        .prune_other_accounts
        .iter()
        .filter(|k| *k != &key && index.accounts.contains_key(*k))
        .cloned()
        .collect();

    if let Some(cloud_entry) = index.accounts.get(&key) {
        let up_to_date = !options.force_overwrite
            && cloud_entry.nickname.as_deref() == config.nickname_for(flavor,account_id)
            && accounts_to_prune.is_empty()
            && cloud_entry.latest_manifest_hash == built.manifest.manifest_hash
            && (!options.clean_replace || cloud_entry.history.len() <= 1);
        if up_to_date {
            config.set_base_manifest_hash(flavor, account_id, built.manifest.manifest_hash.clone());
            config.account_sync_states.insert(
                key.clone(),
                AccountSyncState {
                    last_synced_utc: Utc::now(),
                    last_snapshot_id: cloud_entry.latest_manifest_path.clone(),
                    last_snapshot_hash: built.manifest.manifest_hash.clone(),
                    last_total_bytes: built.manifest.total_uncompressed_bytes,
                    last_file_count: built.manifest.files.len(),
                    provider: provider.display_name().to_string(),
                },
            );
            emit_progress(
                &progress,
                SyncProgress {
                    account_key: key,
                    operation: "backup".into(),
                    phase: "done".into(),
                    percent: 100.0,
                    completed_bytes: 0,
                    total_bytes: 0,
                    completed_items: 0,
                    total_items: 0,
                    speed_bytes_per_sec: 0,
                    eta_seconds: Some(0),
                    message: "Already up to date (0 bytes uploaded).".into(),
                },
            );
            return Ok(BackupResult {
                manifest_path: cloud_entry.latest_manifest_path.clone(),
                manifest_hash: built.manifest.manifest_hash,
                uploaded_blobs: 0,
                deduplicated_blobs: 1,
                total_files: built.manifest.files.len(),
                total_uncompressed_bytes: built.manifest.total_uncompressed_bytes,
                pruned_blobs: 0,
                pruned_manifests: 0,
                pruned_accounts: 0,
            });
        }
        if !options.force_overwrite {
            if built.manifest.saved_vars_count == 0 {
                if let Some(alert) = evaluate_empty_account_guard(&built.manifest, cloud_entry) {
                    return Err(VaultError::EmptyAccountGuard(alert.reasons.join(" ")));
                }
            }
            let diff = compute_sync_diff(
                &built.manifest,
                Some(cloud_entry),
                None,
                config.base_manifest_hash(flavor, account_id),
            );
            if diff.state == SyncState::Conflict || diff.state == SyncState::CloudAhead {
                return Err(VaultError::Conflict(format!(
                    "Cloud snapshot ({}) from {} is newer or diverged; confirm overwrite or restore first.",
                    cloud_entry.latest_manifest_hash, cloud_entry.source_machine_name
                )));
            }
            {
                if let Some(alert) = evaluate_empty_account_guard(&built.manifest, cloud_entry) {
                    return Err(VaultError::EmptyAccountGuard(alert.reasons.join(" ")));
                }
            }
        }
    }

    emit_progress(
        &progress,
        SyncProgress {
            account_key: key.clone(),
            operation: "backup".into(),
            phase: "packing".into(),
            percent: 15.0,
            completed_bytes: 0,
            total_bytes: built.manifest.total_uncompressed_bytes,
            completed_items: 0,
            total_items: built.manifest.files.len(),
            speed_bytes_per_sec: 0,
            eta_seconds: None,
            message: format!(
                "Packing {} files into compressed bundle...",
                built.manifest.files.len()
            ),
        },
    );

    let plain = CryptoConfig::none();
    let (chunks_meta, chunks_data) = pack_bundle_chunks(&built.raw_files, if encrypted { crypto } else { &plain }, CHUNK_SIZE)?;
    let total_chunks = chunks_meta.len();
    let total_upload_bytes: u64 = chunks_meta.iter().map(|c| c.size_bytes).sum();

    let cp_path = checkpoint_dir.map(|d| checkpoint_path(d, flavor, account_id));
    let mut cp = cp_path
        .as_deref()
        .and_then(load_checkpoint)
        .filter(|c| c.snapshot_hash == built.manifest.manifest_hash)
        .unwrap_or_else(|| PendingSyncCheckpoint {
            snapshot_hash: built.manifest.manifest_hash.clone(),
            chunk_hashes: chunks_meta.iter().map(|c| c.sha256.clone()).collect(),
            uploaded_indices: Vec::new(),
        });
    if let Some(p) = cp_path.as_deref() {
        let _ = save_checkpoint(p, &cp);
    }

    let mut uploaded_blobs = 0usize;
    let mut deduplicated_blobs = 0usize;
    let mut completed_bytes = 0u64;
    let start_instant = Instant::now();
    let mut freshly_uploaded_bytes = 0u64;

    for (idx, chunk) in chunks_meta.iter().enumerate() {
        let already_in_cp = cp.uploaded_indices.contains(&idx);
        let exists_remote = provider.has_blob(&chunk.sha256).await?;
        if already_in_cp && exists_remote || exists_remote {
            deduplicated_blobs += 1;
            completed_bytes += chunk.size_bytes;
            if !cp.uploaded_indices.contains(&idx) {
                cp.uploaded_indices.push(idx);
                if let Some(p) = cp_path.as_deref() {
                    let _ = save_checkpoint(p, &cp);
                }
            }
            let pct = 20.0 + (completed_bytes as f32 / total_upload_bytes.max(1) as f32) * 68.0;
            emit_progress(
                &progress,
                SyncProgress {
                    account_key: key.clone(),
                    operation: "backup".into(),
                    phase: "uploading".into(),
                    percent: pct.min(88.0),
                    completed_bytes,
                    total_bytes: total_upload_bytes,
                    completed_items: idx + 1,
                    total_items: total_chunks,
                    speed_bytes_per_sec: 0,
                    eta_seconds: None,
                    message: format!("Chunk {}/{} already on cloud.", idx + 1, total_chunks),
                },
            );
            continue;
        }

        let pct_before = 20.0 + (completed_bytes as f32 / total_upload_bytes.max(1) as f32) * 68.0;
        emit_progress(
            &progress,
            SyncProgress {
                account_key: key.clone(),
                operation: "backup".into(),
                phase: "uploading".into(),
                percent: pct_before.min(87.0),
                completed_bytes,
                total_bytes: total_upload_bytes,
                completed_items: idx,
                total_items: total_chunks,
                speed_bytes_per_sec: 0,
                eta_seconds: None,
                message: format!("Uploading bundle chunk {}/{}...", idx + 1, total_chunks),
            },
        );

        provider.upload_blob(&chunk.sha256, &chunks_data[idx]).await?;
        uploaded_blobs += 1;
        completed_bytes += chunk.size_bytes;
        freshly_uploaded_bytes += chunk.size_bytes;
        cp.uploaded_indices.push(idx);
        if let Some(p) = cp_path.as_deref() {
            let _ = save_checkpoint(p, &cp);
        }

        let elapsed = start_instant.elapsed().as_secs_f64().max(0.05);
        let speed = (freshly_uploaded_bytes as f64 / elapsed) as u64;
        let remaining = total_upload_bytes.saturating_sub(completed_bytes);
        let eta = if speed > 0 { Some(remaining / speed) } else { None };
        let pct = 20.0 + (completed_bytes as f32 / total_upload_bytes.max(1) as f32) * 68.0;

        emit_progress(
            &progress,
            SyncProgress {
                account_key: key.clone(),
                operation: "backup".into(),
                phase: "uploading".into(),
                percent: pct.min(88.0),
                completed_bytes,
                total_bytes: total_upload_bytes,
                completed_items: idx + 1,
                total_items: total_chunks,
                speed_bytes_per_sec: speed,
                eta_seconds: eta,
                message: format!("Uploaded bundle chunk {}/{}.", idx + 1, total_chunks),
            },
        );
    }

    built.manifest.chunks = chunks_meta;

    let ts = format!("{}-{}", Utc::now().format("%Y%m%dT%H%M%SZ"), uuid::Uuid::new_v4());
    let manifest_path = format!("snapshots/{flavor}/{account_id}/{ts}.manifest.json.zst");
    let manifest_json = serde_json::to_vec(&built.manifest)?;
    let manifest_zst = compress_zstd(&manifest_json, 3)?;
    provider.put_manifest(&manifest_path, &manifest_zst).await?;

    let new_history_entry = SnapshotHistoryEntry {
        manifest_path: manifest_path.clone(),
        manifest_hash: built.manifest.manifest_hash.clone(),
        created_utc: built.manifest.created_utc,
        machine_name: config.machine_name.clone(),
        saved_vars_count: built.manifest.saved_vars_count,
        total_uncompressed_bytes: built.manifest.total_uncompressed_bytes,
    };

    let history = if options.clean_replace {
        vec![new_history_entry]
    } else {
        let mut h = index
            .accounts
            .get(&key)
            .map(|e| e.history.clone())
            .unwrap_or_default();
        h.insert(0, new_history_entry);
        h.truncate(20);
        h
    };

    let addon_names = built.manifest.addons_manifest.iter().map(|a| a.folder_name.clone()).collect();

    let mut pruned_account_targets: Vec<(String, String)> = Vec::new();
    for prune_key in &accounts_to_prune {
        if let Some(removed) = index.accounts.remove(prune_key) {
            pruned_account_targets.push((removed.flavor, removed.account_id));
        }
    }

    index.updated_utc = Utc::now();
    index.accounts.insert(
        key.clone(),
        AccountIndexEntry {
            flavor: flavor.to_string(),
            account_id: account_id.to_string(),
            nickname: config.nickname_for(flavor, account_id).map(String::from),
            latest_manifest_path: manifest_path.clone(),
            latest_manifest_hash: built.manifest.manifest_hash.clone(),
            last_updated_utc: built.manifest.created_utc,
            source_machine_id: config.machine_id.clone(),
            source_machine_name: config.machine_name.clone(),
            saved_vars_count: built.manifest.saved_vars_count,
            total_uncompressed_bytes: built.manifest.total_uncompressed_bytes,
            companion_populated: built.manifest.companion_populated,
            addon_names,
            history,
        },
    );
    // Do not publish over another PC's changes during a long bundle upload.
    let latest = provider.get_index().await?.unwrap_or_else(CloudIndex::new);
    if serde_json::to_value(&latest.accounts)? != initial_accounts {
        return Err(VaultError::Conflict("Cloud changed during upload. Compare again.".into()));
    }
    provider.put_index(&index).await?;
    let committed = provider.get_index().await?.ok_or_else(|| VaultError::Cloud("Missing cloud index after upload".into()))?;
    if committed.accounts.get(&key).map(|a| &a.latest_manifest_path) != Some(&manifest_path) {
        return Err(VaultError::Conflict("Could not verify cloud update. Compare again.".into()));
    }

    // Post-commit cleanup: remove superseded manifests, pruned accounts' folders, and orphaned blobs.
    // Runs strictly AFTER the new snapshot and index.json are safely committed.
    let mut pruned_manifests = 0usize;
    let mut pruned_blobs = 0usize;
    let pruned_accounts = pruned_account_targets.len();

    if options.clean_replace || !pruned_account_targets.is_empty() {
        emit_progress(
            &progress,
            SyncProgress {
                account_key: key.clone(),
                operation: "backup".into(),
                phase: "cleaning".into(),
                percent: 93.0,
                completed_bytes: total_upload_bytes,
                total_bytes: total_upload_bytes,
                completed_items: total_chunks,
                total_items: total_chunks,
                speed_bytes_per_sec: 0,
                eta_seconds: None,
                message: "Cleaning old cloud snapshots & superseded AddOn bundles...".into(),
            },
        );

        if options.clean_replace {
            if let Ok(existing_manifests) = provider.list_snapshots(flavor, account_id).await {
                for old_path in existing_manifests {
                    if old_path != manifest_path && provider.delete_manifest(&old_path).await.is_ok()
                    {
                        pruned_manifests += 1;
                    }
                }
            }
        }

        for (pf, pacc) in &pruned_account_targets {
            let _ = provider.delete_account_snapshots_dir(pf, pacc).await;
        }

        let mut known = BTreeMap::new();
        known.insert(key.clone(), &built.manifest);
        pruned_blobs = prune_orphaned_cloud_blobs(provider, &index, &known)
            .await
            .unwrap_or(0);
    }

    // Remember user's preferred backup scope when explicitly chosen
    match options.mode {
        BackupMode::SettingsOnly => {
            config.backup_scope.addons_files = false;
        }
        BackupMode::SettingsAndAddons => {
            config.backup_scope.addons_files = true;
            config.addons_sync_mode = AddOnsSyncMode::FullMirror;
        }
        BackupMode::ConfigDefault => {}
    }

    config.set_base_manifest_hash(flavor, account_id, built.manifest.manifest_hash.clone());
    config.account_sync_states.insert(
        key.clone(),
        AccountSyncState {
            last_synced_utc: Utc::now(),
            last_snapshot_id: ts,
            last_snapshot_hash: built.manifest.manifest_hash.clone(),
            last_total_bytes: built.manifest.total_uncompressed_bytes,
            last_file_count: built.manifest.files.len(),
            provider: provider.display_name().to_string(),
        },
    );

    if let Some(p) = cp_path.as_deref() {
        remove_checkpoint(p);
    }

    let cleanup_note = if pruned_blobs > 0 || pruned_accounts > 0 {
        let mut parts = Vec::new();
        if pruned_blobs > 0 {
            parts.push(format!("{pruned_blobs} old bundle(s) deleted"));
        }
        if pruned_accounts > 0 {
            parts.push(format!("{pruned_accounts} old account(s) removed"));
        }
        format!(" - {}", parts.join(", "))
    } else {
        String::new()
    };

    emit_progress(
        &progress,
        SyncProgress {
            account_key: key,
            operation: "backup".into(),
            phase: "done".into(),
            percent: 100.0,
            completed_bytes: total_upload_bytes,
            total_bytes: total_upload_bytes,
            completed_items: total_chunks,
            total_items: total_chunks,
            speed_bytes_per_sec: 0,
            eta_seconds: Some(0),
            message: format!(
                "Backup complete ({} files packed into {} chunk(s){cleanup_note}).",
                built.manifest.files.len(),
                total_chunks
            ),
        },
    );

    Ok(BackupResult {
        manifest_path,
        manifest_hash: built.manifest.manifest_hash,
        uploaded_blobs,
        deduplicated_blobs,
        total_files: built.manifest.files.len(),
        total_uncompressed_bytes: built.manifest.total_uncompressed_bytes,
        pruned_blobs,
        pruned_manifests,
        pruned_accounts,
    })
}

pub async fn restore_account_from_cloud(
    provider: &dyn CloudProvider,
    wow_root: &Path,
    flavor: &str,
    account_id: &str,
    manifest_path: Option<&str>,
    data_dir: &Path,
    config: &mut AppConfig,
    crypto: &CryptoConfig,
    process_checker: &dyn ProcessChecker,
    options: &RestoreOptions,
) -> Result<RollbackReceipt> {
    restore_account_from_cloud_with_progress(
        provider,
        wow_root,
        flavor,
        account_id,
        manifest_path,
        data_dir,
        config,
        crypto,
        process_checker,
        options,
        None,
    )
    .await
}

pub async fn restore_account_from_cloud_with_progress(
    provider: &dyn CloudProvider,
    wow_root: &Path,
    flavor: &str,
    account_id: &str,
    manifest_path: Option<&str>,
    data_dir: &Path,
    config: &mut AppConfig,
    crypto: &CryptoConfig,
    process_checker: &dyn ProcessChecker,
    options: &RestoreOptions,
    progress: Option<ProgressCallback>,
) -> Result<RollbackReceipt> {
    let key = AppConfig::account_key(flavor, account_id);
    emit_progress(
        &progress,
        SyncProgress {
            account_key: key.clone(),
            operation: "restore".into(),
            phase: "downloading".into(),
            percent: 2.0,
            completed_bytes: 0,
            total_bytes: 0,
            completed_items: 0,
            total_items: 0,
            speed_bytes_per_sec: 0,
            eta_seconds: None,
            message: "Fetching cloud backup manifest...".into(),
        },
    );

    let cloud = provider.get_index().await?.ok_or_else(|| VaultError::Cloud("Missing cloud index".into()))?;
    let entry = cloud.accounts.get(&key).ok_or_else(|| VaultError::AccountNotFound(key.clone()))?;
    let target_manifest_path = match manifest_path {
        Some(p) if p == entry.latest_manifest_path || entry.history.iter().any(|h| h.manifest_path == p) => p.to_string(),
        Some(_) => return Err(VaultError::Conflict("Snapshot unavailable. Compare again.".into())),
        None => entry.latest_manifest_path.clone(),
    };

    let manifest = fetch_cloud_manifest(provider, &target_manifest_path).await?;
    let expected = if target_manifest_path == entry.latest_manifest_path {
        &entry.latest_manifest_hash
    } else {
        &entry.history.iter().find(|h| h.manifest_path == target_manifest_path)
            .ok_or_else(|| VaultError::Conflict("Unknown snapshot".into()))?.manifest_hash
    };
    if &manifest.manifest_hash != expected || manifest.account_id != account_id || manifest.flavor != flavor || manifest.compute_content_hash() != manifest.manifest_hash {
        return Err(VaultError::Cloud("Cloud snapshot identity or checksum mismatch".into()));
    }
    let receipt = restore_snapshot_with_progress(
        provider,
        &manifest,
        wow_root,
        data_dir,
        crypto,
        process_checker,
        options,
        progress,
    )
    .await?;
    // Record cloud manifest hash as our base AND compute restored local hash so auto-sync never treats restored files as dirty
    let synced_hash = build_local_snapshot(wow_root, flavor, account_id, config, crypto.is_enabled())
        ?.manifest.manifest_hash;
    if config.nickname_for(flavor,account_id).is_none() {
        if let Some(alias) = &entry.nickname {
            config.set_nickname(flavor,account_id,alias.clone());
        }
    }
    let seeded = config.applied_template_characters.entry(key.clone()).or_default();
    for path in manifest.files.keys() {
        let parts: Vec<_> = path.split('/').collect();
        if parts.len() >= 6 && parts[1] == "Account" && parts[3] != "SavedVariables" {
            let character = format!("{}::{}", parts[3], parts[4]);
            if !seeded.contains(&character) { seeded.push(character); }
        }
    }
    config.set_base_manifest_hash(flavor, account_id, manifest.manifest_hash.clone());
    config.account_sync_states.insert(
        key,
        AccountSyncState {
            last_synced_utc: Utc::now(),
            last_snapshot_id: target_manifest_path,
            last_snapshot_hash: synced_hash,
            last_total_bytes: manifest.total_uncompressed_bytes,
            last_file_count: manifest.files.len(),
            provider: provider.display_name().to_owned(),
        },
    );
    Ok(receipt)
}

pub const PORTABLE_SETTINGS_PATH: &str = "settings.json";

pub async fn push_portable_settings(
    provider: &dyn CloudProvider,
    config: &AppConfig,
) -> Result<()> {
    let portable = config.to_portable_settings();
    if let Ok(bytes) = provider.get_manifest(PORTABLE_SETTINGS_PATH).await {
        let remote: PortableVaultSettings = serde_json::from_slice(&bytes)?;
        if remote.updated_utc > portable.updated_utc {
            return Err(VaultError::Conflict("Cloud preferences changed. Refresh first.".into()));
        }
    }
    let bytes = serde_json::to_vec_pretty(&portable)?;
    provider.put_manifest(PORTABLE_SETTINGS_PATH, &bytes).await
}

pub async fn pull_portable_settings(
    provider: &dyn CloudProvider,
    config: &mut AppConfig,
) -> Result<bool> {
    let bytes = match provider.get_manifest(PORTABLE_SETTINGS_PATH).await {
        Ok(b) => b,
        Err(_) => return Ok(false),
    };
    let remote: PortableVaultSettings = serde_json::from_slice(&bytes)?;
    Ok(config.apply_portable_settings(&remote))
}
