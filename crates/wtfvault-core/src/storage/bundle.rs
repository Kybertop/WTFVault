use crate::error::{Result, VaultError};
use crate::storage::atomic::atomic_write_bytes;
use crate::storage::crypto::{compress_zstd, decompress_zstd, decrypt_bytes, encrypt_bytes, sha256_hex, CryptoConfig};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const CHUNK_SIZE: usize = 8 * 1024 * 1024; // 8 MiB chunks

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleChunk {
    pub index: usize,
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncProgress {
    pub account_key: String,
    pub operation: String,
    pub phase: String,
    pub percent: f32,
    pub completed_bytes: u64,
    pub total_bytes: u64,
    pub completed_items: usize,
    pub total_items: usize,
    pub speed_bytes_per_sec: u64,
    pub eta_seconds: Option<u64>,
    pub message: String,
}

pub type ProgressCallback = Arc<dyn Fn(SyncProgress) + Send + Sync>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingSyncCheckpoint {
    pub snapshot_hash: String,
    pub chunk_hashes: Vec<String>,
    pub uploaded_indices: Vec<usize>,
}

pub fn checkpoint_path(data_dir: &Path, flavor: &str, account_id: &str) -> PathBuf {
    let safe_f: String = flavor
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    let safe_a: String = account_id
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    data_dir.join(format!("pending_sync_{safe_f}_{safe_a}.json"))
}

pub fn load_checkpoint(path: &Path) -> Option<PendingSyncCheckpoint> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_checkpoint(path: &Path, cp: &PendingSyncCheckpoint) -> Result<()> {
    let data = serde_json::to_vec_pretty(cp)?;
    atomic_write_bytes(path, &data)
}

pub fn remove_checkpoint(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// Packs sorted files into a deterministic .tar stream, compresses with Zstd (and optional E2EE),
/// and splits into chunk_size slices for fast, resumable cloud upload.
pub fn pack_bundle_chunks(
    raw_files: &BTreeMap<String, Vec<u8>>,
    crypto: &CryptoConfig,
    chunk_size: usize,
) -> Result<(Vec<BundleChunk>, Vec<Vec<u8>>)> {
    let mut tar_buf = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_buf);
        for (rel_path, data) in raw_files {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_uid(0);
            header.set_gid(0);
            header.set_mtime(0);
            header.set_cksum();
            builder.append_data(&mut header, rel_path, Cursor::new(data))?;
        }
        builder.finish()?;
    }

    let compressed = compress_zstd(&tar_buf, 3)?;
    let payload = if let Some(pass) = crypto.passphrase.as_deref().filter(|p| !p.is_empty()) {
        encrypt_bytes(&compressed, pass)?
    } else {
        compressed
    };

    let step = chunk_size.max(1024);
    let mut chunks_meta = Vec::new();
    let mut chunks_data = Vec::new();
    if payload.is_empty() {
        let hash = sha256_hex(&[]);
        chunks_meta.push(BundleChunk {
            index: 0,
            sha256: hash,
            size_bytes: 0,
        });
        chunks_data.push(Vec::new());
    } else {
        for (idx, slice) in payload.chunks(step).enumerate() {
            let hash = sha256_hex(slice);
            chunks_meta.push(BundleChunk {
                index: idx,
                sha256: hash,
                size_bytes: slice.len() as u64,
            });
            chunks_data.push(slice.to_vec());
        }
    }

    Ok((chunks_meta, chunks_data))
}

/// Reassembles chunks, decrypts/decompresses, and extracts every file from the .tar archive.
pub fn unpack_bundle_chunks(
    chunks_data: &[Vec<u8>],
    encrypted: bool,
    crypto: &CryptoConfig,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let total_len: usize = chunks_data.iter().map(|c| c.len()).sum();
    let mut combined = Vec::with_capacity(total_len);
    for c in chunks_data {
        combined.extend_from_slice(c);
    }

    let compressed = if encrypted {
        let pass = crypto
            .passphrase
            .as_deref()
            .filter(|p| !p.is_empty())
            .ok_or_else(|| VaultError::Crypto("E2EE passphrase required to decrypt bundle".into()))?;
        decrypt_bytes(&combined, pass)?
    } else {
        combined
    };

    let tar_bytes = decompress_zstd(&compressed)?;
    let mut archive = tar::Archive::new(Cursor::new(tar_bytes));
    let mut files = BTreeMap::new();
    for entry_res in archive.entries()? {
        let mut entry = entry_res?;
        let path_str = entry
            .path()?
            .to_string_lossy()
            .replace('\\', "/");
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf)?;
        files.insert(path_str, buf);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_and_unpacks_chunked_tar_zst_with_e2ee() {
        let mut files = BTreeMap::new();
        files.insert("WTF/Config.wtf".to_string(), b"SET portal \"EU\"\n".to_vec());
        files.insert(
            "WTF/Account/123#1/SavedVariables/ElvUI.lua".to_string(),
            vec![b'A'; 40_000],
        );
        let crypto = CryptoConfig::with_passphrase("test-secret-key".to_string());
        let (meta, data) = pack_bundle_chunks(&files, &crypto, 2048).unwrap();
        assert!(!meta.is_empty());
        assert_eq!(meta.len(), data.len());

        let unpacked = unpack_bundle_chunks(&data, true, &crypto).unwrap();
        assert_eq!(unpacked, files);
    }
}
