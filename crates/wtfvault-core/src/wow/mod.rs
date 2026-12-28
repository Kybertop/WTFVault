pub mod addons;
pub mod char_clone;
pub mod config_wtf;
pub mod discovery;
pub mod launcher;
#[cfg(windows)]
pub mod window_size;
pub mod template;
pub mod transfer;

pub use addons::{scan_addons_dir, AddOnClassification, AddOnInfo, AddOnsScanResult};
pub use char_clone::{clone_profile_keys_in_lua, copy_character_settings, delete_ghost_characters, CharCloneResult, GhostCleanupResult};
pub use config_wtf::{
    is_hardware_cvar, merge_portable_config_wtf, parse_config_wtf, serialize_config_wtf,
    set_sync_cvars_disabled, split_config_wtf, ConfigWtfData, SplitConfigWtf,
    BLIZZARD_SYNC_CVARS,
};
pub use discovery::{
    detect_wow_install_roots, discover_accounts, discover_flavors, discover_wow_installations,
    is_companion_addon_installed, is_excluded_wtf_file, AccountSummary, CharacterSummary,
    CompanionIntegrity, DetectedWowInstallation, FlavorInfo, SavedVarFileInfo, KNOWN_FLAVORS,
};
