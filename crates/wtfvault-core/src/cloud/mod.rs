pub mod google_drive;
pub mod local;
pub mod mega;

use crate::error::Result;
use crate::storage::snapshot::CloudIndex;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthStatus {
    pub connected: bool,
    pub account_email: Option<String>,
    pub account_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageQuota {
    pub used_bytes: u64,
    pub total_bytes: Option<u64>,
}

#[async_trait]
pub trait CloudProvider: Send + Sync {
    fn provider_id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    async fn auth_status(&self) -> Result<AuthStatus>;
    async fn quota(&self) -> Result<StorageQuota>;
    async fn get_index(&self) -> Result<Option<CloudIndex>>;
    async fn put_index(&self, index: &CloudIndex) -> Result<()>;
    async fn has_blob(&self, sha256: &str) -> Result<bool>;
    async fn upload_blob(&self, sha256: &str, data: &[u8]) -> Result<()>;
    async fn download_blob(&self, sha256: &str) -> Result<Vec<u8>>;
    async fn put_manifest(&self, path: &str, data: &[u8]) -> Result<()>;
    async fn get_manifest(&self, path: &str) -> Result<Vec<u8>>;
    async fn list_snapshots(&self, flavor: &str, account_id: &str) -> Result<Vec<String>>;
    async fn list_blobs(&self) -> Result<Vec<String>>;
    async fn delete_blob(&self, sha256: &str) -> Result<()>;
    async fn delete_blobs(&self, sha256s: &[String]) -> Result<usize> {
        let mut deleted = 0usize;
        for sha in sha256s {
            if self.delete_blob(sha).await.is_ok() {
                deleted += 1;
            }
        }
        Ok(deleted)
    }
    async fn delete_manifest(&self, path: &str) -> Result<()>;
    async fn delete_account_snapshots_dir(&self, flavor: &str, account_id: &str) -> Result<()>;
}

pub use google_drive::{GoogleDriveProvider, GoogleOAuthPending, StoredOAuthTokens};
pub use local::LocalDirProvider;
pub use mega::MegaProvider;
