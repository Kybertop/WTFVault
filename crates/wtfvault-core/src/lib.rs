pub mod cloud;
pub mod config;
pub mod error;
pub mod lua_parser;
pub mod safety;
pub mod storage;
pub mod wow;

use crate::cloud::CloudProvider;
use crate::config::AppConfig;
use crate::error::{Result, VaultError};
use crate::safety::conflict::{compute_sync_diff, SyncDiff, SyncState};
use crate::safety::guards::{evaluate_empty_account_guard, ProcessChecker};
use crate::safety::restore::{restore_snapshot, RestoreOptions, RollbackReceipt};
use crate::storage::crypto::{compress_zstd, decompress_zstd, CryptoConfig};
use crate::storage::snapshot::{
    build_local_snapshot, encode_blob, AccountIndexEntry, CloudIndex, SnapshotHistoryEntry,
    SnapshotManifest,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupResult {
    pub manifest_path: String,
    pub manifest_hash: String,
    pub uploaded_blobs: usize,
    pub deduplicated_blobs: usize,
    pub total_files: usize,
    pub total_uncompressed_bytes: u64,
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
    let encrypted = config.e2ee_enabled && crypto.is_enabled();
    let built = build_local_snapshot(wow_root, flavor, account_id, config, encrypted)?;
    let mut index = provider
        .get_index()
        .await?
        .unwrap_or_else(CloudIndex::new);
    let key = AppConfig::account_key(flavor, account_id);

    if let Some(cloud_entry) = index.accounts.get(&key) {
        if !force_overwrite {
            // Guard 1: Empty / Fresh Account Guard
            if let Some(alert) = evaluate_empty_account_guard(&built.manifest, cloud_entry) {
                return Err(VaultError::EmptyAccountGuard(alert.reasons.join(" ")));
            }
            // Guard 4: 3-Way Conflict Check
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

    let mut uploaded_blobs = 0usize;
    let mut deduplicated_blobs = 0usize;

    for (rel_path, entry) in &built.manifest.files {
        if provider.has_blob(&entry.sha256).await? {
            deduplicated_blobs += 1;
            continue;
        }
        let raw = built
            .raw_files
            .get(rel_path)
            .ok_or_else(|| VaultError::Cloud(format!("Missing raw buffer for {rel_path}")))?;
        let encoded = encode_blob(raw, crypto)?;
        provider.upload_blob(&entry.sha256, &encoded).await?;
        uploaded_blobs += 1;
    }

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
        key,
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
    let target_manifest_path = match manifest_path {
        Some(p) => p.to_string(),
        None => {
            let index = provider
                .get_index()
                .await?
                .ok_or_else(|| VaultError::Cloud("No cloud index found".into()))?;
            let key = AppConfig::account_key(flavor, account_id);
            index
                .accounts
                .get(&key)
                .ok_or_else(|| VaultError::AccountNotFound(key))?
                .latest_manifest_path
                .clone()
        }
    };

    let manifest = fetch_cloud_manifest(provider, &target_manifest_path).await?;
    let receipt = restore_snapshot(
        provider,
        &manifest,
        wow_root,
        data_dir,
        crypto,
        process_checker,
        options,
    )
    .await?;

    config.set_base_manifest_hash(flavor, account_id, manifest.manifest_hash);
    Ok(receipt)
}
