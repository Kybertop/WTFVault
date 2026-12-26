use crate::cloud::CloudProvider;
use crate::config::ConfigWtfRestoreMode;
use crate::error::{Result, VaultError};
use crate::lua_parser::editor::set_restore_pending_sync_cvars;
use crate::safety::guards::ProcessChecker;
use crate::storage::atomic::atomic_write_bytes;
use crate::storage::bundle::{unpack_bundle_chunks, ProgressCallback, SyncProgress};
use crate::storage::crypto::{sha256_hex, CryptoConfig};
use crate::storage::snapshot::{decode_blob, FileKind, SnapshotManifest};
use crate::wow::config_wtf::{
    merge_portable_config_wtf, parse_config_wtf, serialize_config_wtf, set_sync_cvars_disabled,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreOptions {
    pub config_wtf_mode: ConfigWtfRestoreMode,
    pub override_blizzard_server_sync: bool,
    pub restore_addons: bool,
    pub rollback_retention: usize,
    #[serde(default)]
    pub force_while_wow_running: bool,
}

impl Default for RestoreOptions {
    fn default() -> Self {
        Self {
            config_wtf_mode: ConfigWtfRestoreMode::PortableOnly,
            override_blizzard_server_sync: false,
            restore_addons: true,
            rollback_retention: 5,
            force_while_wow_running: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackReceipt {
    pub rollback_id: String,
    pub created_utc: DateTime<Utc>,
    pub flavor: String,
    pub account_id: String,
    pub source_manifest_hash: String,
    pub target_flavor_root: PathBuf,
    pub backup_dir: PathBuf,
    pub restored_files: Vec<String>,
    pub backed_up_files: Vec<String>,
    #[serde(default)]
    pub skipped_locked_files: Vec<String>,
}

fn rel_to_path(root: &Path, rel: &str) -> PathBuf {
    let mut p = root.to_path_buf();
    for part in rel.split('/') {
        if !part.is_empty() && part != "." && part != ".." {
            p.push(part);
        }
    }
    p
}

fn emit_restore_progress(cb: &Option<ProgressCallback>, progress: SyncProgress) {
    if let Some(f) = cb {
        f(progress);
    }
}

pub async fn restore_snapshot(
    provider: &dyn CloudProvider,
    manifest: &SnapshotManifest,
    wow_root: &Path,
    data_dir: &Path,
    crypto: &CryptoConfig,
    process_checker: &dyn ProcessChecker,
    options: &RestoreOptions,
) -> Result<RollbackReceipt> {
    restore_snapshot_with_progress(
        provider,
        manifest,
        wow_root,
        data_dir,
        crypto,
        process_checker,
        options,
        None,
    )
    .await
}

pub async fn restore_snapshot_with_progress(
    provider: &dyn CloudProvider,
    manifest: &SnapshotManifest,
    wow_root: &Path,
    data_dir: &Path,
    crypto: &CryptoConfig,
    process_checker: &dyn ProcessChecker,
    options: &RestoreOptions,
    progress: Option<ProgressCallback>,
) -> Result<RollbackReceipt> {
    if let Some(name) = process_checker.running_wow_process() {
        return Err(VaultError::WowRunning(name));
    }
    let valid = |s: &str| !s.is_empty() && s != "." && !s.ends_with(['.', ' ']) && !s.contains([':', '/', '\\', '\0']);
    if !valid(&manifest.flavor) || !valid(&manifest.account_id) {
        return Err(VaultError::Cloud("Invalid account path".into()));
    }
    let prefix = format!("WTF/Account/{}/", manifest.account_id);
    for rel in manifest.files.keys() {
        if !rel.split('/').all(valid) || !(rel.starts_with(&prefix) || rel == "WTF/Config.wtf" || rel.starts_with("Interface/")) {
            return Err(VaultError::Cloud(format!("Unexpected snapshot file: {rel}")));
        }
    }
    let flavor_root = wow_root.join(&manifest.flavor);
    let job_id = uuid::Uuid::new_v4().to_string();
    let staging_dir = data_dir.join("staging").join(&job_id);
    std::fs::create_dir_all(&staging_dir)?;

    let account_key = format!("{}::{}", manifest.flavor, manifest.account_id);
    let source_pc = if manifest.machine_name.trim().is_empty() {
        "Cloud".to_string()
    } else {
        manifest.machine_name.clone()
    };

    // Step 1 & 2: Download, decode, and verify exact SHA-256 of EVERY file into staging
    let mut verified_files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let dl_start = Instant::now();
    if !manifest.chunks.is_empty() {
        // v2 fast chunked tar.zst bundle
        let mut sorted_chunks = manifest.chunks.clone();
        sorted_chunks.sort_by_key(|c| c.index);
        let total_chunks = sorted_chunks.len();
        let total_dl_bytes: u64 = sorted_chunks.iter().map(|c| c.size_bytes).sum();
        let mut downloaded_bytes: u64 = 0;

        emit_restore_progress(
            &progress,
            SyncProgress {
                account_key: account_key.clone(),
                operation: "restore".into(),
                phase: "downloading".into(),
                percent: 5.0,
                completed_bytes: 0,
                total_bytes: total_dl_bytes,
                completed_items: 0,
                total_items: total_chunks,
                speed_bytes_per_sec: 0,
                eta_seconds: None,
                message: format!("Downloading chunk 1/{total_chunks} from cloud ({source_pc})..."),
            },
        );

        let mut chunks_data = Vec::with_capacity(total_chunks);
        for (idx, chunk) in sorted_chunks.iter().enumerate() {
            let data = provider.download_blob(&chunk.sha256).await?;
            let actual = sha256_hex(&data);
            if actual != chunk.sha256 {
                let _ = std::fs::remove_dir_all(&staging_dir);
                return Err(VaultError::IntegrityMismatch {
                    path: format!("bundle chunk {}", chunk.index),
                    expected: chunk.sha256.clone(),
                    actual,
                });
            }
            downloaded_bytes += data.len() as u64;
            let elapsed = dl_start.elapsed().as_secs_f64().max(0.05);
            let speed = (downloaded_bytes as f64 / elapsed) as u64;
            let remaining = total_dl_bytes.saturating_sub(downloaded_bytes);
            let eta = if speed > 0 { Some(remaining / speed) } else { None };
            let pct = 5.0 + (downloaded_bytes as f32 / total_dl_bytes.max(1) as f32) * 60.0;

            emit_restore_progress(
                &progress,
                SyncProgress {
                    account_key: account_key.clone(),
                    operation: "restore".into(),
                    phase: "downloading".into(),
                    percent: pct.min(65.0),
                    completed_bytes: downloaded_bytes,
                    total_bytes: total_dl_bytes,
                    completed_items: idx + 1,
                    total_items: total_chunks,
                    speed_bytes_per_sec: speed,
                    eta_seconds: eta,
                    message: format!("Downloading chunk {}/{total_chunks} from cloud...", idx + 1),
                },
            );
            chunks_data.push(data);
        }

        emit_restore_progress(
            &progress,
            SyncProgress {
                account_key: account_key.clone(),
                operation: "restore".into(),
                phase: "verifying".into(),
                percent: 68.0,
                completed_bytes: downloaded_bytes,
                total_bytes: total_dl_bytes,
                completed_items: total_chunks,
                total_items: total_chunks,
                speed_bytes_per_sec: 0,
                eta_seconds: None,
                message: "Verifying checksums & unpacking archive...".into(),
            },
        );
        let extracted = unpack_bundle_chunks(&chunks_data, manifest.encrypted, crypto)?;
        for (rel_path, entry) in &manifest.files {
            if !options.restore_addons
                && matches!(
                    entry.kind,
                    FileKind::CustomAddon | FileKind::MirrorAddon | FileKind::CustomMedia
                )
            {
                continue;
            }
            let raw = extracted.get(rel_path).ok_or_else(|| {
                VaultError::Cloud(format!("File missing from bundle archive: {rel_path}"))
            })?;
            let actual = sha256_hex(raw);
            if actual != entry.sha256 {
                let _ = std::fs::remove_dir_all(&staging_dir);
                return Err(VaultError::IntegrityMismatch {
                    path: rel_path.clone(),
                    expected: entry.sha256.clone(),
                    actual,
                });
            }
            let staged_path = rel_to_path(&staging_dir, rel_path);
            atomic_write_bytes(&staged_path, raw)?;
            verified_files.insert(rel_path.clone(), raw.clone());
        }
    } else {
        // v1 legacy per-file blobs fallback
        let total_files = manifest.files.len().max(1);
        let total_dl_bytes = manifest.total_uncompressed_bytes;
        let mut downloaded_bytes: u64 = 0;
        for (idx, (rel_path, entry)) in manifest.files.iter().enumerate() {
            if idx == 0 || (idx + 1) % 25 == 0 || idx + 1 == total_files {
                let elapsed = dl_start.elapsed().as_secs_f64().max(0.05);
                let speed = (downloaded_bytes as f64 / elapsed) as u64;
                let remaining = total_dl_bytes.saturating_sub(downloaded_bytes);
                let eta = if speed > 0 { Some(remaining / speed) } else { None };
                let pct = 5.0 + ((idx + 1) as f32 / total_files as f32) * 60.0;
                emit_restore_progress(
                    &progress,
                    SyncProgress {
                        account_key: account_key.clone(),
                        operation: "restore".into(),
                        phase: "downloading".into(),
                        percent: pct.min(65.0),
                        completed_bytes: downloaded_bytes,
                        total_bytes: total_dl_bytes,
                        completed_items: idx + 1,
                        total_items: total_files,
                        speed_bytes_per_sec: speed,
                        eta_seconds: eta,
                        message: format!("Downloading file {}/{total_files} from cloud...", idx + 1),
                    },
                );
            }
            downloaded_bytes += entry.uncompressed_bytes;
            if !options.restore_addons
                && matches!(
                    entry.kind,
                    FileKind::CustomAddon | FileKind::MirrorAddon | FileKind::CustomMedia
                )
            {
                continue;
            }
            let encoded = provider.download_blob(&entry.sha256).await?;
            let raw = decode_blob(&encoded, manifest.encrypted, crypto)?;
            let actual = sha256_hex(&raw);
            if actual != entry.sha256 {
                let _ = std::fs::remove_dir_all(&staging_dir);
                return Err(VaultError::IntegrityMismatch {
                    path: rel_path.clone(),
                    expected: entry.sha256.clone(),
                    actual,
                });
            }
            let staged_path = rel_to_path(&staging_dir, rel_path);
            atomic_write_bytes(&staged_path, &raw)?;
            verified_files.insert(rel_path.clone(), raw);
        }
    }

    emit_restore_progress(
        &progress,
        SyncProgress {
            account_key: account_key.clone(),
            operation: "restore".into(),
            phase: "rollback".into(),
            percent: 80.0,
            completed_bytes: manifest.total_uncompressed_bytes,
            total_bytes: manifest.total_uncompressed_bytes,
            completed_items: verified_files.len(),
            total_items: verified_files.len(),
            speed_bytes_per_sec: 0,
            eta_seconds: None,
            message: "Saving safety rollback of current PC...".into(),
        },
    );

    // Step 3: Snapshot current local files into rollbacks/<ts>_<account>
    let ts = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let safe_acc = manifest.account_id.replace(['#', '/', '\\', ':'], "_");
    let rollback_id = format!("{ts}_{safe_acc}_{job_id}");
    let rollbacks_root = data_dir.join("rollbacks");
    let backup_dir = rollbacks_root.join(&rollback_id);
    let backup_files_dir = backup_dir.join("files");
    std::fs::create_dir_all(&backup_files_dir)?;

    let mut backed_up_files = Vec::new();
    for rel_path in verified_files.keys() {
        let live_path = rel_to_path(&flavor_root, rel_path);
        if live_path.is_file() {
            let dst = rel_to_path(&backup_files_dir, rel_path);
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&live_path, &dst)?;
            backed_up_files.push(rel_path.clone());
        }
    }

    emit_restore_progress(
        &progress,
        SyncProgress {
            account_key: account_key.clone(),
            operation: "restore".into(),
            phase: "applying".into(),
            percent: 88.0,
            completed_bytes: 0,
            total_bytes: manifest.total_uncompressed_bytes,
            completed_items: 0,
            total_items: verified_files.len(),
            speed_bytes_per_sec: 0,
            eta_seconds: None,
            message: format!("Applying & overwriting {} WTF files on this PC...", verified_files.len()),
        },
    );

    if let Some(name) = process_checker.running_wow_process() {
        return Err(VaultError::WowRunning(name));
    }
    // Persist recovery information before the first live file changes.
    let pending = RollbackReceipt {
        rollback_id: rollback_id.clone(), created_utc: Utc::now(),
        flavor: manifest.flavor.clone(), account_id: manifest.account_id.clone(),
        source_manifest_hash: manifest.manifest_hash.clone(), target_flavor_root: flavor_root.clone(),
        backup_dir: backup_dir.clone(), restored_files: verified_files.keys().cloned().collect(),
        backed_up_files: backed_up_files.clone(), skipped_locked_files: vec![],
    };
    atomic_write_bytes(&backup_dir.join("receipt.json"), &serde_json::to_vec_pretty(&pending)?)?;

    // Step 4: Apply staged files atomically (with Config.wtf split & optional sync CVar handoff)
    let mut restored_files = Vec::new();
    let skipped_locked_files = Vec::new();
    let mut pending_sync_cvars: Option<BTreeMap<String, String>> = None;

    for (rel_path, raw) in &verified_files {
        let live_path = rel_to_path(&flavor_root, rel_path);
        let entry = &manifest.files[rel_path];

        let write_res = if entry.kind == FileKind::ConfigWtf {
            let backup_cfg = parse_config_wtf(&String::from_utf8_lossy(raw));
            let mut final_cfg = match options.config_wtf_mode {
                ConfigWtfRestoreMode::FullExact => backup_cfg,
                ConfigWtfRestoreMode::PortableOnly => {
                    let existing = std::fs::read_to_string(&live_path)
                        .ok()
                        .map(|s| parse_config_wtf(&s));
                    merge_portable_config_wtf(existing.as_ref(), &backup_cfg)
                }
            };
            if options.override_blizzard_server_sync {
                pending_sync_cvars = Some(set_sync_cvars_disabled(&mut final_cfg));
            }
            let out = serialize_config_wtf(&final_cfg);
            atomic_write_bytes(&live_path, out.as_bytes())
        } else {
            atomic_write_bytes(&live_path, raw)
        };

        match write_res {
            Ok(()) => restored_files.push(rel_path.clone()),

            Err(e) => return Err(e),
        }
    }

    if let Some(prev_cvars) = pending_sync_cvars {
        let wtfvault_db = flavor_root
            .join("WTF")
            .join("Account")
            .join(&manifest.account_id)
            .join("SavedVariables")
            .join("WTFVault.lua");
        let _ = set_restore_pending_sync_cvars(&wtfvault_db, &prev_cvars);
    }

    // Step 5: Remove stale *.lua.bak and cache.md5 inside restored account
    let account_dir = flavor_root
        .join("WTF")
        .join("Account")
        .join(&manifest.account_id);
    if account_dir.is_dir() {
        for entry in WalkDir::new(&account_dir).into_iter().filter_map(|e| e.ok()) {
            let p = entry.path();
            if p.is_file() {
                if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                    let lower = name.to_ascii_lowercase();
                    if lower.ends_with(".lua.bak") || lower == "cache.md5" {
                        let _ = std::fs::remove_file(p);
                    }
                }
            }
        }
    }

    // Step 6: Write receipt & clean staging
    let receipt = RollbackReceipt {
        rollback_id,
        created_utc: Utc::now(),
        flavor: manifest.flavor.clone(),
        account_id: manifest.account_id.clone(),
        source_manifest_hash: manifest.manifest_hash.clone(),
        target_flavor_root: flavor_root,
        backup_dir: backup_dir.clone(),
        restored_files,
        backed_up_files,
        skipped_locked_files,
    };
    let receipt_bytes = serde_json::to_vec_pretty(&receipt)?;
    atomic_write_bytes(&backup_dir.join("receipt.json"), &receipt_bytes)?;
    let _ = std::fs::remove_dir_all(&staging_dir);
    let _ = prune_rollbacks(&rollbacks_root, options.rollback_retention.max(1));

    emit_restore_progress(
        &progress,
        SyncProgress {
            account_key,
            operation: "restore".into(),
            phase: "done".into(),
            percent: 100.0,
            completed_bytes: manifest.total_uncompressed_bytes,
            total_bytes: manifest.total_uncompressed_bytes,
            completed_items: receipt.restored_files.len(),
            total_items: receipt.restored_files.len(),
            speed_bytes_per_sec: 0,
            eta_seconds: Some(0),
            message: format!("Restored {} files from {}.", receipt.restored_files.len(), source_pc),
        },
    );

    Ok(receipt)
}

pub fn list_rollbacks(data_dir: &Path) -> Result<Vec<RollbackReceipt>> {
    let root = data_dir.join("rollbacks");
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut receipts = Vec::new();
    for entry in std::fs::read_dir(&root)?.flatten() {
        let receipt_path = entry.path().join("receipt.json");
        if receipt_path.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&receipt_path) {
                if let Ok(r) = serde_json::from_str::<RollbackReceipt>(&raw) {
                    receipts.push(r);
                }
            }
        }
    }
    receipts.sort_by(|a, b| b.created_utc.cmp(&a.created_utc));
    Ok(receipts)
}

pub fn undo_rollback(
    data_dir: &Path,
    rollback_id: &str,
    process_checker: &dyn ProcessChecker,
) -> Result<RollbackReceipt> {
    if let Some(proc_name) = process_checker.running_wow_process() {
        return Err(VaultError::WowRunning(proc_name));
    }

    let backup_dir = data_dir.join("rollbacks").join(rollback_id);
    let receipt_path = backup_dir.join("receipt.json");
    if !receipt_path.is_file() {
        return Err(VaultError::Rollback(format!(
            "Rollback '{rollback_id}' not found"
        )));
    }
    let receipt: RollbackReceipt =
        serde_json::from_str(&std::fs::read_to_string(&receipt_path)?)?;
    let files_dir = backup_dir.join("files");

    if receipt.backed_up_files.iter().any(|rel| !rel_to_path(&files_dir, rel).is_file()) {
        return Err(VaultError::Rollback("Incomplete rollback. No files changed.".into()));
    }
    // Restore files that existed before the restore
    for rel in &receipt.backed_up_files {
        let src = rel_to_path(&files_dir, rel);
        let dst = rel_to_path(&receipt.target_flavor_root, rel);
        if src.is_file() {
            let bytes = std::fs::read(&src)?;
            atomic_write_bytes(&dst, &bytes)?;
        }
    }

    // Remove newly added files that didn't exist before the restore
    for rel in &receipt.restored_files {
        if !receipt.backed_up_files.contains(rel) {
            let dst = rel_to_path(&receipt.target_flavor_root, rel);
            if dst.is_file() {
                std::fs::remove_file(&dst)?;
            }
        }
    }

    Ok(receipt)
}

pub fn prune_rollbacks(rollbacks_root: &Path, keep: usize) -> Result<()> {
    if !rollbacks_root.is_dir() {
        return Ok(());
    }
    let mut dirs: Vec<(DateTime<Utc>, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(rollbacks_root)?.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let receipt_path = p.join("receipt.json");
        if receipt_path.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&receipt_path) {
                if let Ok(r) = serde_json::from_str::<RollbackReceipt>(&raw) {
                    dirs.push((r.created_utc, p));
                }
            }
        }
    }
    dirs.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old_dir) in dirs.into_iter().skip(keep) {
        let _ = std::fs::remove_dir_all(old_dir);
    }
    Ok(())
}
