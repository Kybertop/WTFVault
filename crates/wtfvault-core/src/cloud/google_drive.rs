use crate::cloud::{AuthStatus, CloudProvider, StorageQuota};
use crate::config::GoogleDriveSettings;
use crate::error::{Result, VaultError};
use crate::storage::snapshot::{CloudIndex, SnapshotManifest};
use async_trait::async_trait;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Duration, Utc};
use rand::RngCore;
use reqwest::multipart::{Form, Part};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

const KEYRING_SERVICE: &str = "com.kybertop.wtfvault";
const KEYRING_GOOGLE_ACCOUNT: &str = "google_drive_oauth";
const GOOGLE_AUTH_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";
const DRIVE_API_BASE: &str = "https://www.googleapis.com/drive/v3";
const DRIVE_UPLOAD_BASE: &str = "https://www.googleapis.com/upload/drive/v3";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredOAuthTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at_utc: DateTime<Utc>,
    pub email: Option<String>,
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleOAuthPending {
    pub auth_url: String,
    pub redirect_uri: String,
    pub state: String,
    pub code_verifier: String,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct DriveFileList {
    files: Vec<DriveFile>,
}

#[derive(Debug, Deserialize)]
struct DriveFile {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct AboutResponse {
    user: Option<AboutUser>,
    #[serde(rename = "storageQuota")]
    storage_quota: Option<AboutQuota>,
}

#[derive(Debug, Deserialize)]
struct AboutUser {
    #[serde(rename = "emailAddress")]
    email_address: Option<String>,
    #[serde(rename = "displayName")]
    display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AboutQuota {
    usage: Option<String>,
    limit: Option<String>,
}

pub struct GoogleDriveProvider {
    settings: GoogleDriveSettings,
    http: reqwest::Client,
}

impl GoogleDriveProvider {
    pub fn new(settings: GoogleDriveSettings) -> Self {
        Self {
            settings,
            http: reqwest::Client::new(),
        }
    }

    pub fn load_tokens() -> Result<Option<StoredOAuthTokens>> {
        let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_GOOGLE_ACCOUNT)
            .map_err(|e| VaultError::Auth(format!("Keyring init failed: {e}")))?;
        match entry.get_password() {
            Ok(json) => {
                let tokens: StoredOAuthTokens = serde_json::from_str(&json)?;
                Ok(Some(tokens))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(VaultError::Auth(format!("Keyring read failed: {e}"))),
        }
    }

    pub fn save_tokens(tokens: &StoredOAuthTokens) -> Result<()> {
        let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_GOOGLE_ACCOUNT)
            .map_err(|e| VaultError::Auth(format!("Keyring init failed: {e}")))?;
        let json = serde_json::to_string(tokens)?;
        entry
            .set_password(&json)
            .map_err(|e| VaultError::Auth(format!("Keyring write failed: {e}")))
    }

    pub fn clear_tokens() -> Result<()> {
        let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_GOOGLE_ACCOUNT)
            .map_err(|e| VaultError::Auth(format!("Keyring init failed: {e}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(VaultError::Auth(format!("Keyring delete failed: {e}"))),
        }
    }

    pub fn generate_pkce_pair() -> (String, String) {
        let mut bytes = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut bytes);
        let verifier = URL_SAFE_NO_PAD.encode(bytes);
        let digest = Sha256::digest(verifier.as_bytes());
        let challenge = URL_SAFE_NO_PAD.encode(digest);
        (verifier, challenge)
    }

    pub fn build_auth_url(&self, redirect_uri: &str) -> Result<GoogleOAuthPending> {
        if self.settings.client_id.trim().is_empty() {
            return Err(VaultError::Auth(
                "Google Drive OAuth Client ID is not configured".into(),
            ));
        }
        let (verifier, challenge) = Self::generate_pkce_pair();
        let mut state_bytes = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut state_bytes);
        let state = URL_SAFE_NO_PAD.encode(state_bytes);

        let scope = if self.settings.use_app_data_folder {
            "https://www.googleapis.com/auth/drive.appdata"
        } else {
            "https://www.googleapis.com/auth/drive.file"
        };

        let mut url = Url::parse(GOOGLE_AUTH_ENDPOINT)
            .map_err(|e| VaultError::Auth(format!("Invalid auth URL: {e}")))?;
        url.query_pairs_mut()
            .append_pair("client_id", self.settings.client_id.trim())
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("response_type", "code")
            .append_pair("scope", scope)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", &state)
            .append_pair("access_type", "offline")
            .append_pair("prompt", "consent");

        Ok(GoogleOAuthPending {
            auth_url: url.to_string(),
            redirect_uri: redirect_uri.to_string(),
            state,
            code_verifier: verifier,
        })
    }

    pub async fn run_loopback_oauth<F>(&self, open_browser: F) -> Result<StoredOAuthTokens>
    where
        F: FnOnce(&str) -> Result<()>,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        let redirect_uri = format!("http://127.0.0.1:{port}/callback");
        let pending = self.build_auth_url(&redirect_uri)?;

        open_browser(&pending.auth_url)?;

        let (mut stream, _) = tokio::time::timeout(
            std::time::Duration::from_secs(180),
            listener.accept(),
        )
        .await
        .map_err(|_| VaultError::Auth("OAuth login timed out after 3 minutes".into()))??;

        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).await?;
        let req_str = String::from_utf8_lossy(&buf[..n]);
        let first_line = req_str.lines().next().unwrap_or("");
        let path_part = first_line.split_whitespace().nth(1).unwrap_or("/");
        let full_url = Url::parse(&format!("http://127.0.0.1:{port}{path_part}"))
            .map_err(|e| VaultError::Auth(format!("Invalid callback URL: {e}")))?;

        let mut code = None;
        let mut returned_state = None;
        for (k, v) in full_url.query_pairs() {
            if k == "code" {
                code = Some(v.into_owned());
            } else if k == "state" {
                returned_state = Some(v.into_owned());
            }
        }

        let html = "HTTP/1.1 200 OK
Content-Type: text/html; charset=utf-8

<html><body style='background:#0B0C0F;color:#EDEFF5;font-family:sans-serif;padding:32px'><h2>WTFVault connected</h2><p>You can close this browser tab and return to WTFVault.</p></body></html>";
        let _ = stream.write_all(html.as_bytes()).await;

        if returned_state.as_deref() != Some(pending.state.as_str()) {
            return Err(VaultError::Auth("OAuth CSRF state mismatch".into()));
        }
        let code = code.ok_or_else(|| VaultError::Auth("OAuth callback missing authorization code".into()))?;

        let mut form_params = vec![
            ("client_id", self.settings.client_id.trim().to_string()),
            ("code", code),
            ("code_verifier", pending.code_verifier),
            ("grant_type", "authorization_code".to_string()),
            ("redirect_uri", redirect_uri),
        ];
        if let Some(secret) = self.settings.client_secret.as_deref().filter(|s| !s.is_empty()) {
            form_params.push(("client_secret", secret.to_string()));
        }

        let resp = self
            .http
            .post(GOOGLE_TOKEN_ENDPOINT)
            .form(&form_params)
            .send()
            .await
            .map_err(|e| VaultError::Auth(format!("Token request failed: {e}")))?;

        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(VaultError::Auth(format!("Token exchange failed: {body}")));
        }

        let tr: TokenResponse = resp
            .json()
            .await
            .map_err(|e| VaultError::Auth(format!("Invalid token JSON: {e}")))?;

        let mut tokens = StoredOAuthTokens {
            access_token: tr.access_token,
            refresh_token: tr.refresh_token,
            expires_at_utc: Utc::now() + Duration::seconds(tr.expires_in.unwrap_or(3500)),
            email: None,
            display_name: None,
        };

        if let Ok(about) = self.fetch_about(&tokens.access_token).await {
            if let Some(u) = about.user {
                tokens.email = u.email_address;
                tokens.display_name = u.display_name;
            }
        }

        Self::save_tokens(&tokens)?;
        Ok(tokens)
    }

    async fn valid_access_token(&self) -> Result<String> {
        let mut tokens = Self::load_tokens()?
            .ok_or_else(|| VaultError::Auth("Google Drive is not connected".into()))?;
        if tokens.expires_at_utc > Utc::now() + Duration::seconds(60) {
            return Ok(tokens.access_token);
        }
        let refresh = tokens
            .refresh_token
            .clone()
            .ok_or_else(|| VaultError::Auth("Missing refresh token; please sign in again".into()))?;

        let mut form_params = vec![
            ("client_id", self.settings.client_id.trim().to_string()),
            ("refresh_token", refresh),
            ("grant_type", "refresh_token".to_string()),
        ];
        if let Some(secret) = self.settings.client_secret.as_deref().filter(|s| !s.is_empty()) {
            form_params.push(("client_secret", secret.to_string()));
        }

        let resp = self
            .http
            .post(GOOGLE_TOKEN_ENDPOINT)
            .form(&form_params)
            .send()
            .await
            .map_err(|e| VaultError::Auth(format!("Token refresh failed: {e}")))?;

        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(VaultError::Auth(format!("Token refresh failed: {body}")));
        }

        let tr: TokenResponse = resp
            .json()
            .await
            .map_err(|e| VaultError::Auth(format!("Invalid refresh JSON: {e}")))?;
        tokens.access_token = tr.access_token;
        tokens.expires_at_utc = Utc::now() + Duration::seconds(tr.expires_in.unwrap_or(3500));
        Self::save_tokens(&tokens)?;
        Ok(tokens.access_token)
    }

    async fn fetch_about(&self, token: &str) -> Result<AboutResponse> {
        let resp = self
            .http
            .get(format!("{DRIVE_API_BASE}/about"))
            .bearer_auth(token)
            .query(&[("fields", "user,storageQuota")])
            .send()
            .await
            .map_err(|e| VaultError::Cloud(format!("Drive about failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(VaultError::Cloud(format!(
                "Drive about status {}",
                resp.status()
            )));
        }
        resp.json()
            .await
            .map_err(|e| VaultError::Cloud(format!("Drive about JSON error: {e}")))
    }

    fn space_name(&self) -> &'static str {
        if self.settings.use_app_data_folder {
            "appDataFolder"
        } else {
            "drive"
        }
    }

    async fn ensure_root_folder(&self, token: &str) -> Result<String> {
        if self.settings.use_app_data_folder {
            return Ok("appDataFolder".to_string());
        }
        let q = "name = 'WTFVault' and mimeType = 'application/vnd.google-apps.folder' and trashed = false";
        let resp = self
            .http
            .get(format!("{DRIVE_API_BASE}/files"))
            .bearer_auth(token)
            .query(&[("q", q), ("spaces", "drive"), ("fields", "files(id,name)")])
            .send()
            .await
            .map_err(|e| VaultError::Cloud(e.to_string()))?;
        let list: DriveFileList = resp
            .json()
            .await
            .map_err(|e| VaultError::Cloud(e.to_string()))?;
        if let Some(f) = list.files.first() {
            return Ok(f.id.clone());
        }

        let create = self
            .http
            .post(format!("{DRIVE_API_BASE}/files"))
            .bearer_auth(token)
            .json(&serde_json::json!({
                "name": "WTFVault",
                "mimeType": "application/vnd.google-apps.folder"
            }))
            .send()
            .await
            .map_err(|e| VaultError::Cloud(e.to_string()))?;
        let created: DriveFile = create
            .json()
            .await
            .map_err(|e| VaultError::Cloud(e.to_string()))?;
        Ok(created.id)
    }

    async fn find_file_by_key(&self, token: &str, parent_id: &str, key: &str) -> Result<Option<String>> {
        let escaped = key.replace('\'', "\'");
        let q = format!("name = '{escaped}' and '{parent_id}' in parents and trashed = false");
        let resp = self
            .http
            .get(format!("{DRIVE_API_BASE}/files"))
            .bearer_auth(token)
            .query(&[
                ("q", q.as_str()),
                ("spaces", self.space_name()),
                ("fields", "files(id,name)"),
            ])
            .send()
            .await
            .map_err(|e| VaultError::Cloud(e.to_string()))?;
        let list: DriveFileList = resp
            .json()
            .await
            .map_err(|e| VaultError::Cloud(e.to_string()))?;
        Ok(list.files.first().map(|f| f.id.clone()))
    }

    async fn upload_key_bytes(&self, key: &str, data: &[u8]) -> Result<()> {
        let token = self.valid_access_token().await?;
        let parent_id = self.ensure_root_folder(&token).await?;
        let existing = self.find_file_by_key(&token, &parent_id, key).await?;

        if let Some(file_id) = existing {
            let resp = self
                .http
                .patch(format!("{DRIVE_UPLOAD_BASE}/files/{file_id}?uploadType=media"))
                .bearer_auth(&token)
                .body(data.to_vec())
                .send()
                .await
                .map_err(|e| VaultError::Cloud(e.to_string()))?;
            if !resp.status().is_success() {
                return Err(VaultError::Cloud(format!(
                    "Drive update failed ({})",
                    resp.status()
                )));
            }
            return Ok(());
        }

        let meta = serde_json::json!({
            "name": key,
            "parents": [parent_id],
        });
        let form = Form::new()
            .part(
                "metadata",
                Part::text(meta.to_string())
                    .mime_str("application/json")
                    .map_err(|e| VaultError::Cloud(e.to_string()))?,
            )
            .part(
                "file",
                Part::bytes(data.to_vec())
                    .mime_str("application/octet-stream")
                    .map_err(|e| VaultError::Cloud(e.to_string()))?,
            );

        let resp = self
            .http
            .post(format!("{DRIVE_UPLOAD_BASE}/files?uploadType=multipart"))
            .bearer_auth(&token)
            .multipart(form)
            .send()
            .await
            .map_err(|e| VaultError::Cloud(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(VaultError::Cloud(format!(
                "Drive upload failed ({})",
                resp.status()
            )));
        }
        Ok(())
    }

    async fn download_key_bytes(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let token = self.valid_access_token().await?;
        let parent_id = self.ensure_root_folder(&token).await?;
        let Some(file_id) = self.find_file_by_key(&token, &parent_id, key).await? else {
            return Ok(None);
        };
        let resp = self
            .http
            .get(format!("{DRIVE_API_BASE}/files/{file_id}?alt=media"))
            .bearer_auth(&token)
            .send()
            .await
            .map_err(|e| VaultError::Cloud(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(VaultError::Cloud(format!(
                "Drive download failed ({})",
                resp.status()
            )));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| VaultError::Cloud(e.to_string()))?;
        Ok(Some(bytes.to_vec()))
    }
}

#[async_trait]
impl CloudProvider for GoogleDriveProvider {
    fn provider_id(&self) -> &'static str {
        "google_drive"
    }

    fn display_name(&self) -> &'static str {
        "Google Drive"
    }

    async fn auth_status(&self) -> Result<AuthStatus> {
        match Self::load_tokens()? {
            Some(t) => Ok(AuthStatus {
                connected: true,
                account_email: t.email,
                account_name: t.display_name,
            }),
            None => Ok(AuthStatus {
                connected: false,
                account_email: None,
                account_name: None,
            }),
        }
    }

    async fn quota(&self) -> Result<StorageQuota> {
        let token = self.valid_access_token().await?;
        let about = self.fetch_about(&token).await?;
        let q = about.storage_quota.unwrap_or(AboutQuota {
            usage: None,
            limit: None,
        });
        Ok(StorageQuota {
            used_bytes: q.usage.and_then(|s| s.parse().ok()).unwrap_or(0),
            total_bytes: q.limit.and_then(|s| s.parse().ok()),
        })
    }

    async fn get_index(&self) -> Result<Option<CloudIndex>> {
        let Some(bytes) = self.download_key_bytes("index.json").await? else {
            return Ok(None);
        };
        Ok(Some(serde_json::from_slice(&bytes)?))
    }

    async fn put_index(&self, index: &CloudIndex) -> Result<()> {
        let data = serde_json::to_vec_pretty(index)?;
        self.upload_key_bytes("index.json", &data).await
    }

    async fn has_blob(&self, sha256: &str) -> Result<bool> {
        let token = self.valid_access_token().await?;
        let parent_id = self.ensure_root_folder(&token).await?;
        let key = SnapshotManifest::blob_remote_path(sha256);
        Ok(self.find_file_by_key(&token, &parent_id, &key).await?.is_some())
    }

    async fn upload_blob(&self, sha256: &str, data: &[u8]) -> Result<()> {
        let key = SnapshotManifest::blob_remote_path(sha256);
        self.upload_key_bytes(&key, data).await
    }

    async fn download_blob(&self, sha256: &str) -> Result<Vec<u8>> {
        let key = SnapshotManifest::blob_remote_path(sha256);
        self.download_key_bytes(&key)
            .await?
            .ok_or_else(|| VaultError::Cloud(format!("Blob not found on Drive: {sha256}")))
    }

    async fn put_manifest(&self, path: &str, data: &[u8]) -> Result<()> {
        self.upload_key_bytes(path, data).await
    }

    async fn get_manifest(&self, path: &str) -> Result<Vec<u8>> {
        self.download_key_bytes(path)
            .await?
            .ok_or_else(|| VaultError::Cloud(format!("Manifest not found on Drive: {path}")))
    }

    async fn list_snapshots(&self, flavor: &str, account_id: &str) -> Result<Vec<String>> {
        let token = self.valid_access_token().await?;
        let parent_id = self.ensure_root_folder(&token).await?;
        let prefix = format!("snapshots/{flavor}/{account_id}/");
        let q = format!("name contains '{prefix}' and '{parent_id}' in parents and trashed = false");
        let resp = self
            .http
            .get(format!("{DRIVE_API_BASE}/files"))
            .bearer_auth(&token)
            .query(&[
                ("q", q.as_str()),
                ("spaces", self.space_name()),
                ("fields", "files(id,name)"),
            ])
            .send()
            .await
            .map_err(|e| VaultError::Cloud(e.to_string()))?;
        let list: DriveFileList = resp
            .json()
            .await
            .map_err(|e| VaultError::Cloud(e.to_string()))?;
        let mut names: Vec<String> = list.files.into_iter().map(|f| f.name).collect();
        names.sort();
        Ok(names)
    }

    async fn list_blobs(&self) -> Result<Vec<String>> {
        let token = self.valid_access_token().await?;
        let parent_id = self.ensure_root_folder(&token).await?;
        let q = format!("name contains 'blobs/' and '{parent_id}' in parents and trashed = false");
        let resp = self
            .http
            .get(format!("{DRIVE_API_BASE}/files"))
            .bearer_auth(&token)
            .query(&[
                ("q", q.as_str()),
                ("spaces", self.space_name()),
                ("fields", "files(id,name)"),
                ("pageSize", "1000"),
            ])
            .send()
            .await
            .map_err(|e| VaultError::Cloud(e.to_string()))?;
        let list: DriveFileList = resp
            .json()
            .await
            .map_err(|e| VaultError::Cloud(e.to_string()))?;
        let mut seen = std::collections::BTreeSet::new();
        for f in list.files {
            if let Some(fname) = f.name.rsplit('/').next() {
                if let Some(sha) = fname.strip_suffix(".zst") {
                    seen.insert(sha.to_string());
                }
            }
        }
        Ok(seen.into_iter().collect())
    }

    async fn delete_blob(&self, sha256: &str) -> Result<()> {
        let token = self.valid_access_token().await?;
        let parent_id = self.ensure_root_folder(&token).await?;
        let key = SnapshotManifest::blob_remote_path(sha256);
        if let Some(file_id) = self.find_file_by_key(&token, &parent_id, &key).await? {
            let _ = self
                .http
                .delete(format!("{DRIVE_API_BASE}/files/{file_id}"))
                .bearer_auth(&token)
                .send()
                .await;
        }
        Ok(())
    }

    async fn delete_manifest(&self, path: &str) -> Result<()> {
        let token = self.valid_access_token().await?;
        let parent_id = self.ensure_root_folder(&token).await?;
        if let Some(file_id) = self.find_file_by_key(&token, &parent_id, path).await? {
            let _ = self
                .http
                .delete(format!("{DRIVE_API_BASE}/files/{file_id}"))
                .bearer_auth(&token)
                .send()
                .await;
        }
        Ok(())
    }

    async fn delete_account_snapshots_dir(&self, flavor: &str, account_id: &str) -> Result<()> {
        let manifests = self.list_snapshots(flavor, account_id).await?;
        for m in manifests {
            let _ = self.delete_manifest(&m).await;
        }
        Ok(())
    }
}
