use crate::cloud::{AuthStatus, CloudProvider, StorageQuota};
use crate::error::{Result, VaultError};
use crate::storage::atomic::atomic_write_bytes;
use crate::storage::snapshot::{CloudIndex, SnapshotManifest};
use async_trait::async_trait;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct LocalDirProvider {
    root: PathBuf,
}

impl LocalDirProvider {
    pub fn new(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        std::fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn resolve(&self, rel: &str) -> PathBuf {
        let mut out = self.root.clone();
        for part in rel.split('/') {
            if !part.is_empty() && part != "." && part != ".." {
                out.push(part);
            }
        }
        out
    }
}

#[async_trait]
impl CloudProvider for LocalDirProvider {
    fn provider_id(&self) -> &'static str {
        "local_dir"
    }

    fn display_name(&self) -> &'static str {
        "Local Vault Folder"
    }

    async fn auth_status(&self) -> Result<AuthStatus> {
        Ok(AuthStatus {
            connected: self.root.is_dir(),
            account_email: Some(self.root.display().to_string()),
            account_name: Some("Local Directory".to_string()),
        })
    }

    async fn quota(&self) -> Result<StorageQuota> {
        let used: u64 = WalkDir::new(&self.root)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter_map(|e| e.metadata().ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum();
        Ok(StorageQuota {
            used_bytes: used,
            total_bytes: None,
        })
    }

    async fn get_index(&self) -> Result<Option<CloudIndex>> {
        let p = self.resolve("index.json");
        if !p.exists() {
            return Ok(None);
        }
        let raw = std::fs::read_to_string(&p)?;
        let idx: CloudIndex = serde_json::from_str(&raw)?;
        Ok(Some(idx))
    }

    async fn put_index(&self, index: &CloudIndex) -> Result<()> {
        let p = self.resolve("index.json");
        let data = serde_json::to_vec_pretty(index)?;
        atomic_write_bytes(&p, &data)
    }

    async fn has_blob(&self, sha256: &str) -> Result<bool> {
        let p = self.resolve(&SnapshotManifest::blob_remote_path(sha256));
        Ok(p.is_file())
    }

    async fn upload_blob(&self, sha256: &str, data: &[u8]) -> Result<()> {
        let p = self.resolve(&SnapshotManifest::blob_remote_path(sha256));
        atomic_write_bytes(&p, data)
    }

    async fn download_blob(&self, sha256: &str) -> Result<Vec<u8>> {
        let p = self.resolve(&SnapshotManifest::blob_remote_path(sha256));
        if !p.is_file() {
            return Err(VaultError::Cloud(format!("Blob not found: {sha256}")));
        }
        Ok(std::fs::read(&p)?)
    }

    async fn put_manifest(&self, path: &str, data: &[u8]) -> Result<()> {
        let p = self.resolve(path);
        atomic_write_bytes(&p, data)
    }

    async fn get_manifest(&self, path: &str) -> Result<Vec<u8>> {
        let p = self.resolve(path);
        if !p.is_file() {
            return Err(VaultError::Cloud(format!("Manifest not found: {path}")));
        }
        Ok(std::fs::read(&p)?)
    }

    async fn list_snapshots(&self, flavor: &str, account_id: &str) -> Result<Vec<String>> {
        let dir = self.resolve(&format!("snapshots/{flavor}/{account_id}"));
        if !dir.is_dir() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for entry in std::fs::read_dir(&dir)?.flatten() {
            if entry.path().is_file() {
                if let Some(name) = entry.file_name().to_str() {
                    out.push(format!("snapshots/{flavor}/{account_id}/{name}"));
                }
            }
        }
        out.sort();
        Ok(out)
    }

    async fn list_blobs(&self) -> Result<Vec<String>> {
        let mut seen = std::collections::BTreeSet::new();
        for sub in ["bundles", "blobs"] {
            let dir = self.resolve(sub);
            if !dir.is_dir() {
                continue;
            }
            for entry in WalkDir::new(&dir).into_iter().filter_map(|e| e.ok()) {
                if !entry.path().is_file() {
                    continue;
                }
                if let Some(name) = entry.file_name().to_str() {
                    if let Some(sha) = name.strip_suffix(".zst") {
                        seen.insert(sha.to_string());
                    }
                }
            }
        }
        Ok(seen.into_iter().collect())
    }

    async fn delete_blob(&self, sha256: &str) -> Result<()> {
        let legacy = self.resolve(&SnapshotManifest::blob_remote_path(sha256));
        if legacy.is_file() {
            let _ = std::fs::remove_file(&legacy);
        }
        let bundle = self.resolve(&format!("bundles/{sha256}.zst"));
        if bundle.is_file() {
            let _ = std::fs::remove_file(&bundle);
        }
        Ok(())
    }

    async fn delete_manifest(&self, path: &str) -> Result<()> {
        let p = self.resolve(path);
        if p.is_file() {
            let _ = std::fs::remove_file(&p);
        }
        Ok(())
    }

    async fn delete_account_snapshots_dir(&self, flavor: &str, account_id: &str) -> Result<()> {
        let dir = self.resolve(&format!("snapshots/{flavor}/{account_id}"));
        if dir.is_dir() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        Ok(())
    }
}
