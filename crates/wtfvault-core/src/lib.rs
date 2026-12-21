pub mod armory;
pub mod auction;
pub mod cloud;
pub mod config;
pub mod error;
pub mod lua_parser;
pub mod safety;
pub mod storage;
pub mod updater;
pub mod wow;

use crate::cloud::CloudProvider;
use crate::config::{AccountSyncState, AppConfig, PortableVaultSettings};
use crate::error::{Result, VaultError};
use crate::safety::conflict::{compute_sync_diff, SyncDiff, SyncState};
use crate::safety::guards::{evaluate_empty_account_guard, ProcessChecker};
use crate::safety::restore::{restore_snapshot_with_progress, RestoreOptions, RollbackReceipt};
use crate::storage::bundle::{
    checkpoint_path, load_checkpoint, pack_bundle_chunks, remove_checkpoint, save_checkpoint,
    PendingSyncCheckpoint, ProgressCallback, SyncProgress, CHUNK_SIZE,
};
use crate::storage::crypto::{compress_zstd, decompress_zstd, CryptoConfig};
use crate::storage::snapshot::{
    build_local_snapshot, AccountIndexEntry, CloudIndex, SnapshotHistoryEntry, SnapshotManifest,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupResult {
    pub manifest_path: String,
    pub manifest_hash: String,
    pub uploaded_blobs: usize,
    pub deduplicated_blobs: usize,
    pub total_files: usize,
    pub total_uncompressed_bytes: u64,
}

fn emit_progress(cb: &Option<ProgressCallback>, p: SyncProgress) {
    if let Some(f) = cb {
        f(p);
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
            .await
            .ok(),
        None => None,
    };
    let base_hash = config.base_manifest_hash(flavor, account_id);
    Ok(compute_sync_diff(
        &built.manifest,
        cloud_entry,
        cloud_manifest.as_ref(),
        base_hash,
    ))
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
    backup_account_with_progress(
        provider,
        wow_root,
        flavor,
        account_id,
        None,
        config,
        crypto,
        force_overwrite,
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
    let key = AppConfig::account_key(flavor, account_id);
    let encrypted = config.e2ee_enabled && crypto.is_enabled();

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
            message: "Scanning WTF & AddOns files...".into(),
        },
    );

    let mut built = build_local_snapshot(wow_root, flavor, account_id, config, encrypted)?;
    let mut index = provider
        .get_index()
        .await?
        .unwrap_or_else(CloudIndex::new);

    if let Some(cloud_entry) = index.accounts.get(&key) {
        if !force_overwrite && cloud_entry.latest_manifest_hash == built.manifest.manifest_hash {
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
            });
        }
        if !force_overwrite {
            if let Some(alert) = evaluate_empty_account_guard(&built.manifest, cloud_entry) {
                return Err(VaultError::EmptyAccountGuard(alert.reasons.join(" ")));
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

    let (chunks_meta, chunks_data) = pack_bundle_chunks(&built.raw_files, crypto, CHUNK_SIZE)?;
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
            let pct = 20.0 + (completed_bytes as f32 / total_upload_bytes.max(1) as f32) * 72.0;
            emit_progress(
                &progress,
                SyncProgress {
                    account_key: key.clone(),
                    operation: "backup".into(),
                    phase: "uploading".into(),
                    percent: pct.min(92.0),
                    completed_bytes,
                    total_bytes: total_upload_bytes,
                    completed_items: idx + 1,
                    total_items: total_chunks,
                    speed_bytes_per_sec: 0,
                    eta_seconds: None,
                    message: format!("Resuming: chunk {}/{} already on cloud.", idx + 1, total_chunks),
                },
            );
            continue;
        }

        let pct_before = 20.0 + (completed_bytes as f32 / total_upload_bytes.max(1) as f32) * 72.0;
        emit_progress(
            &progress,
            SyncProgress {
                account_key: key.clone(),
                operation: "backup".into(),
                phase: "uploading".into(),
                percent: pct_before.min(91.0),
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
        let pct = 20.0 + (completed_bytes as f32 / total_upload_bytes.max(1) as f32) * 72.0;

        emit_progress(
            &progress,
            SyncProgress {
                account_key: key.clone(),
                operation: "backup".into(),
                phase: "uploading".into(),
                percent: pct.min(92.0),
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

    let ts = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let manifest_path = format!("snapshots/{flavor}/{account_id}/{ts}.manifest.json.zst");
    let manifest_json = serde_json::to_vec(&built.manifest)?;
    let manifest_zst = compress_zstd(&manifest_json, 3)?;
    provider.put_manifest(&manifest_path, &manifest_zst).await?;

    let mut history = index
        .accounts
        .get(&key)
        .map(|e| e.history.clone())
        .unwrap_or_default();
    history.insert(
        0,
        SnapshotHistoryEntry {
            manifest_path: manifest_path.clone(),
            manifest_hash: built.manifest.manifest_hash.clone(),
            created_utc: built.manifest.created_utc,
            machine_name: config.machine_name.clone(),
            saved_vars_count: built.manifest.saved_vars_count,
            total_uncompressed_bytes: built.manifest.total_uncompressed_bytes,
        },
    );
    history.truncate(20);

    let addon_names: Vec<String> = built
        .manifest
        .addons_manifest
        .iter()
        .map(|a| a.folder_name.clone())
        .collect();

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
    provider.put_index(&index).await?;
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
                "Backup complete ({} files packed into {} chunk(s)).",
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

    let target_manifest_path = match manifest_path {
        Some(p) => p.to_string(),
        None => {
            let index = provider
                .get_index()
                .await?
                .ok_or_else(|| VaultError::Cloud("No cloud index found".into()))?;
            index
                .accounts
                .get(&key)
                .ok_or_else(|| VaultError::AccountNotFound(key.clone()))?
                .latest_manifest_path
                .clone()
        }
    };

    let manifest = fetch_cloud_manifest(provider, &target_manifest_path).await?;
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
        .map(|b| b.manifest.manifest_hash)
        .unwrap_or_else(|_| manifest.manifest_hash.clone());
    config.set_base_manifest_hash(flavor, account_id, manifest.manifest_hash.clone());
    config.account_sync_states.insert(
        key,
        AccountSyncState {
            last_synced_utc: Utc::now(),
            last_snapshot_id: target_manifest_path,
            last_snapshot_hash: synced_hash,
            last_total_bytes: manifest.total_uncompressed_bytes,
            last_file_count: manifest.files.len(),
            provider: format!("{:?}", config.active_cloud_provider),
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
