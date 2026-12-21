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
    #[serde(default)]
    pub settings_updated_utc: Option<DateTime<Utc>>,
    pub base_manifest_hashes: BTreeMap<String, String>,
    pub google_drive: GoogleDriveSettings,
    #[serde(default = "default_auction_region")]
    pub auction_region: String,
    #[serde(default)]
    pub auction_favorites: Vec<String>,
}

fn default_auction_region() -> String {
    "eu".to_string()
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
            settings_updated_utc: None,
            base_manifest_hashes: BTreeMap::new(),
            google_drive: GoogleDriveSettings::default(),
            auction_region: default_auction_region(),
            auction_favorites: Vec::new(),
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


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortableVaultSettings {
    pub schema_version: u32,
    pub updated_utc: DateTime<Utc>,
    pub updated_by_machine: String,
    pub main_account_key: Option<String>,
    #[serde(default)]
    pub main_character_per_account: BTreeMap<String, MainCharacterRef>,
    #[serde(default)]
    pub backup_scope: BackupScope,
    #[serde(default)]
    pub addons_sync_mode: AddOnsSyncMode,
    #[serde(default)]
    pub default_config_restore_mode: ConfigWtfRestoreMode,
    #[serde(default = "default_true")]
    pub auto_sync_enabled: bool,
    #[serde(default = "default_true")]
    pub auto_sync_require_confirmation: bool,
    #[serde(default)]
    pub sync_interval_minutes: u64,
    #[serde(default = "default_true")]
    pub auto_update_enabled: bool,
    #[serde(default)]
    pub rollback_retention: usize,
    #[serde(default)]
    pub account_nicknames: BTreeMap<String, String>,
    #[serde(default = "default_auction_region")]
    pub auction_region: String,
    #[serde(default)]
    pub auction_favorites: Vec<String>,
}

impl AppConfig {
    pub fn to_portable_settings(&self) -> PortableVaultSettings {
        PortableVaultSettings {
            schema_version: 1,
            updated_utc: self.settings_updated_utc.unwrap_or_else(Utc::now),
            updated_by_machine: self.machine_name.clone(),
            main_account_key: self.main_account_key.clone(),
            main_character_per_account: self.main_character_per_account.clone(),
            backup_scope: self.backup_scope.clone(),
            addons_sync_mode: self.addons_sync_mode,
            default_config_restore_mode: self.default_config_restore_mode,
            auto_sync_enabled: self.auto_sync_enabled,
            auto_sync_require_confirmation: self.auto_sync_require_confirmation,
            sync_interval_minutes: self.sync_interval_minutes,
            auto_update_enabled: self.auto_update_enabled,
            rollback_retention: self.rollback_retention,
            account_nicknames: self.account_nicknames.clone(),
            auction_region: self.auction_region.clone(),
            auction_favorites: self.auction_favorites.clone(),
        }
    }

    /// Merges remote portable settings if remote.updated_utc is newer than local settings_updated_utc.
    /// Never touches machine-local paths (wow_root, machine_id, machine_name, local_vault_dir, credentials).
    pub fn apply_portable_settings(&mut self, remote: &PortableVaultSettings) -> bool {
        if let Some(local_ts) = self.settings_updated_utc {
            if remote.updated_utc <= local_ts {
                return false;
            }
        }
        self.main_account_key = remote.main_account_key.clone();
        self.main_character_per_account = remote.main_character_per_account.clone();
        self.backup_scope = remote.backup_scope.clone();
        self.addons_sync_mode = remote.addons_sync_mode;
        self.default_config_restore_mode = remote.default_config_restore_mode;
        self.auto_sync_enabled = remote.auto_sync_enabled;
        self.auto_sync_require_confirmation = remote.auto_sync_require_confirmation;
        if remote.sync_interval_minutes >= 5 {
            self.sync_interval_minutes = remote.sync_interval_minutes;
        }
        self.auto_update_enabled = remote.auto_update_enabled;
        if remote.rollback_retention > 0 {
            self.rollback_retention = remote.rollback_retention;
        }
        self.account_nicknames = remote.account_nicknames.clone();
        if !remote.auction_region.is_empty() {
            self.auction_region = remote.auction_region.clone();
        }
        self.auction_favorites = remote.auction_favorites.clone();
        self.settings_updated_utc = Some(remote.updated_utc);
        true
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
        cfg.auction_region = "us".into();
        cfg.auction_favorites = vec!["item:65891".into(), "pet:39".into()];
        let portable = cfg.to_portable_settings();
        let mut pc2 = AppConfig::default();
        assert!(pc2.apply_portable_settings(&portable));
        assert_eq!(pc2.auction_region, "us");
        assert_eq!(pc2.auction_favorites, vec!["item:65891".to_string(), "pet:39".to_string()]);

        assert_eq!(
            reloaded
                .main_character_per_account
                .get("_retail_::123#1")
                .map(|m| m.character_name.as_str()),
            Some("Kayle")
        );
    }
}
