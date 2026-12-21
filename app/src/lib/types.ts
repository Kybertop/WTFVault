export type CloudProviderKind = "mega" | "google_drive" | "local";
export type AddOnsSyncMode = "hybrid" | "full_mirror";
export type ConfigWtfRestoreMode = "portable_only" | "full_exact";
export type SyncState = "no_cloud_snapshot" | "in_sync" | "local_ahead" | "cloud_ahead" | "conflict";

export interface BackupScope {
  addon_settings: boolean;
  addons_files: boolean;
  wow_settings: boolean;
  keybinds_and_macros: boolean;
  character_stats_and_data: boolean;
}

export interface AccountSyncState {
  last_synced_utc: string;
  last_snapshot_id: string;
  last_snapshot_hash: string;
  last_total_bytes: number;
  last_file_count: number;
  provider: string;
}

export interface SyncProgress {
  account_key: string;
  operation: string;
  phase: string;
  percent: number;
  completed_bytes: number;
  total_bytes: number;
  completed_items: number;
  total_items: number;
  speed_bytes_per_sec: number;
  eta_seconds: number | null;
  message: string;
}

export interface GhostCleanupResult {
  deleted_count: number;
  bytes_freed: number;
  rollback_dir: string;
}

export interface MainCharacterRef {
  realm: string;
  character_name: string;
  auto_apply_to_new_chars: boolean;
}

export interface CharCloneResult {
  source: string;
  target: string;
  copied_files: number;
  updated_profile_addons: string[];
  rollback_dir: string;
}

export interface GoogleDriveSettings {
  client_id: string;
  client_secret: string | null;
  use_app_data_folder: boolean;
}

export interface AppConfig {
  machine_id: string;
  machine_name: string;
  wow_root: string | null;
  onboarding_completed: boolean;
  active_cloud_provider: CloudProviderKind;
  local_vault_dir: string | null;
  main_account_key: string | null;
  backup_scope: BackupScope;
  auto_install_addon: boolean;
  main_character_per_account: Record<string, MainCharacterRef>;
  applied_template_characters: Record<string, string[]>;
  account_sync_states: Record<string, AccountSyncState>;
  addons_sync_mode: AddOnsSyncMode;
  default_config_restore_mode: ConfigWtfRestoreMode;
  auto_sync_enabled: boolean;
  auto_sync_require_confirmation: boolean;
  auto_update_enabled: boolean;
  sync_interval_minutes: number;
  auto_start_enabled: boolean;
  quiet_popouts: boolean;
  e2ee_enabled: boolean;
  rollback_retention: number;
  account_nicknames: Record<string, string>;
  settings_updated_utc?: string | null;
  base_manifest_hashes: Record<string, string>;
  google_drive: GoogleDriveSettings;
}

export interface FlavorInfo {
  id: string;
  display_name: string;
  path: string;
  account_count: number;
}

export interface DetectedWowInstallation {
  path: string;
  source: string;
  flavors: FlavorInfo[];
  total_accounts: number;
  companion_addon_installed: boolean;
}

export interface AuthStatus {
  connected: boolean;
  account_email: string | null;
  account_name: string | null;
}

export interface StorageQuota {
  used_bytes: number;
  total_bytes: number | null;
}

export interface AppBootstrapState {
  config: AppConfig;
  detected_wow_roots: string[];
  detected_installations: DetectedWowInstallation[];
  flavors: FlavorInfo[];
  running_wow_process: string | null;
  cloud_auth: AuthStatus;
  mega_auth: AuthStatus;
  google_auth: AuthStatus;
  cloud_quota: StorageQuota | null;
  e2ee_unlocked: boolean;
}

export interface CompanionIntegrity {
  populated: boolean;
  addon_version: string | null;
  last_saved_utc: number | null;
  client_build: string | null;
  interface_version: number | null;
}

export interface SavedVarFileInfo {
  name: string;
  rel_path: string;
  bytes: number;
  modified_utc: string | null;
}

export interface CharacterSummary {
  name: string;
  realm: string;
  class_file: string | null;
  level: number | null;
  spec_name: string | null;
  faction: string | null;
  money_copper: number | null;
  ilvl_equipped: number | null;
  ilvl_overall: number | null;
  guild_name: string | null;
  zone_name: string | null;
  last_seen_utc: number | null;
  saved_vars_count: number;
  total_bytes: number;
  folder_bytes: number;
  last_modified_utc: string | null;
  seen_by_addon: boolean;
  days_inactive: number | null;
}

export interface AccountSummary {
  flavor: string;
  account_id: string;
  nickname: string | null;
  path: string;
  characters: CharacterSummary[];
  account_saved_vars: SavedVarFileInfo[];
  total_saved_vars_count: number;
  total_bytes: number;
  total_money_copper: number;
  companion_integrity: CompanionIntegrity | null;
}

export interface AddOnInfo {
  folder_name: string;
  title: string;
  version: string | null;
  author: string | null;
  interface: string | null;
  curse_project_id: string | null;
  wago_id: string | null;
  saved_variables: string[];
  saved_variables_per_character: string[];
  classification: "public" | "custom";
  total_bytes: number;
}

export interface AddOnsScanResult {
  addons: AddOnInfo[];
  custom_media_paths: string[];
}

export interface LuaTreeNode {
  key: string;
  path: string[];
  kind: string;
  preview: string;
  child_count: number;
  approx_bytes: number;
  children: LuaTreeNode[];
}

export interface DetectedProfileInfo {
  root_var: string;
  framework: string;
  profile_names: string[];
  character_mappings: Record<string, string>;
  namespaces: string[];
}

export interface LuaInspectionResult {
  file_path: string;
  file_bytes: number;
  roots: LuaTreeNode[];
  profiles: DetectedProfileInfo[];
}

export type ClearScope =
  | { mode: "whole_file" }
  | { mode: "root_variable"; root_var: string }
  | { mode: "profile"; root_var: string; profile_name: string };

export interface ClearSettingsResult {
  target_file: string;
  backup_path: string;
  action: string;
}

export interface GuardAlert {
  guard_id: string;
  title: string;
  reasons: string[];
  local_sv_count: number;
  cloud_sv_count: number;
  local_bytes: number;
  cloud_bytes: number;
}

export interface SyncDiff {
  state: SyncState;
  flavor: string;
  account_id: string;
  local_hash: string;
  cloud_hash: string | null;
  base_hash: string | null;
  local_timestamp_utc: string;
  cloud_timestamp_utc: string | null;
  cloud_source_machine: string | null;
  local_saved_vars_count: number;
  cloud_saved_vars_count: number | null;
  local_bytes: number;
  cloud_bytes: number | null;
  added_files: string[];
  modified_files: string[];
  removed_files: string[];
  changed_addons: string[];
  guard_alert: GuardAlert | null;
}

export interface BackupResult {
  manifest_path: string;
  manifest_hash: string;
  uploaded_blobs: number;
  deduplicated_blobs: number;
  total_files: number;
  total_uncompressed_bytes: number;
}

export interface RestoreOptions {
  config_wtf_mode: ConfigWtfRestoreMode;
  override_blizzard_server_sync: boolean;
  restore_addons: boolean;
  rollback_retention: number;
  force_while_wow_running?: boolean;
}

export interface RollbackReceipt {
  rollback_id: string;
  created_utc: string;
  flavor: string;
  account_id: string;
  source_manifest_hash: string;
  target_flavor_root: string;
  backup_dir: string;
  restored_files: string[];
  backed_up_files: string[];
  skipped_locked_files?: string[];
}

export interface PopoutPayload {
  severity: "success" | "warning" | "danger" | "error";
  title: string;
  message: string;
  account_id: string | null;
}

export interface SyncConfirmationPayload {
  flavor: string;
  account_id: string;
  state: string;
  summary: string;
}

export interface UpdateInfo {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  release_url: string;
  release_notes: string;
  exe_download_url: string | null;
  checksums_url: string | null;
  exe_size_bytes: number | null;
}

export interface UpdateProgress {
  phase: string;
  percent: number;
  downloaded_bytes: number;
  total_bytes: number;
  message: string;
}

export interface ChangelogRelease {
  tag_name: string;
  version: string;
  name: string;
  published_at: string;
  html_url: string;
  body: string;
}
