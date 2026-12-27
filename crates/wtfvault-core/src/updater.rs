use crate::error::{Result, VaultError};
use std::fs;
use crate::storage::crypto::sha256_hex;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;

pub const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/Kybertop/WTFVault/releases/latest";
pub const GITHUB_RELEASES_LIST_URL: &str =
    "https://api.github.com/repos/Kybertop/WTFVault/releases?per_page=15";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangelogRelease {
    pub tag_name: String,
    pub version: String,
    pub name: String,
    pub published_at: String,
    pub html_url: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub release_notes: String,
    pub exe_download_url: Option<String>,
    pub checksums_url: Option<String>,
    pub exe_size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgress {
    pub phase: String,
    pub percent: f32,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub message: String,
}

pub type UpdateProgressCallback = Arc<dyn Fn(UpdateProgress) + Send + Sync>;

#[derive(Debug, Deserialize)]
struct GithubReleaseDto {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAssetDto>,
}

#[derive(Debug, Deserialize)]
struct GithubAssetDto {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

pub fn parse_github_release_json(json: &str, current_version: &str) -> Result<UpdateInfo> {
    let dto: GithubReleaseDto = serde_json::from_str(json)
        .map_err(|e| VaultError::Cloud(format!("Failed to parse GitHub release JSON: {e}")))?;
    let latest_clean = dto.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let current_clean = current_version
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();

    let exe_asset = dto
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("WTFVault.exe"));
    let sums_asset = dto
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"));

    Ok(UpdateInfo {
        current_version: current_clean.clone(),
        latest_version: latest_clean.clone(),
        update_available: is_newer_version(&current_clean, &latest_clean),
        release_url: dto.html_url,
        release_notes: dto.body.unwrap_or_default(),
        exe_download_url: exe_asset.map(|a| a.browser_download_url.clone()),
        checksums_url: sums_asset.map(|a| a.browser_download_url.clone()),
        exe_size_bytes: exe_asset.map(|a| a.size),
    })
}

pub fn parse_sha256_for_asset(sums_txt: &str, asset_name: &str) -> Option<String> {
    for line in sums_txt.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name.eq_ignore_ascii_case(asset_name) && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn verify_downloaded_sha256(bytes: &[u8], expected_hex: &str) -> bool {
    sha256_hex(bytes).eq_ignore_ascii_case(expected_hex.trim())
}

fn emit_upd(cb: &Option<UpdateProgressCallback>, p: UpdateProgress) {
    if let Some(f) = cb {
        f(p);
    }
}

pub async fn check_latest_release(current_version: &str) -> Result<UpdateInfo> {
    let client = reqwest::Client::builder()
        .user_agent(format!("WTFVault/{current_version}"))
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| VaultError::Cloud(format!("HTTP client error: {e}")))?;

    let resp = client
        .get(GITHUB_LATEST_RELEASE_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| VaultError::Cloud(format!("Failed to check GitHub releases: {e}")))?;

    if !resp.status().is_success() {
        return Err(VaultError::Cloud(format!(
            "GitHub release check returned HTTP {}",
            resp.status()
        )));
    }

    let text = resp
        .text()
        .await
        .map_err(|e| VaultError::Cloud(format!("Failed to read GitHub release response: {e}")))?;
    parse_github_release_json(&text, current_version)
}

pub async fn download_and_verify_update(
    info: &UpdateInfo,
    progress: Option<UpdateProgressCallback>,
) -> Result<Vec<u8>> {
    let exe_url = info.exe_download_url.as_deref().ok_or_else(|| {
        VaultError::Cloud("Release does not contain a WTFVault.exe asset".into())
    })?;


    let client = reqwest::Client::builder()
        .user_agent(format!("WTFVault/{}", info.current_version))
        .timeout(std::time::Duration::from_secs(180))
        .build()
        .map_err(|e| VaultError::Cloud(format!("HTTP client error: {e}")))?;

    emit_upd(
        &progress,
        UpdateProgress {
            phase: "downloading".into(),
            percent: 5.0,
            downloaded_bytes: 0,
            total_bytes: info.exe_size_bytes.unwrap_or(0),
            message: format!("Downloading WTFVault v{}...", info.latest_version),
        },
    );

    let mut resp = client
        .get(exe_url)
        .send()
        .await
        .map_err(|e| VaultError::Cloud(format!("Failed to download update: {e}")))?;

    if !resp.status().is_success() {
        return Err(VaultError::Cloud(format!(
            "Update download returned HTTP {}",
            resp.status()
        )));
    }

    let total_bytes = resp
        .content_length()
        .or(info.exe_size_bytes)
        .unwrap_or(0);
    let mut buf = Vec::with_capacity(total_bytes as usize);
    let mut last_emit_bytes: u64 = 0;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| VaultError::Cloud(format!("Error reading update stream: {e}")))?
    {
        buf.extend_from_slice(&chunk);
        let downloaded = buf.len() as u64;
        if downloaded.saturating_sub(last_emit_bytes) >= 256 * 1024 || downloaded == total_bytes {
            last_emit_bytes = downloaded;
            let pct = if total_bytes > 0 {
                5.0 + (downloaded as f32 / total_bytes as f32) * 80.0
            } else {
                50.0
            };
            emit_upd(
                &progress,
                UpdateProgress {
                    phase: "downloading".into(),
                    percent: pct.min(85.0),
                    downloaded_bytes: downloaded,
                    total_bytes,
                    message: format!("Downloading WTFVault v{}...", info.latest_version),
                },
            );
        }
    }

    emit_upd(
        &progress,
        UpdateProgress {
            phase: "verifying".into(),
            percent: 90.0,
            downloaded_bytes: buf.len() as u64,
            total_bytes: buf.len() as u64,
            message: "Verifying SHA-256 checksum...".into(),
        },
    );

    let url = info.checksums_url.as_ref()
        .ok_or_else(|| VaultError::Cloud("Missing SHA256SUMS.txt. Update cancelled.".into()))?;
    let sums = client.get(url).send().await
        .and_then(|r| r.error_for_status())
        .map_err(|e| VaultError::Cloud(format!("Cannot fetch checksums: {e}")))?
        .text().await.map_err(|e| VaultError::Cloud(format!("Cannot read checksums: {e}")))?;
    let expected = parse_sha256_for_asset(&sums, "WTFVault.exe")
        .ok_or_else(|| VaultError::Cloud("No valid checksum for WTFVault.exe".into()))?;
    if !verify_downloaded_sha256(&buf, &expected) {
        return Err(VaultError::IntegrityMismatch {
            path: "WTFVault.exe".into(), expected, actual: sha256_hex(&buf),
        });
    }
    Ok(buf)
}

/// A failed automatic attempt can only be retried by the user or a newer release.
pub fn claim_auto_update(dir: &Path, version: &str) -> std::io::Result<bool> {
    let (a,b,c) = parse_semver(version).ok_or(std::io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    match fs::File::create_new(dir.join(format!("attempt-{a}.{b}.{c}"))) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}

/// Stage beside the running EXE so all renames stay on the same volume.
/// A locked file must leave the current process alive, never relaunch the old copy.
pub fn replace_and_start(
    current: &Path, bytes: &[u8], launch: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    use std::io::{Error, Write};
    if bytes.is_empty() || fs::read(current)? == bytes {
        return Err(Error::other("Update is empty or identical to this version."));
    }
    let id = uuid::Uuid::new_v4();
    let staged = current.with_extension(format!("{id}.tmp"));
    let backup = current.with_extension(format!("{id}.bak"));
    let mut file = fs::File::create_new(&staged)?;
    let result = (|| {
        let written = file.write_all(bytes).and_then(|_| file.sync_all());
        drop(file);
        written?;
        if fs::read(&staged)? != bytes {
            return Err(Error::other("Staged update failed verification."));
        }
        fs::rename(current, &backup)?;
        let install = (|| {
            fs::rename(&staged, current)?;
            if fs::read(current)? != bytes {
                return Err(Error::other("Installed update failed verification."));
            }
            launch(current)
        })();
        if let Err(e) = install {
            fs::rename(&backup, current).map_err(|err| Error::other(
                format!("{e}. Restore failed ({err}). Original saved at {}", backup.display())
            ))?;
            return Err(e);
        }
        Ok(())
    })();
    if result.is_err() { let _ = fs::remove_file(&staged); }
    result
}


pub fn parse_github_releases_json(json: &str) -> Result<Vec<ChangelogRelease>> {
    let dtos: Vec<GithubReleaseDto> = serde_json::from_str(json)
        .map_err(|e| VaultError::Cloud(format!("Failed to parse GitHub releases list: {e}")))?;
    Ok(dtos
        .into_iter()
        .map(|d| {
            let version = d.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
            ChangelogRelease {
                name: d.name.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| d.tag_name.clone()),
                tag_name: d.tag_name,
                version,
                published_at: d.published_at.unwrap_or_default(),
                html_url: d.html_url,
                body: d.body.unwrap_or_default(),
            }
        })
        .collect())
}

pub async fn fetch_changelog(current_version: &str) -> Result<Vec<ChangelogRelease>> {
    let client = reqwest::Client::builder()
        .user_agent(format!("WTFVault/{current_version}"))
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| VaultError::Cloud(format!("HTTP client error: {e}")))?;

    let resp = client
        .get(GITHUB_RELEASES_LIST_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| VaultError::Cloud(format!("Failed to fetch GitHub releases: {e}")))?;

    if !resp.status().is_success() {
        return Err(VaultError::Cloud(format!(
            "GitHub changelog request returned HTTP {}",
            resp.status()
        )));
    }

    let text = resp
        .text()
        .await
        .map_err(|e| VaultError::Cloud(format!("Failed to read GitHub changelog response: {e}")))?;
    parse_github_releases_json(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_cleanly() {
        assert!(is_newer_version("0.2.1", "0.3.0"));
        assert!(is_newer_version("v0.2.1", "v0.3.0"));
        assert!(is_newer_version("0.3.0", "0.3.1"));
        assert!(is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("0.3.0", "0.3.0"));
        assert!(!is_newer_version("0.3.1", "0.3.0"));
        assert!(!is_newer_version("1.0.0", "0.9.9"));
    }

    #[test]
    fn parses_github_release_and_verifies_sha256() {
        let sample = r#"{
            "tag_name": "v0.3.0",
            "html_url": "https://github.com/Kybertop/WTFVault/releases/tag/v0.3.0",
            "body": "Release notes",
            "assets": [
                {
                    "name": "WTFVault.exe",
                    "browser_download_url": "https://example.com/WTFVault.exe",
                    "size": 18674176
                },
                {
                    "name": "SHA256SUMS.txt",
                    "browser_download_url": "https://example.com/SHA256SUMS.txt",
                    "size": 186
                }
            ]
        }"#;
        let info = parse_github_release_json(sample, "0.2.1").unwrap();
        assert!(info.update_available);
        assert_eq!(info.latest_version, "0.3.0");
        assert_eq!(
            info.exe_download_url.as_deref(),
            Some("https://example.com/WTFVault.exe")
        );
        assert_eq!(
            info.checksums_url.as_deref(),
            Some("https://example.com/SHA256SUMS.txt")
        );

        let payload = b"wtfvault-binary-test";
        let expected = sha256_hex(payload);
        let sums = format!(
            "{expected}  WTFVault.exe
0000000000000000000000000000000000000000000000000000000000000000  WTFVault-v0.3.0-windows-x64-portable.zip
"
        );
        let parsed = parse_sha256_for_asset(&sums, "WTFVault.exe").unwrap();
        assert_eq!(parsed, expected);
        assert!(verify_downloaded_sha256(payload, &parsed));
        assert!(!verify_downloaded_sha256(b"tampered", &parsed));
    }

    #[test]
    fn parses_github_releases_list_for_changelog() {
        let sample = r#"[
            {
                "tag_name": "v0.3.2",
                "name": "WTFVault v0.3.2",
                "published_at": "2026-12-21T08:50:00Z",
                "html_url": "https://github.com/Kybertop/WTFVault/releases/tag/v0.3.2",
                "body": "- Fixed character data loading\n- Added Changelog view"
            }
        ]"#;
        let list = parse_github_releases_json(sample).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].version, "0.3.2");
        assert_eq!(list[0].name, "WTFVault v0.3.2");
    }
}

#[cfg(test)]
mod restart_tests {
    use super::*;

    #[test]
    fn one_automatic_attempt_per_release() {
        let d = tempfile::tempdir().unwrap();
        assert!(claim_auto_update(d.path(), "v0.6.1").unwrap());
        assert!(!claim_auto_update(d.path(), "0.6.1").unwrap());
        assert!(claim_auto_update(d.path(), "0.6.2").unwrap());
    }

    #[test]
    fn restart_only_after_replacement_and_restore_on_launch_failure() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("WTFVault (1) & 100%.exe");
        fs::write(&p, b"old").unwrap();
        assert!(replace_and_start(&p, b"old", |_| panic!("old app restarted")).is_err());
        assert!(replace_and_start(&p, b"new", |path| {
            assert_eq!(fs::read(path)?, b"new");
            Err(std::io::ErrorKind::PermissionDenied.into())
        }).is_err());
        assert_eq!(fs::read(&p).unwrap(), b"old");
        replace_and_start(&p, b"new", |path| {
            assert_eq!(fs::read(path)?, b"new");
            Ok(())
        }).unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"new");
    }

    #[cfg(windows)]
    #[test]
    fn running_portable_copy_can_replace_itself() {
        const CHILD: &str = "WTFVAULT_TEST_PORTABLE_PATH";
        let current = std::env::current_exe().unwrap();
        if let Some(expected) = std::env::var_os(CHILD) {
            assert_eq!(current.canonicalize().unwrap(), Path::new(&expected).canonicalize().unwrap());
            assert_eq!(current.file_name().unwrap(), "Test Vault (1).exe");
            replace_and_start(&current, b"simulated release", |exe| {
                assert_eq!(fs::read(exe)?, b"simulated release");
                Ok(())
            }).unwrap();
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let target = d.path().join("Test Vault (1).exe");
        fs::copy(current, &target).unwrap();
        let status = std::process::Command::new(&target)
            .env(CHILD, &target)
            .arg("restart_tests::running_portable_copy_can_replace_itself")
            .status().unwrap();
        assert!(status.success());
        assert_eq!(fs::read(target).unwrap(), b"simulated release");
    }

    #[cfg(windows)]
    #[test]
    fn locked_executable_does_not_restart() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("WTFVault (1).exe");
        fs::write(&p, b"old").unwrap();
        let _lock = fs::OpenOptions::new().read(true).share_mode(1).open(&p).unwrap();
        assert!(replace_and_start(&p, b"new", |_| panic!("locked app restarted")).is_err());
        assert_eq!(fs::read(&p).unwrap(), b"old");
    }
}
