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

export interface CharacterCleanupResult {
  deleted_count: number;
  skipped_protected: number;
  removed_empty_realms: number;
  bytes_freed: number;
  rollback_snapshot_id: string;
  rollback_dir: string;
  deleted_keys: string[];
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
  auction_region?: string;
  auction_favorites?: string[];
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
  app_version: string;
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

export type BackupMode = "settings_only" | "settings_and_addons";

export interface BackupOptions {
  mode: BackupMode;
  force_overwrite: boolean;
  clean_replace: boolean;
  prune_other_accounts: string[];
}

export interface CloudAccountSummary {
  account_key: string;
  flavor: string;
  account_id: string;
  nickname: string | null;
  source_machine_name: string;
  last_updated_utc: string;
  saved_vars_count: number;
  total_uncompressed_bytes: number;
  addon_count: number;
  exists_locally: boolean;
}

export interface BackupConflictInfo {
  state: SyncState;
  cloud_hash: string;
  cloud_source_machine: string;
  cloud_timestamp_utc: string;
  cloud_saved_vars_count: number;
  cloud_bytes: number;
}

export interface BackupPreview {
  flavor: string;
  account_id: string;
  conflict: BackupConflictInfo | null;
  guard_alert: GuardAlert | null;
  current_cloud_account: CloudAccountSummary | null;
  other_cloud_accounts: CloudAccountSummary[];
  default_include_addons: boolean;
  local_addons_count: number;
  local_addons_bytes: number;
}

export interface CloudDeleteResult {
  deleted_account_key: string;
  pruned_blobs: number;
}

export interface BackupResult {
  manifest_path: string;
  manifest_hash: string;
  uploaded_blobs: number;
  deduplicated_blobs: number;
  total_files: number;
  total_uncompressed_bytes: number;
  pruned_blobs?: number;
  pruned_manifests?: number;
  pruned_accounts?: number;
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


export interface MythicPlusRankBucket {
  world: number;
  region: number;
  realm: number;
}

export interface MythicPlusRanks {
  overall: MythicPlusRankBucket | null;
  class_rank: MythicPlusRankBucket | null;
  tank: MythicPlusRankBucket | null;
  healer: MythicPlusRankBucket | null;
  dps: MythicPlusRankBucket | null;
}

export interface MythicPlusRun {
  dungeon: string;
  short_name: string;
  mythic_level: number;
  completed_at: string | null;
  clear_time_ms: number;
  par_time_ms: number;
  num_keystone_upgrades: number;
  score: number;
  icon_url: string | null;
  url: string | null;
}

export interface SeasonScore {
  slug: string;
  label: string;
  score: number;
  color: string;
  tank: number;
  healer: number;
  dps: number;
}

export interface RaidProgress {
  slug: string;
  name: string;
  summary: string;
  total_bosses: number;
  normal_killed: number;
  heroic_killed: number;
  mythic_killed: number;
}

export interface ExpansionHistory {
  expansion_id: number;
  expansion_name: string;
  mp_seasons: SeasonScore[];
  raids: RaidProgress[];
}

export interface GearSlot {
  slot: string;
  item_id: number;
  name: string;
  item_level: number;
  item_quality: number;
  icon: string | null;
  transmog_item_id: number | null;
  modified_appearance_id: number | null;
  inventory_type: string | null;
  enchants: string[];
  gems: string[];
}

export interface RareMount {
  mount_id: number;
  name: string;
  rarity_percent: number;
  render_url: string | null;
}

export interface RareTitle {
  title_id: number;
  name: string;
  rarity_percent: number;
  tier: string;
  category: string;
}

export interface Character3DConfig {
  chr_model_id: number;
  race_id: number;
  gender_id: number;
  class_id: number;
  items: [number, number][];
  render_main_raw_url: string | null;
  render_bg_url: string | null;
  avatar_url: string | null;
  armory_url: string;
  source: string;
}

export interface ArmoryProfile {
  region: string;
  realm: string;
  realm_slug: string;
  name: string;
  level: number | null;
  race: string;
  race_id: number | null;
  class_name: string;
  class_id: number | null;
  active_spec: string;
  active_role: string;
  faction: string;
  gender: string;
  gender_id: number | null;
  guild_name: string | null;
  guild_realm: string | null;
  item_level_equipped: number | null;
  item_level_total: number | null;
  achievement_points: number | null;
  avatar_url: string | null;
  main_render_url: string | null;
  render_bg_url: string | null;
  armory_url: string;
  raiderio_url: string;
  wowhead_dressing_room_url: string;
  last_crawled_at: string | null;
  current_mp_score: number;
  current_mp_color: string;
  mp_ranks: MythicPlusRanks | null;
  mp_best_runs: MythicPlusRun[];
  expansion_history: ExpansionHistory[];
  gear: GearSlot[];
  mounts_collected: number | null;
  rarest_mounts: RareMount[];
  titles_count: number | null;
  current_title: string | null;
  rarest_titles: RareTitle[];
  companion_enriched: boolean;
  model_3d: Character3DConfig | null;
}

export interface RealmInfo {
  name: string;
  slug: string;
  region: string;
  popular: boolean;
}

export type NameAvailability = "taken" | "likely_available" | "error";

export interface NameCheckResult {
  region: string;
  realm_name: string;
  realm_slug: string;
  name: string;
  status: NameAvailability;
  source: string;
  character_class: string | null;
  character_race: string | null;
  character_level: number | null;
  guild: string | null;
  armory_url: string;
  raiderio_url: string;
  latency_ms: number;
  error_message: string | null;
}

export type AuctionRegion = "eu" | "us";

export interface AhSubCategory {
  subclass_id: number;
  name: string;
  sort_order: number;
}

export interface AhCategory {
  class_id: number;
  name: string;
  subcategories: AhSubCategory[];
}

export interface PriceDepthTier {
  unit_price: number;
  quantity: number;
}

export interface RealmPriceEntry {
  connected_realm_id: number;
  realm_name: string;
  realm_names: string[];
  min_buyout: number;
  quantity: number;
  auction_count: number;
  diff_vs_median_pct: number;
  last_modified_unix: number;
}

export interface ItemAuctionSummary {
  key: string;
  item_id: number;
  pet_species_id: number | null;
  name: string;
  class_id: number;
  subclass_id: number;
  quality: number;
  ilvl: number;
  req_level: number;
  expansion: number;
  crafting_quality: number;
  icon: string | null;
  is_commodity: boolean;
  is_favorite: boolean;
  min_price: number | null;
  max_realm_price: number | null;
  median_price: number | null;
  total_quantity: number;
  realm_count: number;
  cheapest_realm: string | null;
  priciest_realm: string | null;
  spread_copper: number;
  spread_pct: number;
}

export interface ItemAuctionDetails {
  summary: ItemAuctionSummary;
  region: AuctionRegion;
  snapshot_unix: number | null;
  realms: RealmPriceEntry[];
  commodity_tiers: PriceDepthTier[];
  wowhead_url: string;
}

export interface AuctionSearchQuery {
  region: AuctionRegion;
  query: string;
  category_id: number | null;
  subclass_id: number | null;
  min_quality: number | null;
  max_quality: number | null;
  min_price_gold: number | null;
  max_price_gold: number | null;
  only_in_stock: boolean;
  favorites_only: boolean;
  sort_by: "price_asc" | "price_desc" | "qty_desc" | "name_asc" | "spread_desc";
  page: number;
  page_size: number;
}

export interface AuctionSearchResponse {
  items: ItemAuctionSummary[];
  total_matched: number;
  page: number;
  page_size: number;
  total_pages: number;
  elapsed_ms: number;
  region: AuctionRegion;
  snapshot_unix: number | null;
  has_market_data: boolean;
}

export interface AuctionSyncProgress {
  region: AuctionRegion;
  phase: string;
  done: number;
  total: number;
  percent: number;
  message: string;
}

export interface WowTokenPrices {
  eu_gold: number | null;
  eu_updated_utc: string | null;
  us_gold: number | null;
  us_updated_utc: string | null;
  fetched_at_unix: number;
}

export interface BlizzardApiStatus {
  configured: boolean;
  client_id_preview: string | null;
}

export interface AuctionStatus {
  region: AuctionRegion;
  blizzard_api: BlizzardApiStatus;
  catalog_loaded: boolean;
  catalog_build: string | null;
  catalog_item_count: number;
  catalog_pet_count: number;
  categories: AhCategory[];
  eu_snapshot_unix: number | null;
  eu_realm_count: number;
  eu_indexed_items: number;
  us_snapshot_unix: number | null;
  us_realm_count: number;
  us_indexed_items: number;
  syncing: boolean;
  next_refresh_hint_minutes: number;
  wow_token: WowTokenPrices | null;
}
