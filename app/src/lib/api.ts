import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import type {
  AccountSummary,
  AddOnsScanResult,
  AppBootstrapState,
  AppConfig,
  AuthStatus,
  BackupOptions,
  BackupPreview,
  BackupResult,
  CloudAccountSummary,
  CloudDeleteResult,
  CharCloneResult,
  CharacterCleanupResult,
  GhostCleanupResult,
  ClearScope,
  ClearSettingsResult,
  DetectedWowInstallation,
  LuaInspectionResult,
  PopoutPayload,
  RestoreOptions,
  RollbackReceipt,
  SyncDiff,
  ChangelogRelease,
  UpdateInfo,
  ArmoryProfile,
  RealmInfo,
  NameCheckResult,
  AuctionRegion,
  AuctionStatus,
  BlizzardApiStatus,
  AuctionSearchQuery,
  AuctionSearchResponse,
  ItemAuctionDetails,
} from "./types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const DEMO_BOOTSTRAP: AppBootstrapState = {
  app_version: "0.3.7",
  config: {
    machine_id: "demo-pc-1",
    machine_name: "DESKTOP-MAIN",
    wow_root: "C:\\Program Files (x86)\\World of Warcraft",
    onboarding_completed: false,
    active_cloud_provider: "mega",
    local_vault_dir: null,
    main_account_key: "_retail_::12345678#1",
    backup_scope: {
      addon_settings: true,
      addons_files: true,
      wow_settings: true,
      keybinds_and_macros: true,
      character_stats_and_data: true,
    },
    auto_install_addon: true,
    main_character_per_account: {},
    applied_template_characters: {},
    account_sync_states: {},
    addons_sync_mode: "hybrid",
    default_config_restore_mode: "portable_only",
    auto_sync_enabled: true,
    auto_sync_require_confirmation: true,
    auto_update_enabled: true,
    sync_interval_minutes: 15,
    auto_start_enabled: true,
    quiet_popouts: true,
    e2ee_enabled: false,
    rollback_retention: 5,
    account_nicknames: { "_retail_::12345678#1": "Main EU Account" },
    base_manifest_hashes: {},
    google_drive: {
      client_id: "",
      client_secret: null,
      use_app_data_folder: false,
    },
  },
  detected_wow_roots: ["C:\\Program Files (x86)\\World of Warcraft"],
  detected_installations: [
    {
      path: "C:\\Program Files (x86)\\World of Warcraft",
      source: "registry",
      flavors: [
        {
          id: "_retail_",
          display_name: "Retail (Midnight)",
          path: "C:\\Program Files (x86)\\World of Warcraft\\_retail_",
          account_count: 1,
        },
      ],
      total_accounts: 1,
      companion_addon_installed: true,
    },
  ],
  flavors: [
    {
      id: "_retail_",
      display_name: "Retail (Midnight)",
      path: "C:\\Program Files (x86)\\World of Warcraft\\_retail_",
      account_count: 1,
    },
  ],
  running_wow_process: null,
  cloud_auth: { connected: false, account_email: null, account_name: null },
  mega_auth: { connected: false, account_email: null, account_name: null },
  google_auth: { connected: false, account_email: null, account_name: null },
  cloud_quota: {
    used_bytes: 44_040_192,
    total_bytes: 16_106_127_360,
  },
  e2ee_unlocked: false,
};

const DEMO_ACCOUNTS: AccountSummary[] = [
  {
    flavor: "_retail_",
    account_id: "12345678#1",
    nickname: "Main EU Account",
    path: "C:\\Program Files (x86)\\World of Warcraft\\_retail_\\WTF\\Account\\12345678#1",
    characters: [
      {
        name: "Kayle",
        realm: "Silvermoon",
        class_file: "PALADIN",
        level: 80,
        spec_name: "Retribution",
        faction: "Alliance",
        money_copper: 1245890000,
        ilvl_equipped: 638.5,
        ilvl_overall: 640.0,
        guild_name: null,
        zone_name: "Dornogal",
        last_seen_utc: Math.floor(Date.now() / 1000) - 3600,
        saved_vars_count: 14,
        total_bytes: 482_300,
        folder_bytes: 510_000,
        last_modified_utc: new Date().toISOString(),
        seen_by_addon: true,
        days_inactive: 0,
      },
    ],
    account_saved_vars: [
      { name: "ElvUI.lua", rel_path: "SavedVariables/ElvUI.lua", bytes: 1_840_210, modified_utc: new Date().toISOString() },
    ],
    total_saved_vars_count: 15,
    total_bytes: 2_322_510,
    total_money_copper: 1245890000,
    companion_integrity: {
      populated: true,
      addon_version: "0.1.0",
      last_saved_utc: Math.floor(Date.now() / 1000) - 1800,
      client_build: "71423",
      interface_version: 120107,
    },
  },
];

export async function getAppState(): Promise<AppBootstrapState> {
  if (!isTauriRuntime()) return structuredClone(DEMO_BOOTSTRAP);
  return invoke("get_app_state");
}

export async function detectWowInstallations(): Promise<DetectedWowInstallation[]> {
  if (!isTauriRuntime()) return structuredClone(DEMO_BOOTSTRAP.detected_installations);
  return invoke("detect_wow_installations");
}

export async function installCompanionAddon(wowRoot: string, flavor: string): Promise<string> {
  if (!isTauriRuntime()) return wowRoot + "\\" + flavor + "\\Interface\\AddOns\\WTFVault";
  return invoke("install_companion_addon", { wowRoot, flavor });
}

export async function pickFolder(title: string): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openDialog({ directory: true, multiple: false, title });
  return typeof selected === "string" ? selected : null;
}

export async function openExternalUrl(url: string): Promise<void> {
  if (!isTauriRuntime()) {
    window.open(url, "_blank", "noopener,noreferrer");
    return;
  }
  return invoke("open_external_url", { url });
}

export async function updateSettings(patch: Record<string, unknown>): Promise<AppConfig> {
  if (!isTauriRuntime()) {
    Object.assign(DEMO_BOOTSTRAP.config, patch);
    return structuredClone(DEMO_BOOTSTRAP.config);
  }
  return invoke("update_settings", { patch });
}

export async function discoverAllAccounts(): Promise<AccountSummary[]> {
  if (!isTauriRuntime()) return structuredClone(DEMO_ACCOUNTS);
  return invoke("discover_all_accounts");
}

export async function renameAccount(
  flavor: string,
  accountId: string,
  nickname: string
): Promise<AppConfig> {
  if (!isTauriRuntime()) {
    DEMO_BOOTSTRAP.config.account_nicknames[flavor + "::" + accountId] = nickname;
    DEMO_ACCOUNTS[0].nickname = nickname || null;
    return structuredClone(DEMO_BOOTSTRAP.config);
  }
  return invoke("rename_account", { flavor, accountId, nickname });
}

export async function scanFlavorAddons(flavor: string): Promise<AddOnsScanResult> {
  if (!isTauriRuntime()) return { addons: [], custom_media_paths: [] };
  return invoke("scan_flavor_addons", { flavor });
}

export async function inspectSavedVariables(
  flavor: string,
  accountId: string,
  relPath: string
): Promise<LuaInspectionResult> {
  return invoke("inspect_saved_variables", { flavor, accountId, relPath });
}

export async function clearAddonSettings(
  flavor: string,
  accountId: string,
  relPath: string,
  scope: ClearScope
): Promise<ClearSettingsResult> {
  return invoke("clear_addon_settings_cmd", { flavor, accountId, relPath, scope });
}

export async function compareWithCloud(flavor: string, accountId: string): Promise<SyncDiff> {
  return invoke("compare_with_cloud", { flavor, accountId });
}

export async function getBackupPreview(
  flavor: string,
  accountId: string
): Promise<BackupPreview> {
  return invoke("get_backup_preview_cmd", { flavor, accountId });
}

export async function listCloudAccounts(): Promise<CloudAccountSummary[]> {
  if (!isTauriRuntime()) return [];
  return invoke("list_cloud_accounts_cmd");
}

export async function deleteCloudAccount(
  flavor: string,
  accountId: string
): Promise<CloudDeleteResult> {
  return invoke("delete_cloud_account_cmd", { flavor, accountId });
}

export async function runBackup(
  flavor: string,
  accountId: string,
  options: BackupOptions
): Promise<BackupResult> {
  return invoke("run_backup", { flavor, accountId, options });
}

export async function runRestore(
  flavor: string,
  accountId: string,
  manifestPath: string | null,
  options: RestoreOptions,
  queueIfWowRunning: boolean
): Promise<RollbackReceipt | null> {
  return invoke("run_restore", {
    flavor,
    accountId,
    manifestPath,
    options,
    queueIfWowRunning,
  });
}

export async function listRollbacks(): Promise<RollbackReceipt[]> {
  if (!isTauriRuntime()) return [];
  return invoke("list_rollbacks_cmd");
}

export async function undoRollback(rollbackId: string): Promise<RollbackReceipt> {
  return invoke("undo_rollback_cmd", { rollbackId });
}

export async function googleDriveLogin(): Promise<AuthStatus> {
  return invoke("google_drive_login");
}

export async function googleDriveLogout(): Promise<void> {
  return invoke("google_drive_logout");
}

export async function setE2eePassphrase(passphrase: string | null): Promise<boolean> {
  if (!isTauriRuntime()) return Boolean(passphrase);
  return invoke("set_e2ee_passphrase", { passphrase });
}

export async function dismissPopout(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("dismiss_popout");
}

export async function triggerPopout(payload: PopoutPayload): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("trigger_popout", { payload });
}

export async function megaLogin(
  email: string,
  password: string,
  mfaCode?: string | null
): Promise<AuthStatus> {
  return invoke("mega_login", { email, password, mfaCode: mfaCode || null });
}

export async function megaLogout(): Promise<void> {
  return invoke("mega_logout");
}

export async function setActiveCloudProvider(provider: "mega" | "google_drive" | "local"): Promise<AppConfig> {
  return invoke("set_active_cloud_provider", { provider });
}

export async function setMainAccount(key: string | null): Promise<AppConfig> {
  return invoke("set_main_account", { key });
}

export async function setMainCharacterTemplate(
  flavor: string,
  accountId: string,
  realm: string,
  characterName: string,
  autoApply: boolean
): Promise<AppConfig> {
  return invoke("set_main_character_template", {
    flavor,
    accountId,
    realm,
    characterName,
    autoApply,
  });
}

export async function copyCharacterSettings(
  flavor: string,
  accountId: string,
  sourceRealm: string,
  sourceChar: string,
  targetRealm: string,
  targetChar: string
): Promise<CharCloneResult> {
  return invoke("copy_character_settings_cmd", {
    flavor,
    accountId,
    sourceRealm,
    sourceChar,
    targetRealm,
    targetChar,
  });
}

export async function deleteGhostCharacters(
  flavor: string,
  accountId: string,
  targets: { realm: string; name: string }[]
): Promise<GhostCleanupResult> {
  return invoke("delete_ghost_characters_cmd", { flavor, accountId, targets });
}

export async function checkForUpdate(): Promise<UpdateInfo> {
  if (!isTauriRuntime()) {
    return {
      current_version: "0.3.0",
      latest_version: "0.3.0",
      update_available: false,
      release_url: "https://github.com/Kybertop/WTFVault/releases/latest",
      release_notes: "",
      exe_download_url: null,
      checksums_url: null,
      exe_size_bytes: null,
    };
  }
  return invoke<UpdateInfo>("check_for_update");
}

export async function installUpdateAndRelaunch(info?: UpdateInfo): Promise<string> {
  if (!isTauriRuntime()) return "Demo mode";
  return invoke<string>("install_update_and_relaunch", { info: info ?? null });
}

export async function getChangelog(): Promise<ChangelogRelease[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ChangelogRelease[]>("get_changelog");
}

export async function syncCloudSettings(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("sync_cloud_settings");
}


export function toRealmSlug(realm: string): string {
  return realm
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/['’`]/g, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
}

export function buildBlizzardArmoryUrl(region: string, realm: string, name: string): string {
  const r = region.toLowerCase() === "us" ? "us" : "eu";
  const locale = r === "us" ? "en-us" : "en-gb";
  return `https://worldofwarcraft.blizzard.com/${locale}/character/${r}/${toRealmSlug(realm)}/${encodeURIComponent(name.toLowerCase())}`;
}

export function buildRaiderIoUrl(region: string, realm: string, name: string): string {
  const r = region.toLowerCase() === "us" ? "us" : "eu";
  return `https://raider.io/characters/${r}/${toRealmSlug(realm)}/${encodeURIComponent(name)}`;
}

export async function getArmoryProfile(
  region: string,
  realm: string,
  name: string,
  forceRefresh = false
): Promise<ArmoryProfile> {
  return invoke<ArmoryProfile>("get_armory_profile", {
    region,
    realm,
    name,
    forceRefresh,
  });
}

export async function listWowRealms(region: string): Promise<RealmInfo[]> {
  if (!isTauriRuntime()) return [];
  return invoke<RealmInfo[]>("list_wow_realms", { region });
}

export async function checkCharacterNameRealms(
  region: string,
  name: string,
  realms: RealmInfo[]
): Promise<NameCheckResult[]> {
  return invoke<NameCheckResult[]>("check_character_name_realms_cmd", {
    region,
    name,
    realms,
  });
}

export async function getAuctionStatus(region: AuctionRegion): Promise<AuctionStatus> {
  return invoke<AuctionStatus>("get_auction_status", { region });
}

export async function saveBlizzardApiCredentials(
  clientId: string,
  clientSecret: string,
): Promise<BlizzardApiStatus> {
  return invoke<BlizzardApiStatus>("save_blizzard_api_credentials", {
    clientId,
    clientSecret,
  });
}

export async function clearBlizzardApiCredentials(): Promise<BlizzardApiStatus> {
  return invoke<BlizzardApiStatus>("clear_blizzard_api_credentials");
}

export async function syncAuctionRegion(
  region: AuctionRegion,
  force = false,
): Promise<AuctionStatus> {
  return invoke<AuctionStatus>("sync_auction_region", { region, force });
}

export async function searchAuctionItems(
  query: AuctionSearchQuery,
): Promise<AuctionSearchResponse> {
  return invoke<AuctionSearchResponse>("search_auction_items", { query });
}

export async function getAuctionItemDetails(
  region: AuctionRegion,
  key: string,
): Promise<ItemAuctionDetails> {
  return invoke<ItemAuctionDetails>("get_auction_item_details", { region, key });
}

export async function toggleAuctionFavorite(key: string): Promise<string[]> {
  return invoke<string[]>("toggle_auction_favorite", { key });
}

export async function cleanupCharacters(
  flavor: string,
  accountId: string,
  targets: Array<{ realm: string; name: string }>
): Promise<CharacterCleanupResult> {
  return invoke("cleanup_characters_cmd", { flavor, accountId, targets });
}
