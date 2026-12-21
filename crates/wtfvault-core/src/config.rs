use crate::error::Result;
use crate::storage::atomic::atomic_write_bytes;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloudProviderKind {
    Mega,
    GoogleDrive,
    Local,
}

impl Default for CloudProviderKind {
    fn default() -> Self {
        Self::Mega
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AddOnsSyncMode {
    Hybrid,
    FullMirror,
}

impl Default for AddOnsSyncMode {
    fn default() -> Self {
        Self::Hybrid
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigWtfRestoreMode {
    PortableOnly,
    FullExact,
}

impl Default for ConfigWtfRestoreMode {
    fn default() -> Self {
        Self::PortableOnly
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupScope {
    #[serde(default = "default_true")]
    pub addon_settings: bool,
    #[serde(default = "default_true")]
    pub addons_files: bool,
    #[serde(default = "default_true")]
    pub wow_settings: bool,
    #[serde(default = "default_true")]
    pub keybinds_and_macros: bool,
    #[serde(default = "default_true")]
    pub character_stats_and_data: bool,
}

impl Default for BackupScope {
    fn default() -> Self {
        Self {
            addon_settings: true,
            addons_files: true,
            wow_settings: true,
            keybinds_and_macros: true,
            character_stats_and_data: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountSyncState {
    pub last_synced_utc: DateTime<Utc>,
    pub last_snapshot_id: String,
    pub last_snapshot_hash: String,
    pub last_total_bytes: u64,
    pub last_file_count: usize,
    pub provider: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MainCharacterRef {
    pub realm: String,
    pub character_name: String,
    #[serde(default = "default_true")]
    pub auto_apply_to_new_chars: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleDriveSettings {
    pub client_id: String,
    pub client_secret: Option<String>,
    pub use_app_data_folder: bool,
}

impl Default for GoogleDriveSettings {
    fn default() -> Self {
        let default_cid = option_env!("WTFVAULT_GOOGLE_CLIENT_ID")
            .map(String::from)
            .or_else(|| std::env::var("WTFVAULT_GOOGLE_CLIENT_ID").ok())
            .unwrap_or_default();
        Self {
            client_id: default_cid,
            client_secret: None,
            use_app_data_folder: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub machine_id: String,
    pub machine_name: String,
    pub wow_root: Option<PathBuf>,
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default)]
    pub active_cloud_provider: CloudProviderKind,
    #[serde(default)]
    pub local_vault_dir: Option<PathBuf>,
    #[serde(default)]
    pub main_account_key: Option<String>,
    #[serde(default)]
    pub backup_scope: BackupScope,
    #[serde(default = "default_true")]
    pub auto_install_addon: bool,
    #[serde(default)]
    pub main_character_per_account: BTreeMap<String, MainCharacterRef>,
    #[serde(default)]
    pub applied_template_characters: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub account_sync_states: BTreeMap<String, AccountSyncState>,
    pub addons_sync_mode: AddOnsSyncMode,
    pub default_config_restore_mode: ConfigWtfRestoreMode,
    pub auto_sync_enabled: bool,
    #[serde(default = "default_true")]
    pub auto_sync_require_confirmation: bool,
    #[serde(default = "default_true")]
    pub auto_update_enabled: bool,
    pub sync_interval_minutes: u64,
    pub auto_start_enabled: bool,
    pub quiet_popouts: bool,
    pub e2ee_enabled: bool,
    pub rollback_retention: usize,
    pub account_nicknames: BTreeMap<String, String>,
    pub base_manifest_hashes: BTreeMap<String, String>,
    pub google_drive: GoogleDriveSettings,
}

impl Default for AppConfig {
    fn default() -> Self {
        let host = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "PC".to_string());
        Self {
            machine_id: uuid::Uuid::new_v4().to_string(),
            machine_name: host,
            wow_root: None,
            onboarding_completed: false,
            active_cloud_provider: CloudProviderKind::Mega,
            local_vault_dir: None,
            main_account_key: None,
            backup_scope: BackupScope::default(),
            auto_install_addon: true,
            main_character_per_account: BTreeMap::new(),
            applied_template_characters: BTreeMap::new(),
            account_sync_states: BTreeMap::new(),
            addons_sync_mode: AddOnsSyncMode::Hybrid,
            default_config_restore_mode: ConfigWtfRestoreMode::PortableOnly,
            auto_sync_enabled: true,
            auto_sync_require_confirmation: true,
            auto_update_enabled: true,
            sync_interval_minutes: 15,
            auto_start_enabled: true,
            quiet_popouts: true,
            e2ee_enabled: false,
            rollback_retention: 5,
            account_nicknames: BTreeMap::new(),
            base_manifest_hashes: BTreeMap::new(),
            google_drive: GoogleDriveSettings::default(),
        }
    }
}

impl AppConfig {
    pub fn account_key(flavor: &str, account_id: &str) -> String {
        format!("{flavor}::{account_id}")
    }

    pub fn nickname_for(&self, flavor: &str, account_id: &str) -> Option<&str> {
        self.account_nicknames
            .get(&Self::account_key(flavor, account_id))
            .map(String::as_str)
    }

    pub fn set_nickname(&mut self, flavor: &str, account_id: &str, nickname: String) {
        let key = Self::account_key(flavor, account_id);
        let trimmed = nickname.trim().to_string();
        if trimmed.is_empty() {
            self.account_nicknames.remove(&key);
        } else {
            self.account_nicknames.insert(key, trimmed);
        }
    }

    pub fn base_manifest_hash(&self, flavor: &str, account_id: &str) -> Option<&str> {
        self.base_manifest_hashes
            .get(&Self::account_key(flavor, account_id))
            .map(String::as_str)
    }

    pub fn set_base_manifest_hash(&mut self, flavor: &str, account_id: &str, hash: String) {
        self.base_manifest_hashes
            .insert(Self::account_key(flavor, account_id), hash);
    }

    pub fn load_or_default(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let data = serde_json::to_vec_pretty(self)?;
        atomic_write_bytes(path, &data)
    }
}

pub fn default_data_dir() -> PathBuf {
    if let Some(proj) = directories::ProjectDirs::from("com", "kybertop", "WTFVault") {
        proj.data_local_dir().to_path_buf()
    } else {
        std::env::temp_dir().join("WTFVault")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn onboarding_cloud_scope_and_main_account_persist() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.json");
        let mut cfg = AppConfig::load_or_default(&path).unwrap();
        assert!(!cfg.onboarding_completed);
        assert_eq!(cfg.active_cloud_provider, CloudProviderKind::Mega);
        assert!(cfg.auto_install_addon);
        assert_eq!(cfg.backup_scope, BackupScope::default());

        cfg.onboarding_completed = true;
        cfg.active_cloud_provider = CloudProviderKind::Local;
        cfg.main_account_key = Some("_retail_::123#1".into());
        cfg.backup_scope.addons_files = false;
        cfg.backup_scope.keybinds_and_macros = false;
        cfg.main_character_per_account.insert(
            "_retail_::123#1".into(),
            MainCharacterRef {
                realm: "Silvermoon".into(),
                character_name: "Kayle".into(),
                auto_apply_to_new_chars: true,
            },
        );
        cfg.save(&path).unwrap();

        let reloaded = AppConfig::load_or_default(&path).unwrap();
        assert!(reloaded.onboarding_completed);
        assert_eq!(reloaded.main_account_key.as_deref(), Some("_retail_::123#1"));
        assert!(!reloaded.backup_scope.addons_files);
        assert!(!reloaded.backup_scope.keybinds_and_macros);
        assert!(reloaded.backup_scope.addon_settings);
        assert_eq!(
            reloaded
                .main_character_per_account
                .get("_retail_::123#1")
                .map(|m| m.character_name.as_str()),
            Some("Kayle")
        );
    }
}
