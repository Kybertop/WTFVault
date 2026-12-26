use crate::cloud::{AuthStatus, CloudProvider, StorageQuota};
use crate::error::{Result, VaultError};
use crate::storage::snapshot::CloudIndex;
use async_trait::async_trait;
use futures::io::Cursor;
use mega::{Client, LastModified, Node, NodeKind, Nodes};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;

const KEYRING_SERVICE: &str = "com.kybertop.wtfvault";
const KEYRING_ACCOUNT: &str = "mega_credentials";
const ROOT_FOLDER_NAME: &str = "WTFVault";
const FALLBACK_MEGA_TOTAL_BYTES: u64 = 20 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredMegaCredentials {
    email: String,
    password: String,
    session: Option<String>,
    display_name: Option<String>,
}

struct MegaSession {
    client: Client,
    nodes: Nodes,
    email: String,
    display_name: Option<String>,
}

#[derive(Clone, Default)]
pub struct MegaProvider {
    session: Arc<Mutex<Option<MegaSession>>>,
}

pub fn mega_blob_segments(sha256: &str) -> (Vec<String>, String) {
    (
        vec![ROOT_FOLDER_NAME.to_string(), "bundles".to_string()],
        format!("{sha256}.zst"),
    )
}

fn mega_legacy_blob_segments(sha256: &str) -> (Vec<String>, String) {
    let prefix = sha256.get(..2).unwrap_or("00").to_string();
    (
        vec![ROOT_FOLDER_NAME.to_string(), "blobs".to_string(), prefix],
        format!("{sha256}.zst"),
    )
}

pub fn mega_manifest_segments(rel_path: &str) -> (Vec<String>, String) {
    let parts: Vec<String> = rel_path
        .trim_start_matches('/')
        .split('/')
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .map(String::from)
        .collect();
    if parts.is_empty() {
        return (vec![ROOT_FOLDER_NAME.to_string()], "manifest.json.zst".to_string());
    }
    let file_name = parts.last().cloned().unwrap();
    let mut dirs = vec![ROOT_FOLDER_NAME.to_string()];
    dirs.extend_from_slice(&parts[..parts.len() - 1]);
    (dirs, file_name)
}

pub fn mega_cloud_path(dirs: &[String], file_name: &str) -> String {
    if dirs.is_empty() {
        format!("/Root/{file_name}")
    } else {
        format!("/Root/{}/{file_name}", dirs.join("/"))
    }
}

impl MegaProvider {
    pub fn new() -> Self {
        Self::default()
    }

    fn build_client() -> Result<Client> {
        let http = reqwest::Client::builder()
            .build()
            .map_err(|e| VaultError::Cloud(format!("HTTP client error: {e}")))?;
        Client::builder()
            .build(http)
            .map_err(|e| VaultError::Cloud(format!("MEGA client init failed: {e}")))
    }

    fn load_credentials() -> Option<StoredMegaCredentials> {
        let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT).ok()?;
        let raw = entry.get_password().ok()?;
        serde_json::from_str(&raw).ok()
    }

    fn save_credentials(creds: &StoredMegaCredentials) -> Result<()> {
        let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
            .map_err(|e| VaultError::Auth(format!("Keyring init failed: {e}")))?;
        let raw = serde_json::to_string(creds)?;
        entry
            .set_password(&raw)
            .map_err(|e| VaultError::Auth(format!("Keyring store failed: {e}")))
    }

    fn clear_credentials() -> Result<()> {
        if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT) {
            let _ = entry.delete_credential();
        }
        Ok(())
    }

    pub async fn login(
        &self,
        email: &str,
        password: &str,
        mfa_code: Option<&str>,
    ) -> Result<AuthStatus> {
        let email_trimmed = email.trim();
        if email_trimmed.is_empty() || password.is_empty() {
            return Err(VaultError::Auth(
                "Please enter both your MEGA email and password.".into(),
            ));
        }
        let mfa = mfa_code.map(str::trim).filter(|s| !s.is_empty());

        let mut client = Self::build_client()?;
        client
            .login(email_trimmed, password, mfa)
            .await
            .map_err(|e| VaultError::Auth(format!("MEGA login failed: {e}")))?;

        let user_info = client.get_current_user_info().await.ok();
        let display_name = user_info.as_ref().and_then(|u| {
            let full = format!("{} {}", u.first_name.trim(), u.last_name.trim())
                .trim()
                .to_string();
            if full.is_empty() { None } else { Some(full) }
        });
        let resolved_email = user_info
            .as_ref()
            .map(|u| u.email.clone())
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| email_trimmed.to_string());

        let nodes = client
            .fetch_own_nodes()
            .await
            .map_err(|e| VaultError::Cloud(format!("Failed to load MEGA drive nodes: {e}")))?;
        let serialized = client.serialize_session().await.ok();

        Self::save_credentials(&StoredMegaCredentials {
            email: resolved_email.clone(),
            password: password.to_string(),
            session: serialized,
            display_name: display_name.clone(),
        })?;

        let mut guard = self.session.lock().await;
        *guard = Some(MegaSession {
            client,
            nodes,
            email: resolved_email.clone(),
            display_name: display_name.clone(),
        });

        Ok(AuthStatus {
            connected: true,
            account_email: Some(resolved_email),
            account_name: display_name,
        })
    }

    pub async fn logout(&self) -> Result<()> {
        let mut guard = self.session.lock().await;
        if let Some(mut sess) = guard.take() {
            let _ = sess.client.logout().await;
        }
        Self::clear_credentials()
    }

    async fn ensure_session_locked(guard: &mut Option<MegaSession>) -> Result<&mut MegaSession> {
        if guard.is_none() {
            let creds = Self::load_credentials().ok_or_else(|| {
                VaultError::Auth("Not signed in to MEGA. Connect MEGA in Setup or Settings.".into())
            })?;
            let mut client = Self::build_client()?;

            let mut resumed = false;
            if let Some(saved_session) = creds.session.as_deref() {
                if client.resume_session(saved_session).await.is_ok() {
                    resumed = true;
                }
            }
            if !resumed {
                client
                    .login(&creds.email, &creds.password, None)
                    .await
                    .map_err(|e| VaultError::Auth(format!("MEGA session reconnect failed: {e}")))?;
            }
            let nodes = client
                .fetch_own_nodes()
                .await
                .map_err(|e| VaultError::Cloud(format!("Failed to fetch MEGA nodes: {e}")))?;

            if let Ok(new_session) = client.serialize_session().await {
                let _ = Self::save_credentials(&StoredMegaCredentials {
                    session: Some(new_session),
                    ..creds.clone()
                });
            }

            *guard = Some(MegaSession {
                client,
                nodes,
                email: creds.email,
                display_name: creds.display_name,
            });
        }
        Ok(guard.as_mut().unwrap())
    }

    fn find_child_by_name<'a>(nodes: &'a Nodes, parent: &Node, name: &str) -> Option<&'a Node> {
        parent
            .children()
            .iter()
            .filter_map(|h| nodes.get_node_by_handle(h))
            .find(|n| n.name() == name)
    }

    fn find_node_by_segments<'a>(
        nodes: &'a Nodes,
        dirs: &[String],
        file_name: Option<&str>,
    ) -> Option<&'a Node> {
        let mut current = nodes.cloud_drive()?;
        for seg in dirs {
            current = Self::find_child_by_name(nodes, current, seg)?;
        }
        if let Some(fname) = file_name {
            Self::find_child_by_name(nodes, current, fname)
        } else {
            Some(current)
        }
    }

    async fn ensure_folder_segments(sess: &mut MegaSession, dirs: &[String]) -> Result<String> {
        let mut cur_handle = sess
            .nodes
            .cloud_drive()
            .ok_or_else(|| VaultError::Cloud("MEGA Cloud Drive root not found".into()))?
            .handle()
            .to_string();

        for seg in dirs {
            let existing = {
                let parent = sess
                    .nodes
                    .get_node_by_handle(&cur_handle)
                    .ok_or_else(|| VaultError::Cloud("MEGA parent folder handle missing".into()))?;
                Self::find_child_by_name(&sess.nodes, parent, seg)
                    .filter(|n| n.kind() == NodeKind::Folder)
                    .map(|n| n.handle().to_string())
            };

            if let Some(h) = existing {
                cur_handle = h;
            } else {
                {
                    let parent_ref = sess
                        .nodes
                        .get_node_by_handle(&cur_handle)
                        .ok_or_else(|| VaultError::Cloud("MEGA parent folder handle missing".into()))?;
                    sess.client
                        .create_folder(parent_ref, seg)
                        .await
                        .map_err(|e| VaultError::Cloud(format!("MEGA create_folder({seg}) failed: {e}")))?;
                }
                sess.nodes = sess
                    .client
                    .fetch_own_nodes()
                    .await
                    .map_err(|e| VaultError::Cloud(format!("MEGA refresh nodes failed: {e}")))?;
                let parent_after = sess
                    .nodes
                    .get_node_by_handle(&cur_handle)
                    .ok_or_else(|| VaultError::Cloud("MEGA parent missing after create".into()))?;
                cur_handle = Self::find_child_by_name(&sess.nodes, parent_after, seg)
                    .ok_or_else(|| VaultError::Cloud(format!("Created MEGA folder {seg} not found")))?
                    .handle()
                    .to_string();
            }
        }

        Ok(cur_handle)
    }

    async fn upload_bytes_overwrite(
        sess: &mut MegaSession,
        dirs: &[String],
        file_name: &str,
        data: &[u8],
        overwrite: bool,
    ) -> Result<()> {
        let parent_handle = Self::ensure_folder_segments(sess, dirs).await?;

        let old_handles: Vec<String> = if overwrite {
            sess
                .nodes
                .get_node_by_handle(&parent_handle)
                .map(|p| {
                    p.children()
                        .iter()
                        .filter_map(|h| sess.nodes.get_node_by_handle(h))
                        .filter(|n| n.name() == file_name)
                        .map(|n| n.handle().to_string())
                        .collect()
                })
                .unwrap_or_default()
        } else { Vec::new() };

        let cursor = Cursor::new(data.to_vec());
        {
            let parent_ref = sess
                .nodes
                .get_node_by_handle(&parent_handle)
                .ok_or_else(|| VaultError::Cloud("Resolved MEGA folder missing".into()))?;
            sess.client
                .upload_node(parent_ref, file_name, data.len() as u64, cursor, LastModified::Now)
                .await
                .map_err(|e| VaultError::Cloud(format!("MEGA upload({file_name}) failed: {e}")))?;
        }

        sess.nodes = sess
            .client
            .fetch_own_nodes()
            .await
            .map_err(|e| VaultError::Cloud(format!("MEGA refresh nodes failed: {e}")))?;
        // Keep the previous index until the replacement is visible and verified.
        if overwrite {
            let parent = sess.nodes.get_node_by_handle(&parent_handle)
                .ok_or_else(|| VaultError::Cloud("MEGA parent missing".into()))?;
            let candidates: Vec<_> = parent.children().iter()
                .filter_map(|h| sess.nodes.get_node_by_handle(h))
                .filter(|n| n.name() == file_name && !old_handles.iter().any(|h| h == n.handle()))
                .collect();
            if candidates.len() != 1 {
                return Err(VaultError::Conflict("Concurrent MEGA uploads. Check cloud versions.".into()));
            }
            let mut out = Cursor::new(Vec::new());
            sess.client.download_node(candidates[0], &mut out).await
                .map_err(|e| VaultError::Cloud(format!("MEGA verification failed: {e}")))?;
            if out.into_inner() != data {
                return Err(VaultError::Cloud("MEGA verification mismatch".into()));
            }
            for h in old_handles {
                if let Some(old) = sess.nodes.get_node_by_handle(&h) {
                    sess.client.delete_node(old).await.map_err(|e| VaultError::Cloud(e.to_string()))?;
                }
            }
            Self::refresh(sess).await?;
        }
        Ok(())
    }

    async fn refresh(sess: &mut MegaSession) -> Result<()> {
        sess.nodes = sess.client.fetch_own_nodes().await.map_err(|e| VaultError::Cloud(e.to_string()))?;
        Ok(())
    }

    async fn download_bytes(
        sess: &MegaSession,
        dirs: &[String],
        file_name: &str,
    ) -> Result<Option<Vec<u8>>> {
        let Some(node) = Self::find_node_by_segments(&sess.nodes, dirs, Some(file_name)) else {
            return Ok(None);
        };
        let mut cursor = Cursor::new(Vec::with_capacity(node.size() as usize));
        sess.client
            .download_node(node, &mut cursor)
            .await
            .map_err(|e| VaultError::Cloud(format!("MEGA download({file_name}) failed: {e}")))?;
        Ok(Some(cursor.into_inner()))
    }
}

#[async_trait]
impl CloudProvider for MegaProvider {
    fn provider_id(&self) -> &'static str {
        "mega"
    }

    fn display_name(&self) -> &'static str {
        "MEGA"
    }

    async fn auth_status(&self) -> Result<AuthStatus> {
        let guard = self.session.lock().await;
        if let Some(sess) = guard.as_ref() {
            return Ok(AuthStatus {
                connected: true,
                account_email: Some(sess.email.clone()),
                account_name: sess.display_name.clone(),
            });
        }
        drop(guard);
        if let Some(creds) = Self::load_credentials() {
            Ok(AuthStatus {
                connected: true,
                account_email: Some(creds.email),
                account_name: creds.display_name,
            })
        } else {
            Ok(AuthStatus {
                connected: false,
                account_email: None,
                account_name: None,
            })
        }
    }

    async fn quota(&self) -> Result<StorageQuota> {
        let mut guard = self.session.lock().await;
        let sess = Self::ensure_session_locked(&mut guard).await?;
        match sess.client.get_storage_quotas().await {
            Ok(q) => Ok(StorageQuota {
                used_bytes: q.memory_used,
                total_bytes: Some(q.memory_total),
            }),
            Err(_) => Ok(StorageQuota {
                used_bytes: 0,
                total_bytes: Some(FALLBACK_MEGA_TOTAL_BYTES),
            }),
        }
    }

    async fn get_index(&self) -> Result<Option<CloudIndex>> {
        let mut guard = self.session.lock().await;
        let sess = Self::ensure_session_locked(&mut guard).await?;
        let dirs = vec![ROOT_FOLDER_NAME.to_string()];
        Self::refresh(sess).await?;
        let mut parent = sess.nodes.cloud_drive().ok_or_else(|| VaultError::Cloud("Missing MEGA root".into()))?;
        for name in [ROOT_FOLDER_NAME, "index.json"] {
            let mut nodes = parent.children().iter().filter_map(|h| sess.nodes.get_node_by_handle(h)).filter(|n| n.name() == name);
            let Some(found) = nodes.next() else { return Ok(None) };
            if nodes.next().is_some() {
                return Err(VaultError::Conflict(format!("Multiple MEGA copies of {name}. Sync paused.")));
            }
            parent = found;
        }
        let Some(bytes) = Self::download_bytes(sess, &dirs, "index.json").await? else {
            return Ok(None);
        };
        let index: CloudIndex = serde_json::from_slice(&bytes)?;
        Ok(Some(index))
    }

    async fn put_index(&self, index: &CloudIndex) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(index)?;
        let mut guard = self.session.lock().await;
        let sess = Self::ensure_session_locked(&mut guard).await?;
        let dirs = vec![ROOT_FOLDER_NAME.to_string()];
        Self::upload_bytes_overwrite(sess, &dirs, "index.json", &bytes, true).await
    }

    async fn has_blob(&self, sha256: &str) -> Result<bool> {
        let (dirs, file_name) = mega_blob_segments(sha256);
        let mut guard = self.session.lock().await;
        let sess = Self::ensure_session_locked(&mut guard).await?;
        if Self::find_node_by_segments(&sess.nodes, &dirs, Some(&file_name)).is_some() {
            return Ok(true);
        }
        let (ldirs, lname) = mega_legacy_blob_segments(sha256);
        Ok(Self::find_node_by_segments(&sess.nodes, &ldirs, Some(&lname)).is_some())
    }

    async fn upload_blob(&self, sha256: &str, data: &[u8]) -> Result<()> {
        let (dirs, file_name) = mega_blob_segments(sha256);
        let mut guard = self.session.lock().await;
        let sess = Self::ensure_session_locked(&mut guard).await?;
        if Self::find_node_by_segments(&sess.nodes, &dirs, Some(&file_name)).is_some() {
            return Ok(());
        }
        Self::upload_bytes_overwrite(sess, &dirs, &file_name, data, false).await
    }

    async fn download_blob(&self, sha256: &str) -> Result<Vec<u8>> {
        let (dirs, file_name) = mega_blob_segments(sha256);
        let mut guard = self.session.lock().await;
        let sess = Self::ensure_session_locked(&mut guard).await?;
        if let Some(bytes) = Self::download_bytes(sess, &dirs, &file_name).await? {
            return Ok(bytes);
        }
        let (ldirs, lname) = mega_legacy_blob_segments(sha256);
        Self::download_bytes(sess, &ldirs, &lname)
            .await?
            .ok_or_else(|| VaultError::Cloud(format!("MEGA blob missing: {sha256}")))
    }

    async fn put_manifest(&self, path: &str, data: &[u8]) -> Result<()> {
        let (dirs, file_name) = mega_manifest_segments(path);
        let mut guard = self.session.lock().await;
        let sess = Self::ensure_session_locked(&mut guard).await?;
        Self::upload_bytes_overwrite(sess, &dirs, &file_name, data, true).await
    }

    async fn get_manifest(&self, path: &str) -> Result<Vec<u8>> {
        let (dirs, file_name) = mega_manifest_segments(path);
        let mut guard = self.session.lock().await;
        let sess = Self::ensure_session_locked(&mut guard).await?;
        if path == crate::PORTABLE_SETTINGS_PATH { Self::refresh(sess).await?; }
        Self::download_bytes(sess, &dirs, &file_name)
            .await?
            .ok_or_else(|| VaultError::Cloud(format!("MEGA manifest missing: {path}")))
    }

    async fn list_snapshots(&self, flavor: &str, account_id: &str) -> Result<Vec<String>> {
        let dirs = vec![
            ROOT_FOLDER_NAME.to_string(),
            "snapshots".to_string(),
            flavor.to_string(),
            account_id.to_string(),
        ];
        let mut guard = self.session.lock().await;
        let sess = Self::ensure_session_locked(&mut guard).await?;
        let Some(folder) = Self::find_node_by_segments(&sess.nodes, &dirs, None) else {
            return Ok(Vec::new());
        };
        let mut paths: Vec<String> = folder
            .children()
            .iter()
            .filter_map(|h| sess.nodes.get_node_by_handle(h))
            .filter(|n| n.kind() == NodeKind::File && n.name().ends_with(".manifest.json.zst"))
            .map(|n| format!("snapshots/{flavor}/{account_id}/{}", n.name()))
            .collect();
        paths.sort();
        Ok(paths)
    }

    async fn list_blobs(&self) -> Result<Vec<String>> {
        let mut guard = self.session.lock().await;
        let sess = Self::ensure_session_locked(&mut guard).await?;
        let mut seen = std::collections::BTreeSet::new();

        let bundle_dirs = vec![ROOT_FOLDER_NAME.to_string(), "bundles".to_string()];
        if let Some(folder) = Self::find_node_by_segments(&sess.nodes, &bundle_dirs, None) {
            for h in folder.children() {
                if let Some(n) = sess.nodes.get_node_by_handle(h) {
                    if n.kind() == NodeKind::File {
                        if let Some(sha) = n.name().strip_suffix(".zst") {
                            seen.insert(sha.to_string());
                        }
                    }
                }
            }
        }

        let legacy_dirs = vec![ROOT_FOLDER_NAME.to_string(), "blobs".to_string()];
        if let Some(blobs_folder) = Self::find_node_by_segments(&sess.nodes, &legacy_dirs, None) {
            for sub_h in blobs_folder.children() {
                if let Some(sub) = sess.nodes.get_node_by_handle(sub_h) {
                    if sub.kind() == NodeKind::Folder {
                        for h in sub.children() {
                            if let Some(n) = sess.nodes.get_node_by_handle(h) {
                                if n.kind() == NodeKind::File {
                                    if let Some(sha) = n.name().strip_suffix(".zst") {
                                        seen.insert(sha.to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(seen.into_iter().collect())
    }

    async fn delete_blob(&self, sha256: &str) -> Result<()> {
        let _ = self.delete_blobs(&[sha256.to_string()]).await?;
        Ok(())
    }

    async fn delete_blobs(&self, sha256s: &[String]) -> Result<usize> {
        if sha256s.is_empty() {
            return Ok(0);
        }
        let mut guard = self.session.lock().await;
        let sess = Self::ensure_session_locked(&mut guard).await?;
        let mut handles_to_delete: Vec<String> = Vec::new();
        for sha256 in sha256s {
            let (dirs, file_name) = mega_blob_segments(sha256);
            if let Some(node) = Self::find_node_by_segments(&sess.nodes, &dirs, Some(&file_name)) {
                handles_to_delete.push(node.handle().to_string());
            }
            let (ldirs, lname) = mega_legacy_blob_segments(sha256);
            if let Some(node) = Self::find_node_by_segments(&sess.nodes, &ldirs, Some(&lname)) {
                handles_to_delete.push(node.handle().to_string());
            }
        }

        let mut deleted = 0usize;
        for h in handles_to_delete {
            if let Some(node) = sess.nodes.get_node_by_handle(&h) {
                if sess.client.delete_node(node).await.is_ok() {
                    deleted += 1;
                }
            }
        }

        if deleted > 0 {
            if let Ok(refreshed) = sess.client.fetch_own_nodes().await {
                sess.nodes = refreshed;
            }
        }
        Ok(deleted)
    }

    async fn delete_manifest(&self, path: &str) -> Result<()> {
        let (dirs, file_name) = mega_manifest_segments(path);
        let mut guard = self.session.lock().await;
        let sess = Self::ensure_session_locked(&mut guard).await?;
        let handle = Self::find_node_by_segments(&sess.nodes, &dirs, Some(&file_name))
            .map(|n| n.handle().to_string());
        if let Some(h) = handle {
            if let Some(node) = sess.nodes.get_node_by_handle(&h) {
                sess.client
                    .delete_node(node)
                    .await
                    .map_err(|e| VaultError::Cloud(format!("MEGA delete_manifest({path}) failed: {e}")))?;
                if let Ok(refreshed) = sess.client.fetch_own_nodes().await {
                    sess.nodes = refreshed;
                }
            }
        }
        Ok(())
    }

    async fn delete_account_snapshots_dir(&self, flavor: &str, account_id: &str) -> Result<()> {
        let dirs = vec![
            ROOT_FOLDER_NAME.to_string(),
            "snapshots".to_string(),
            flavor.to_string(),
            account_id.to_string(),
        ];
        let mut guard = self.session.lock().await;
        let sess = Self::ensure_session_locked(&mut guard).await?;
        let handle = Self::find_node_by_segments(&sess.nodes, &dirs, None)
            .map(|n| n.handle().to_string());
        if let Some(h) = handle {
            if let Some(node) = sess.nodes.get_node_by_handle(&h) {
                sess.client
                    .delete_node(node)
                    .await
                    .map_err(|e| {
                        VaultError::Cloud(format!(
                            "MEGA delete_account_snapshots_dir({flavor}/{account_id}) failed: {e}"
                        ))
                    })?;
                if let Ok(refreshed) = sess.client.fetch_own_nodes().await {
                    sess.nodes = refreshed;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_mega_blob_and_manifest_paths_cleanly() {
        let (bdirs, bname) = mega_blob_segments("ab1234567890");
        assert_eq!(bdirs, vec!["WTFVault", "bundles"]);
        assert_eq!(bname, "ab1234567890.zst");
        assert_eq!(
            mega_cloud_path(&bdirs, &bname),
            "/Root/WTFVault/bundles/ab1234567890.zst"
        );

        let (mdirs, mname) =
            mega_manifest_segments("snapshots/_retail_/123#1/20261220T170000Z.manifest.json.zst");
        assert_eq!(mdirs, vec!["WTFVault", "snapshots", "_retail_", "123#1"]);
        assert_eq!(mname, "20261220T170000Z.manifest.json.zst");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn persists_and_reloads_mega_credentials_via_os_keyring() {
        let test_account = "mega_credentials_unit_test";
        let creds = StoredMegaCredentials {
            email: "test@example.com".into(),
            password: "s3cr3t-password".into(),
            session: Some("serialized-session-token".into()),
            display_name: Some("Kayle".into()),
        };
        let raw = serde_json::to_string(&creds).unwrap();
        let writer = keyring::Entry::new(KEYRING_SERVICE, test_account).unwrap();
        writer.set_password(&raw).unwrap();

        let reader = keyring::Entry::new(KEYRING_SERVICE, test_account).unwrap();
        let loaded_raw = reader.get_password().unwrap();
        let loaded: StoredMegaCredentials = serde_json::from_str(&loaded_raw).unwrap();
        assert_eq!(loaded.email, creds.email);
        assert_eq!(loaded.password, creds.password);
        assert_eq!(loaded.session, creds.session);
        assert_eq!(loaded.display_name, creds.display_name);

        let _ = reader.delete_credential();
    }
}
