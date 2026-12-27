<script lang="ts">
  import { onMount } from "svelte";
  import type { AppBootstrapState, BackupScope, CloudAccountSummary, CloudProviderKind, UpdateInfo } from "../lib/types";
  import { formatBytes, formatTimestamp } from "../lib/format";
  import {
    deleteCloudAccount,
    listCloudAccounts,
    googleDriveLogin,
    googleDriveLogout,
    megaLogin,
    megaLogout,
    pickFolder,
    setActiveCloudProvider,
    setE2eePassphrase,
    triggerPopout,
    updateSettings,
    checkForUpdate,
    installUpdateAndRelaunch,
  } from "../lib/api";

  let {
    bootstrap,
    addonsFolderBytes = 0,
    onRefresh,
    onOpenWizard,
  }: {
    bootstrap: AppBootstrapState;
    addonsFolderBytes?: number;
    onRefresh: () => Promise<void>;
    onOpenWizard?: () => void;
  } = $props();

  let wowRoot = $state("");
  let autoInstallAddon = $state(true);
  let backupScope = $state<BackupScope>({
    addon_settings: true,
    addons_files: true,
    wow_settings: true,
    keybinds_and_macros: true,
    character_stats_and_data: true,
  });
  let activeProvider = $state<CloudProviderKind>("mega");
  let megaEmail = $state("");
  let megaPassword = $state("");
  let megaMfa = $state("");
  let showMegaMfa = $state(false);

  let clientId = $state("");
  let clientSecret = $state("");
  let useAppData = $state(false);
  let localVaultDir = $state<string | null>(null);
  let addonsMode = $state<"hybrid" | "full_mirror">("hybrid");
  let autoSync = $state(true);
  let autoSyncConfirm = $state(true);
  let autoUpdateEnabled = $state(true);
  let updateInfo = $state<UpdateInfo | null>(null);
  let checkingUpdate = $state(false);
  let intervalMins = $state(15);
  let autoStart = $state(true);
  let quietPopouts = $state(true);
  let e2eeEnabled = $state(false);
  let passphrase = $state("");
  let statusMsg = $state<string | null>(null);
  let errorMsg = $state<string | null>(null);
  let busy = $state(false);
  let cloudAccounts = $state<CloudAccountSummary[]>([]);
  let loadingCloudAccounts = $state(false);
  let confirmDeleteKey = $state<string | null>(null);

  async function refreshCloudAccounts() {
    if (!bootstrap.cloud_auth.connected) {
      cloudAccounts = [];
      return;
    }
    loadingCloudAccounts = true;
    try {
      cloudAccounts = await listCloudAccounts();
    } catch {
      cloudAccounts = [];
    } finally {
      loadingCloudAccounts = false;
    }
  }

  async function handleDeleteCloudAccount(acc: CloudAccountSummary) {
    busy = true;
    errorMsg = null;
    statusMsg = null;
    try {
      const res = await deleteCloudAccount(acc.flavor, acc.account_id);
      confirmDeleteKey = null;
      await refreshCloudAccounts();
      await onRefresh();
      statusMsg =
        "Deleted " +
        acc.account_id +
        " (" +
        acc.flavor +
        ") from cloud" +
        (res.pruned_blobs > 0 ? " and freed " + res.pruned_blobs + " old bundle(s)." : ".");
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    refreshCloudAccounts();
  });

  $effect(() => {
    wowRoot = bootstrap.config.wow_root ?? "";
    autoInstallAddon = bootstrap.config.auto_install_addon ?? true;
    if (bootstrap.config.backup_scope) {
      backupScope = { ...bootstrap.config.backup_scope };
    }
    activeProvider = bootstrap.config.active_cloud_provider ?? "mega";
    clientId = bootstrap.config.google_drive.client_id ?? "";
    clientSecret = bootstrap.config.google_drive.client_secret ?? "";
    useAppData = bootstrap.config.google_drive.use_app_data_folder;
    localVaultDir = bootstrap.config.local_vault_dir ?? null;
    addonsMode = bootstrap.config.addons_sync_mode;
    autoSync = bootstrap.config.auto_sync_enabled;
    autoSyncConfirm = bootstrap.config.auto_sync_require_confirmation;
    autoUpdateEnabled = bootstrap.config.auto_update_enabled;
    intervalMins = bootstrap.config.sync_interval_minutes;
    autoStart = bootstrap.config.auto_start_enabled;
    quietPopouts = bootstrap.config.quiet_popouts;
    e2eeEnabled = bootstrap.config.e2ee_enabled;
  });

  async function selectProvider(p: CloudProviderKind) {
    busy = true;
    errorMsg = null;
    statusMsg = null;
    try {
      await setActiveCloudProvider(p);
      await onRefresh();
      statusMsg = "Active cloud provider switched to " + (p === "mega" ? "MEGA" : p === "local" ? "Local Folder" : "Google Drive") + ".";
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function handleMegaConnect() {
    busy = true;
    statusMsg = null;
    errorMsg = null;
    try {
      const auth = await megaLogin(megaEmail.trim(), megaPassword, showMegaMfa ? megaMfa.trim() : null);
      megaPassword = "";
      megaMfa = "";
      await onRefresh();
      statusMsg = "Connected to MEGA as " + (auth.account_email ?? megaEmail.trim());
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function handleMegaDisconnect() {
    busy = true;
    statusMsg = null;
    errorMsg = null;
    try {
      await megaLogout();
      await onRefresh();
      statusMsg = "Disconnected from MEGA.";
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function saveAll() {
    busy = true;
    statusMsg = null;
    errorMsg = null;
    try {
      await updateSettings({
        wow_root: wowRoot.trim() || null,
        auto_install_addon: autoInstallAddon,
        backup_scope: backupScope,
        active_cloud_provider: activeProvider,
        addons_sync_mode: addonsMode,
        auto_sync_enabled: autoSync,
        auto_sync_require_confirmation: autoSyncConfirm,
        auto_update_enabled: autoUpdateEnabled,
        sync_interval_minutes: Number(intervalMins) || 15,
        auto_start_enabled: autoStart,
        quiet_popouts: quietPopouts,
        e2ee_enabled: e2eeEnabled,
        google_drive: {
          client_id: clientId.trim(),
          client_secret: clientSecret.trim() || null,
          use_app_data_folder: useAppData,
        },
      });
      if (e2eeEnabled && passphrase.trim()) {
        await setE2eePassphrase(passphrase.trim());
      }
      await onRefresh();
      statusMsg = "Settings saved.";
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function handleGoogleLogin() {
    busy = true;
    statusMsg = null;
    errorMsg = null;
    try {
      await saveAll();
      const auth = await googleDriveLogin();
      await onRefresh();
      statusMsg = "Connected to Google Drive (" + (auth.account_email ?? "Google Account") + ").";
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function handleGoogleLogout() {
    busy = true;
    try {
      await googleDriveLogout();
      await onRefresh();
      statusMsg = "Disconnected from Google Drive.";
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function handlePickLocalFolder() {
    const picked = await pickFolder("Select Local Backup Vault Folder");
    if (!picked) return;
    localVaultDir = picked;
    await updateSettings({ local_vault_dir: picked, active_cloud_provider: "local" });
    await onRefresh();
    statusMsg = "Local backup vault set to " + picked;
  }

  async function handleCheckUpdates() {
    checkingUpdate = true;
    errorMsg = null;
    try {
      updateInfo = await checkForUpdate();
      if (!updateInfo.update_available) {
        statusMsg = "WTFVault v" + updateInfo.current_version + " is up to date.";
      }
    } catch (e) {
      errorMsg = String(e);
    } finally {
      checkingUpdate = false;
    }
  }

  async function handleInstallUpdateNow() {
    if (!updateInfo) return;
    busy = true;
    errorMsg = null;
    try {
      await installUpdateAndRelaunch(updateInfo);
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function testPopout() {
    await triggerPopout({
      severity: "warning",
      title: "Cloud snapshot available",
      message: "A newer backup from another PC is ready to compare before restoring.",
      account_id: null,
    });
  }
</script>

<div class="p-6 max-w-[900px] mx-auto space-y-5">
  <div class="flex items-start justify-between gap-4">
    <div>
      <h1 class="text-[20px] font-semibold tracking-tight text-[#EDEFF5]">Cloud &amp; Security</h1>
      <p class="mt-1 text-[12.5px] text-[#8E95A5]">
        Connect MEGA (20 GB free, email &amp; password), Google Drive, or a local folder, and configure encryption and background sync.
      </p>
    </div>
    {#if onOpenWizard}
      <button
        onclick={onOpenWizard}
        class="px-3 py-1.5 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[12px] text-[#EDEFF5] shrink-0"
      >
        Re-run Setup &amp; Tutorial
      </button>
    {/if}
  </div>

  {#if statusMsg}
    <div class="px-4 py-2.5 rounded-lg bg-[#34C77B]/10 border border-[#34C77B]/25 text-[12.5px] text-[#34C77B]">
      {statusMsg}
    </div>
  {/if}
  {#if errorMsg}
    <div class="px-4 py-2.5 rounded-lg bg-[#E55353]/10 border border-[#E55353]/25 text-[12.5px] text-[#E55353]">
      {errorMsg}
    </div>
  {/if}

  <!-- Active Cloud Provider Switcher -->
  <div class="vault-card rounded-lg p-4 flex items-center justify-between gap-3">
    <div class="flex items-center gap-2">
      <span class="text-[12.5px] text-[#8E95A5]">Active Sync Destination</span>
      {#if bootstrap.cloud_auth.connected && bootstrap.config.settings_updated_utc}
        <span class="px-2 py-0.5 rounded bg-[#34C77B]/10 border border-[#34C77B]/25 text-[10.5px] text-[#34C77B]">
          Cloud Settings Synced
        </span>
      {/if}
    </div>
    <div class="flex items-center gap-1.5">
      <button
        onclick={() => selectProvider("mega")}
        class="px-3 py-1.5 rounded-md text-[12px] border {activeProvider === 'mega'
          ? 'bg-[#5B8DEF]/15 border-[#5B8DEF]/50 text-[#EDEFF5] font-medium'
          : 'bg-[#111318] border-white/[0.06] text-[#8E95A5]'}"
      >
        MEGA (Recommended)
      </button>
      <button
        onclick={() => selectProvider("google_drive")}
        class="px-3 py-1.5 rounded-md text-[12px] border {activeProvider === 'google_drive'
          ? 'bg-[#5B8DEF]/15 border-[#5B8DEF]/50 text-[#EDEFF5] font-medium'
          : 'bg-[#111318] border-white/[0.06] text-[#8E95A5]'}"
      >
        Google Drive
      </button>
      <button
        onclick={() => selectProvider("local")}
        class="px-3 py-1.5 rounded-md text-[12px] border {activeProvider === 'local'
          ? 'bg-[#5B8DEF]/15 border-[#5B8DEF]/50 text-[#EDEFF5] font-medium'
          : 'bg-[#111318] border-white/[0.06] text-[#8E95A5]'}"
      >
        Local Folder
      </button>
    </div>
  </div>

  <!-- Accounts Stored in Cloud -->
  {#if bootstrap.cloud_auth.connected}
    <section class="vault-card rounded-lg p-5 space-y-3">
      <div class="flex items-center justify-between gap-3">
        <div>
          <h2 class="text-[14px] font-semibold text-[#EDEFF5]">Accounts Stored in Cloud</h2>
          <p class="text-[12px] text-[#8E95A5]">
            Remove old or unowned WoW accounts from cloud storage. Unreferenced bundles and AddOn archives are deleted automatically.
          </p>
        </div>
        <button
          onclick={refreshCloudAccounts}
          disabled={loadingCloudAccounts || busy}
          class="px-2.5 py-1 rounded-md bg-[#161920] hover:bg-[#1E232D] border border-white/[0.08] text-[11.5px] text-[#EDEFF5] disabled:opacity-40"
        >
          {loadingCloudAccounts ? "Loading..." : "Refresh"}
        </button>
      </div>

      {#if loadingCloudAccounts && cloudAccounts.length === 0}
        <div class="text-[12px] text-[#8E95A5] py-2">Loading cloud accounts...</div>
      {:else if cloudAccounts.length === 0}
        <div class="text-[12px] text-[#8E95A5] py-2">No accounts are currently backed up in cloud storage.</div>
      {:else}
        <div class="divide-y divide-white/[0.06] rounded-md border border-white/[0.06] bg-[#111318] overflow-hidden">
          {#each cloudAccounts as acc}
            <div class="px-3.5 py-2.5 flex items-center justify-between gap-3 text-[12px]">
              <div class="min-w-0">
                <div class="flex items-center gap-2">
                  <span class="font-mono-code font-medium text-[#EDEFF5]">
                    {acc.nickname ? acc.nickname + " (" + acc.account_id + ")" : acc.account_id}
                  </span>
                  <span class="text-[10.5px] font-mono-code px-1.5 py-0.5 rounded bg-white/[0.05] text-[#8E95A5]">
                    {acc.flavor}
                  </span>
                  {#if !acc.exists_locally}
                    <span class="text-[10px] px-1.5 py-0.5 rounded bg-[#E5A93B]/10 text-[#E5A93B] border border-[#E5A93B]/25">
                      Not on this PC
                    </span>
                  {/if}
                </div>
                <div class="text-[11px] text-[#8E95A5] mt-0.5">
                  From {acc.source_machine_name} · {formatTimestamp(acc.last_updated_utc)} · {acc.saved_vars_count} SavedVariables · {formatBytes(acc.total_uncompressed_bytes)}
                </div>
              </div>
              <div class="shrink-0 flex items-center gap-1.5">
                {#if confirmDeleteKey === acc.account_key}
                  <button
                    onclick={() => handleDeleteCloudAccount(acc)}
                    disabled={busy}
                    class="px-2.5 py-1 rounded bg-[#E55353] hover:bg-[#d44444] text-[#0B0C0F] font-semibold text-[11px] disabled:opacity-40"
                  >
                    Confirm Delete
                  </button>
                  <button
                    onclick={() => (confirmDeleteKey = null)}
                    disabled={busy}
                    class="px-2 py-1 rounded bg-[#161920] border border-white/[0.08] text-[#8E95A5] hover:text-[#EDEFF5] text-[11px]"
                  >
                    Cancel
                  </button>
                {:else}
                  <button
                    onclick={() => (confirmDeleteKey = acc.account_key)}
                    disabled={busy}
                    class="px-2.5 py-1 rounded bg-[#E55353]/10 hover:bg-[#E55353]/20 border border-[#E55353]/30 text-[#E55353] text-[11px] font-medium disabled:opacity-40"
                  >
                    Delete from Cloud
                  </button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  {/if}

  <!-- MEGA Cloud Drive (Primary Recommended) -->
  <section class="vault-card rounded-lg p-5 space-y-3 border border-[#5B8DEF]/30">
    <div class="flex items-center justify-between gap-3">
      <div>
        <div class="flex items-center gap-2">
          <h2 class="text-[14px] font-semibold text-[#EDEFF5]">MEGA Cloud Drive (20 GB Free)</h2>
          <span class="px-2 py-0.5 rounded bg-[#5B8DEF]/15 border border-[#5B8DEF]/35 text-[10.5px] text-[#5B8DEF]">
            Recommended
          </span>
        </div>
        <p class="text-[12px] text-[#8E95A5] mt-0.5">
          Sign in with email &amp; password — zero API setup, stores backups cleanly in /WTFVault. Credentials are encrypted in Windows Credential Manager.
        </p>
      </div>
      {#if bootstrap.mega_auth.connected}
        <span class="px-2.5 py-1 rounded-full bg-[#34C77B]/10 border border-[#34C77B]/25 text-[11px] text-[#34C77B] shrink-0">
          Connected: {bootstrap.mega_auth.account_email ?? "MEGA"}
        </span>
      {/if}
    </div>

    {#if bootstrap.mega_auth.connected}
      <div class="flex items-center gap-2">
        <button
          disabled={busy}
          onclick={handleMegaDisconnect}
          class="px-3.5 py-1.5 rounded-md bg-[#1D212B] hover:bg-[#E55353]/20 border border-white/[0.08] text-[12px] text-[#EDEFF5]"
        >
          Disconnect MEGA
        </button>
      </div>
    {:else}
      <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
        <div>
          <label for="mega-email" class="block text-[11px] text-[#8E95A5] mb-1">MEGA Email</label>
          <input
            id="mega-email"
            type="email"
            bind:value={megaEmail}
            placeholder="you@example.com"
            class="w-full px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] text-[12px] text-[#EDEFF5] outline-none focus:border-[#5B8DEF]/60"
          />
        </div>
        <div>
          <label for="mega-pass" class="block text-[11px] text-[#8E95A5] mb-1">MEGA Password</label>
          <input
            id="mega-pass"
            type="password"
            bind:value={megaPassword}
            placeholder="Password"
            class="w-full px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] text-[12px] text-[#EDEFF5] outline-none focus:border-[#5B8DEF]/60"
          />
        </div>
      </div>

      <div class="flex items-center justify-between gap-3">
        <button
          onclick={() => (showMegaMfa = !showMegaMfa)}
          class="text-[11.5px] text-[#8E95A5] hover:text-[#EDEFF5]"
        >
          {showMegaMfa ? "Hide 2FA / MFA code" : "2FA / MFA Code (only if enabled on your MEGA account)"}
        </button>
        <button
          disabled={busy || !megaEmail.trim() || !megaPassword}
          onclick={handleMegaConnect}
          class="px-4 py-1.5 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12px] font-medium text-[#0B0C0F] disabled:opacity-50"
        >
          {busy ? "Signing in to MEGA..." : "Connect MEGA"}
        </button>
      </div>

      {#if showMegaMfa}
        <input
          type="text"
          bind:value={megaMfa}
          placeholder="6-digit MEGA 2FA code"
          class="w-56 px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[12px] text-[#EDEFF5]"
        />
      {/if}
    {/if}
  </section>

  <!-- WoW Path & AddOns Sync -->
  <section class="vault-card rounded-lg p-5 space-y-4">
    <h2 class="text-[14px] font-semibold text-[#EDEFF5]">World of Warcraft Installation</h2>
    <div>
      <label for="wow-root-input" class="block text-[11.5px] text-[#8E95A5] mb-1.5">WoW Root Path</label>
      <input
        id="wow-root-input"
        type="text"
        bind:value={wowRoot}
        placeholder="C:\Program Files (x86)\World of Warcraft"
        class="w-full px-3 py-2 rounded-md bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[12px] text-[#EDEFF5] outline-none focus:border-[#5B8DEF]/60"
      />
    </div>

    <div class="grid grid-cols-1 md:grid-cols-2 gap-3 text-[12.5px]">
      <label class="p-3 rounded-md bg-[#111318] border border-white/[0.06] flex items-start gap-2.5 cursor-pointer">
        <input type="radio" name="addonsMode" value="hybrid" bind:group={addonsMode} class="mt-0.5 accent-[#5B8DEF]" />
        <div>
          <div class="font-medium text-[#EDEFF5]">Hybrid AddOns Sync (Recommended)</div>
          <div class="text-[11px] text-[#8E95A5]">Manifest for public addons + full backup for custom/local addons &amp; fonts.</div>
        </div>
      </label>
      <label class="p-3 rounded-md bg-[#111318] border border-white/[0.06] flex items-start gap-2.5 cursor-pointer">
        <input type="radio" name="addonsMode" value="full_mirror" bind:group={addonsMode} class="mt-0.5 accent-[#5B8DEF]" />
        <div>
          <div class="font-medium text-[#EDEFF5]">Full Binary Mirror</div>
          <div class="text-[11px] text-[#8E95A5]">Upload entire Interface/AddOns tree deduplicated via SHA-256 + Zstd.</div>
        </div>
      </label>
    </div>
    <label class="flex items-center gap-2 text-[12px] text-[#EDEFF5] cursor-pointer pt-1">
      <input type="checkbox" bind:checked={autoInstallAddon} class="accent-[#5B8DEF]" />
      <span>Automatically install or update the WTFVault Companion Addon if missing</span>
    </label>
  </section>

  <!-- Backup Scope Checkboxes -->
  <section class="vault-card rounded-lg p-5 space-y-3">
    <div class="flex items-center justify-between gap-2">
      <div>
        <h2 class="text-[14px] font-semibold text-[#EDEFF5]">Backup Scope (Always Remembered)</h2>
        <p class="text-[12px] text-[#8E95A5] mt-0.5">Choose exactly what WTFVault includes in every manual and automatic backup.</p>
      </div>
      <button
        onclick={() => {
          backupScope = {
            addon_settings: true,
            addons_files: true,
            wow_settings: true,
            keybinds_and_macros: true,
            character_stats_and_data: true,
          };
        }}
        class="px-2.5 py-1 rounded bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[11.5px] text-[#EDEFF5]"
      >
        Select All
      </button>
    </div>
    <div class="grid grid-cols-1 md:grid-cols-2 gap-2.5 text-[12.5px]">
      <label class="p-2.5 rounded-md bg-[#111318] border border-white/[0.06] flex items-start gap-2.5 cursor-pointer">
        <input type="checkbox" bind:checked={backupScope.addon_settings} class="mt-0.5 accent-[#5B8DEF]" />
        <div>
          <div class="font-medium text-[#EDEFF5]">Addon Settings</div>
          <div class="text-[11px] text-[#8E95A5]">Account &amp; per-character SavedVariables/*.lua profiles.</div>
        </div>
      </label>
      <label class="p-2.5 rounded-md bg-[#111318] border border-white/[0.06] flex items-start gap-2.5 cursor-pointer">
        <input type="checkbox" bind:checked={backupScope.addons_files} class="mt-0.5 accent-[#5B8DEF]" />
        <div>
          <div class="font-medium text-[#EDEFF5]">AddOns &amp; Custom Media</div>
          <div class="text-[11px] text-[#8E95A5]">Interface/AddOns (Hybrid or Full Mirror), Fonts, Icons, SharedMedia.</div>
        </div>
      </label>
      <label class="p-2.5 rounded-md bg-[#111318] border border-white/[0.06] flex items-start gap-2.5 cursor-pointer">
        <input type="checkbox" bind:checked={backupScope.wow_settings} class="mt-0.5 accent-[#5B8DEF]" />
        <div>
          <div class="font-medium text-[#EDEFF5]">WoW Client Settings</div>
          <div class="text-[11px] text-[#8E95A5]">Config.wtf, layout-local.txt, chat-cache.txt, edit-mode, AddOns.txt.</div>
        </div>
      </label>
      <label class="p-2.5 rounded-md bg-[#111318] border border-white/[0.06] flex items-start gap-2.5 cursor-pointer">
        <input type="checkbox" bind:checked={backupScope.keybinds_and_macros} class="mt-0.5 accent-[#5B8DEF]" />
        <div>
          <div class="font-medium text-[#EDEFF5]">Keybinds &amp; Macros</div>
          <div class="text-[11px] text-[#8E95A5]">bindings-cache.wtf and macros-cache.txt (account &amp; character).</div>
        </div>
      </label>
      <label class="p-2.5 rounded-md bg-[#111318] border border-white/[0.06] flex items-start gap-2.5 cursor-pointer md:col-span-2">
        <input type="checkbox" bind:checked={backupScope.character_stats_and_data} class="mt-0.5 accent-[#5B8DEF]" />
        <div>
          <div class="font-medium text-[#EDEFF5]">Character Stats &amp; Metadata</div>
          <div class="text-[11px] text-[#8E95A5]">Per-character WTF state plus companion addon gold, ilvl, spec, and Edit Mode exports.</div>
        </div>
      </label>
    </div>

    <div class="pt-2 border-t border-white/[0.06] space-y-2">
      <div class="flex items-center justify-between gap-3 text-[12px]">
        <div class="flex items-center gap-3">
          <span class="text-[#8E95A5]">AddOns Sync Mode:</span>
          <label class="flex items-center gap-1.5 text-[#EDEFF5] cursor-pointer">
            <input type="radio" name="addonsMode" value="hybrid" bind:group={addonsMode} class="accent-[#5B8DEF]" />
            <span>Hybrid (Custom only)</span>
          </label>
          <label class="flex items-center gap-1.5 text-[#EDEFF5] cursor-pointer">
            <input type="radio" name="addonsMode" value="full_mirror" bind:group={addonsMode} class="accent-[#5B8DEF]" />
            <span>Full Mirror (All AddOns)</span>
          </label>
        </div>
        {#if addonsFolderBytes > 0}
          <span class="font-mono-code text-[11px] text-[#8E95A5] tabular-nums">
            Local AddOns: {formatBytes(addonsFolderBytes)}
          </span>
        {/if}
      </div>
      {#if backupScope.addons_files && addonsMode === "full_mirror"}
        <div class="px-3 py-2 rounded-md bg-[#E5A93B]/10 border border-[#E5A93B]/30 text-[11.5px] text-[#E5A93B]">
          Warning: Backing up AddOns (Interface/AddOns) uses significantly more cloud storage and takes longer to upload and download.
        </div>
      {/if}
    </div>
  </section>

  <!-- Secondary Providers: Google Drive & Local Folder -->
  <section class="vault-card rounded-lg p-5 space-y-4">
    <div class="flex items-center justify-between">
      <h2 class="text-[14px] font-semibold text-[#EDEFF5]">Google Drive (Direct OAuth 2.0 PKCE)</h2>
      {#if bootstrap.google_auth.connected}
        <span class="px-2.5 py-0.5 rounded-full bg-[#34C77B]/10 border border-[#34C77B]/25 text-[11px] text-[#34C77B]">
          Connected: {bootstrap.google_auth.account_email ?? "Google"}
        </span>
      {/if}
    </div>
    <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
      <input
        type="text"
        bind:value={clientId}
        placeholder="Desktop OAuth Client ID (*.apps.googleusercontent.com)"
        class="w-full px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[12px] text-[#EDEFF5]"
      />
      <input
        type="password"
        bind:value={clientSecret}
        placeholder="Client Secret (optional)"
        class="w-full px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[12px] text-[#EDEFF5]"
      />
    </div>
    <div class="flex items-center justify-between gap-2">
      <label class="flex items-center gap-2 text-[12px] text-[#8E95A5] cursor-pointer">
        <input type="checkbox" bind:checked={useAppData} class="accent-[#5B8DEF]" />
        <span>Store in hidden appDataFolder instead of visible /WTFVault folder</span>
      </label>
      <div class="flex items-center gap-2">
        {#if bootstrap.google_auth.connected}
          <button
            disabled={busy}
            onclick={handleGoogleLogout}
            class="px-3 py-1.5 rounded-md bg-[#1D212B] hover:bg-[#E55353]/20 border border-white/[0.08] text-[12px] text-[#EDEFF5]"
          >
            Disconnect
          </button>
        {:else}
          <button
            disabled={busy || !clientId.trim()}
            onclick={handleGoogleLogin}
            class="px-3 py-1.5 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[12px] text-[#EDEFF5] disabled:opacity-50"
          >
            Connect Google Drive
          </button>
        {/if}
      </div>
    </div>

    <div class="pt-3 border-t border-white/[0.06] flex items-center justify-between gap-3">
      <div class="min-w-0">
        <div class="text-[12.5px] font-medium text-[#EDEFF5]">Local / Synced Backup Folder</div>
        <div class="text-[11px] font-mono-code text-[#8E95A5] truncate">
          {localVaultDir ?? "Not configured"}
        </div>
      </div>
      <button
        onclick={handlePickLocalFolder}
        class="px-3 py-1.5 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[12px] text-[#EDEFF5] shrink-0"
      >
        Choose Folder...
      </button>
    </div>
  </section>

  <!-- E2EE & Daemon -->
  <section class="vault-card rounded-lg p-5 space-y-4">
    <h2 class="text-[14px] font-semibold text-[#EDEFF5]">End-to-End Encryption &amp; Background Daemon</h2>
    <label class="flex items-center gap-2.5 text-[12.5px] text-[#EDEFF5] cursor-pointer">
      <input type="checkbox" bind:checked={e2eeEnabled} class="accent-[#5B8DEF]" />
      <span>Enable extra XChaCha20-Poly1305 client-side encryption (Argon2id passphrase)</span>
    </label>
    {#if e2eeEnabled}
      <input
        type="password"
        bind:value={passphrase}
        placeholder={bootstrap.e2ee_unlocked ? "Passphrase unlocked in memory" : "Enter encryption passphrase"}
        class="w-full px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] text-[12px] text-[#EDEFF5]"
      />
    {/if}
    <div class="grid grid-cols-1 md:grid-cols-3 gap-3 text-[12.5px]">
      <label class="flex items-center gap-2 text-[#EDEFF5] cursor-pointer">
        <input type="checkbox" bind:checked={autoSync} class="accent-[#5B8DEF]" />
        <span>Auto-sync when WoW closes</span>
      </label>
      <label class="flex items-center gap-2 text-[#EDEFF5] cursor-pointer">
        <input type="checkbox" bind:checked={autoSyncConfirm} class="accent-[#5B8DEF]" />
        <span>Ask confirmation before Auto-Sync uploads</span>
      </label>
      <label class="flex items-center gap-2 text-[#EDEFF5] cursor-pointer">
        <input type="checkbox" bind:checked={autoUpdateEnabled} class="accent-[#5B8DEF]" />
        <span>Auto-update on startup</span>
      </label>
      <label class="flex items-center gap-2 text-[#EDEFF5] cursor-pointer">
        <input type="checkbox" bind:checked={autoStart} class="accent-[#5B8DEF]" />
        <span>Start minimized in tray</span>
      </label>
      <label class="flex items-center gap-2 text-[#EDEFF5] cursor-pointer">
        <input type="checkbox" bind:checked={quietPopouts} class="accent-[#5B8DEF]" />
        <span>Quiet popouts (alerts only)</span>
      </label>
    </div>

    <div class="pt-2 border-t border-white/[0.06] flex items-center justify-between gap-3">
      <div class="text-[12px] text-[#8E95A5]">
        {#if updateInfo && updateInfo.update_available}
          <span class="text-[#5B8DEF] font-medium">WTFVault v{updateInfo.latest_version} is available!</span>
        {:else}
          <span>Automatic updates via GitHub Releases (Kybertop/WTFVault)</span>
        {/if}
      </div>
      <div class="flex items-center gap-2">
        {#if updateInfo && updateInfo.update_available}
          <button
            disabled={busy}
            onclick={handleInstallUpdateNow}
            class="px-3 py-1.5 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12px] font-medium text-[#0B0C0F]"
          >
            Update Now to v{updateInfo.latest_version}
          </button>
        {/if}
        <button
          disabled={checkingUpdate || busy}
          onclick={handleCheckUpdates}
          class="px-3 py-1.5 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[12px] text-[#EDEFF5]"
        >
          {checkingUpdate ? "Checking..." : "Check for Updates"}
        </button>
      </div>
    </div>
    <div class="flex items-center justify-between pt-2 border-t border-white/[0.06]">
      <div class="flex items-center gap-2 text-[12px] text-[#8E95A5]">
        <span>Periodic interval (minutes):</span>
        <input
          type="number"
          min="5"
          max="240"
          bind:value={intervalMins}
          class="w-20 px-2 py-1 rounded bg-[#0B0C0F] border border-white/[0.08] text-[#EDEFF5] tabular-nums"
        />
      </div>
      <div class="flex items-center gap-2">
        <button
          onclick={testPopout}
          class="px-3 py-1.5 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[12px] text-[#EDEFF5]"
        >
          Test Tray Popout
        </button>
        <button
          disabled={busy}
          onclick={saveAll}
          class="px-4 py-1.5 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12px] font-medium text-[#0B0C0F]"
        >
          Save Settings
        </button>
      </div>
    </div>
  </section>
</div>
