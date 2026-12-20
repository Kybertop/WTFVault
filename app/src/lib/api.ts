import { invoke } from "@tauri-apps/api/core";
import type {
  AccountSummary,
  AddOnsScanResult,
  AppBootstrapState,
  AppConfig,
  AuthStatus,
  BackupResult,
  ClearScope,
  ClearSettingsResult,
  LuaInspectionResult,
  PopoutPayload,
  RestoreOptions,
  RollbackReceipt,
  SyncDiff,
} from "./types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const DEMO_BOOTSTRAP: AppBootstrapState = {
  config: {
    machine_id: "demo-pc-1",
    machine_name: "DESKTOP-MAIN",
    wow_root: "C:\\Program Files (x86)\\World of Warcraft",
    addons_sync_mode: "hybrid",
    default_config_restore_mode: "portable_only",
    auto_sync_enabled: true,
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
  flavors: [
    {
      id: "_retail_",
      display_name: "Retail (Midnight)",
      path: "C:\\Program Files (x86)\\World of Warcraft\\_retail_",
      account_count: 1,
    },
  ],
  running_wow_process: null,
  cloud_auth: {
    connected: false,
    account_email: null,
    account_name: null,
  },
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
        last_seen_utc: Math.floor(Date.now() / 1000) - 3600,
        saved_vars_count: 14,
        total_bytes: 482_300,
      },
      {
        name: "Miko",
        realm: "Silvermoon",
        class_file: "MAGE",
        level: 80,
        spec_name: "Frost",
        faction: "Alliance",
        last_seen_utc: Math.floor(Date.now() / 1000) - 86400,
        saved_vars_count: 11,
        total_bytes: 295_100,
      },
    ],
    account_saved_vars: [
      { name: "ElvUI.lua", rel_path: "SavedVariables/ElvUI.lua", bytes: 1_840_210, modified_utc: new Date().toISOString() },
      { name: "Details.lua", rel_path: "SavedVariables/Details.lua", bytes: 4_120_800, modified_utc: new Date().toISOString() },
      { name: "Mounto.lua", rel_path: "SavedVariables/Mounto.lua", bytes: 128_400, modified_utc: new Date().toISOString() },
      { name: "WTFVault.lua", rel_path: "SavedVariables/WTFVault.lua", bytes: 42_180, modified_utc: new Date().toISOString() },
    ],
    total_saved_vars_count: 29,
    total_bytes: 6_908_990,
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
  if (!isTauriRuntime()) {
    return {
      addons: [
        {
          folder_name: "ElvUI",
          title: "ElvUI",
          version: "14.02",
          author: "Tukui",
          interface: "120107",
          curse_project_id: "334372",
          wago_id: null,
          saved_variables: ["ElvDB", "ElvPrivateDB"],
          saved_variables_per_character: ["ElvCharacterDB"],
          classification: "public",
          total_bytes: 18_240_000,
        },
        {
          folder_name: "Mounto",
          title: "Mounto",
          version: "4.11.3",
          author: "Kybertop",
          interface: "120107",
          curse_project_id: null,
          wago_id: null,
          saved_variables: ["MountoDB"],
          saved_variables_per_character: ["MountoCharDB"],
          classification: "custom",
          total_bytes: 1_450_000,
        },
        {
          folder_name: "WTFVault",
          title: "WTFVault",
          version: "0.1.0",
          author: "Kybertop",
          interface: "120107",
          curse_project_id: null,
          wago_id: null,
          saved_variables: ["WTFVaultDB"],
          saved_variables_per_character: ["WTFVaultCharDB"],
          classification: "custom",
          total_bytes: 24_000,
        },
      ],
      custom_media_paths: [],
    };
  }
  return invoke("scan_flavor_addons", { flavor });
}

export async function inspectSavedVariables(
  flavor: string,
  accountId: string,
  relPath: string
): Promise<LuaInspectionResult> {
  if (!isTauriRuntime()) {
    return {
      file_path: DEMO_ACCOUNTS[0].path + "\\" + relPath,
      file_bytes: 1_840_210,
      profiles: [
        {
          root_var: "ElvDB",
          framework: "elv_ui",
          profile_names: ["Default", "RaidMain", "MythicPlus"],
          character_mappings: { "Kayle - Silvermoon": "RaidMain", "Miko - Silvermoon": "MythicPlus" },
          namespaces: ["ActionBars", "UnitFrames", "NamePlates"],
        },
      ],
      roots: [
        {
          key: "ElvDB",
          path: ["ElvDB"],
          kind: "table",
          preview: "{ 2 entries }",
          child_count: 2,
          approx_bytes: 1840000,
          children: [
            {
              key: "profileKeys",
              path: ["ElvDB", "profileKeys"],
              kind: "table",
              preview: "{ 2 entries }",
              child_count: 2,
              approx_bytes: 120,
              children: [
                {
                  key: "Kayle - Silvermoon",
                  path: ["ElvDB", "profileKeys", "Kayle - Silvermoon"],
                  kind: "string",
                  preview: '"RaidMain"',
                  child_count: 0,
                  approx_bytes: 10,
                  children: [],
                },
                {
                  key: "Miko - Silvermoon",
                  path: ["ElvDB", "profileKeys", "Miko - Silvermoon"],
                  kind: "string",
                  preview: '"MythicPlus"',
                  child_count: 0,
                  approx_bytes: 12,
                  children: [],
                },
              ],
            },
            {
              key: "profiles",
              path: ["ElvDB", "profiles"],
              kind: "table",
              preview: "{ 3 entries }",
              child_count: 3,
              approx_bytes: 1800000,
              children: [
                {
                  key: "RaidMain",
                  path: ["ElvDB", "profiles", "RaidMain"],
                  kind: "table",
                  preview: "{ 1 entries }",
                  child_count: 1,
                  approx_bytes: 600000,
                  children: [
                    {
                      key: "uiScale",
                      path: ["ElvDB", "profiles", "RaidMain", "uiScale"],
                      kind: "number",
                      preview: "0.71",
                      child_count: 0,
                      approx_bytes: 8,
                      children: [],
                    },
                  ],
                },
              ],
            },
          ],
        },
      ],
    };
  }
  return invoke("inspect_saved_variables", { flavor, accountId, relPath });
}

export async function clearAddonSettings(
  flavor: string,
  accountId: string,
  relPath: string,
  scope: ClearScope
): Promise<ClearSettingsResult> {
  if (!isTauriRuntime()) {
    return {
      target_file: relPath,
      backup_path: "%LOCALAPPDATA%\\WTFVault\\rollbacks\\preview",
      action: "Simulated clear (" + scope.mode + ")",
    };
  }
  return invoke("clear_addon_settings_cmd", { flavor, accountId, relPath, scope });
}

export async function compareWithCloud(flavor: string, accountId: string): Promise<SyncDiff> {
  if (!isTauriRuntime()) {
    return {
      state: "conflict",
      flavor,
      account_id: accountId,
      local_hash: "a91c04f1e29d",
      cloud_hash: "7b82e109cc40",
      base_hash: "1100aa22ff01",
      local_timestamp_utc: new Date().toISOString(),
      cloud_timestamp_utc: new Date(Date.now() - 45 * 60_000).toISOString(),
      cloud_source_machine: "LAPTOP-TRAVEL",
      local_saved_vars_count: 29,
      cloud_saved_vars_count: 28,
      local_bytes: 6_908_990,
      cloud_bytes: 6_740_120,
      added_files: ["WTF/Account/12345678#1/SavedVariables/Mounto.lua"],
      modified_files: ["WTF/Account/12345678#1/SavedVariables/ElvUI.lua"],
      removed_files: [],
      changed_addons: ["ElvUI", "Mounto"],
      guard_alert: null,
    };
  }
  return invoke("compare_with_cloud", { flavor, accountId });
}

export async function runBackup(
  flavor: string,
  accountId: string,
  forceOverwrite: boolean
): Promise<BackupResult> {
  return invoke("run_backup", { flavor, accountId, forceOverwrite });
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
