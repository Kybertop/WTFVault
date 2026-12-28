<script lang="ts">
  import { untrack } from "svelte";
  import type { AccountSummary, AppBootstrapState, DetectedWowInstallation } from "../lib/types";
  import {
    detectWowInstallations,
    googleDriveLogin,
    installCompanionAddon,
    megaLogin,
    megaLogout,
    openExternalUrl,
    pickFolder,
    renameAccount,
    setActiveCloudProvider,
    updateSettings,
  } from "../lib/api";
  import { formatBytes } from "../lib/format";

  let {
    bootstrap,
    accounts = [],
    onRefresh,
    onComplete,
  }: {
    bootstrap: AppBootstrapState;
    accounts: AccountSummary[];
    onRefresh: () => Promise<void>;
    onComplete: () => Promise<void>;
  } = $props();

  let step = $state(1);
  let installations = $state<DetectedWowInstallation[]>([]);
  let selectedRoot = $state("");
  let nicknames = $state<Record<string, string>>({});

  // MEGA form state
  let megaEmail = $state("");
  let megaPassword = $state("");
  let megaMfa = $state("");
  let showMegaMfa = $state(false);

  // Google Drive & Local fallback state
  let showGoogleSection = $state(false);
  let clientId = $state("");
  let clientSecret = $state("");
  let showGoogleGuide = $state(false);
  let localVaultDir = $state<string | null>(null);

  let addonsMode = $state<"hybrid" | "full_mirror">("hybrid");
  let autoStart = $state(true);
  let busy = $state(false);
  let statusMsg = $state<string | null>(null);
  let errorMsg = $state<string | null>(null);

  // Initialize editable fields once. A rescan or a nickname change must not reset them.
  let initialized = false;
  $effect(() => {
    if (initialized) return;
    initialized = true;
    installations = bootstrap.detected_installations ?? [];
    selectedRoot = bootstrap.config.wow_root ?? installations[0]?.path ?? "";
    clientId = bootstrap.config.google_drive.client_id ?? "";
    localVaultDir = bootstrap.config.local_vault_dir ?? null;
    addonsMode = bootstrap.config.addons_sync_mode;
    autoStart = bootstrap.config.auto_start_enabled;
  });

  $effect(() => {
    for (const acc of accounts) {
      const key = acc.flavor + "::" + acc.account_id;
      const label = acc.nickname ?? "";
      untrack(() => {
        if (!(key in nicknames)) nicknames[key] = label;
      });
    }
  });

  let activeInstall = $derived(
    installations.find((i) => i.path.toLowerCase() === selectedRoot.toLowerCase()) ??
      installations[0] ??
      null
  );

  function sourceLabel(src: string): string {
    if (src === "registry") return "Windows Registry";
    if (src === "battlenet_config") return "Battle.net Config";
    if (src === "drive_scan") return "Drive Scan";
    return "Configured";
  }

  async function rescanWow() {
    busy = true;
    errorMsg = null;
    try {
      installations = await detectWowInstallations();
      if (!selectedRoot && installations.length > 0) {
        selectedRoot = installations[0].path;
      }
      statusMsg = "Detected " + installations.length + " World of Warcraft installation(s).";
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function browseWowRoot() {
    const picked = await pickFolder("Select World of Warcraft installation folder");
    if (!picked) return;
    selectedRoot = picked;
    await updateSettings({ wow_root: picked });
    await onRefresh();
    installations = await detectWowInstallations();
  }

  async function handleInstallAddon() {
    if (!selectedRoot) return;
    busy = true;
    errorMsg = null;
    statusMsg = null;
    try {
      const flavor = activeInstall?.flavors.find(f => f.id !== "_forever_")?.id;
      if (!flavor) throw new Error("Retail Companion is unavailable for this installation.");
      const installedPath = await installCompanionAddon(selectedRoot, flavor);
      await onRefresh();
      installations = await detectWowInstallations();
      statusMsg = bootstrap.running_wow_process ? "Companion installed. Use /reload in each WoW window after combat." : "Companion addon installed to " + installedPath;
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function saveStep1AndContinue() {
    busy = true;
    errorMsg = null;
    statusMsg = null;
    try {
      if (selectedRoot.trim()) {
        const root=selectedRoot.trim();
        await updateSettings({ wow_root:root });
        if(bootstrap.config.auto_install_addon && activeInstall?.flavors.some(f=>f.id==="_retail_")){
          await installCompanionAddon(root,"_retail_");
        }
        await onRefresh();
      }
      step = 2;
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function saveStep2AndContinue() {
    busy = true;
    errorMsg = null;
    try {
      for (const acc of accounts) {
        const k = acc.flavor + "::" + acc.account_id;
        const val = (nicknames[k] ?? "").trim();
        if (val !== (acc.nickname ?? "")) {
          await renameAccount(acc.flavor, acc.account_id, val);
        }
      }
      await onRefresh();
      step = 3;
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function handleConnectMega() {
    busy = true;
    errorMsg = null;
    statusMsg = null;
    try {
      const auth = await megaLogin(megaEmail.trim(), megaPassword, showMegaMfa ? megaMfa.trim() : null);
      megaPassword = "";
      megaMfa = "";
      await onRefresh();
      statusMsg = "Connected to MEGA (" + (auth.account_email ?? megaEmail.trim()) + "). Backups will store in /WTFVault.";
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function handleDisconnectMega() {
    busy = true;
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

  async function handleConnectGoogle() {
    busy = true;
    errorMsg = null;
    statusMsg = null;
    try {
      await updateSettings({
        google_drive: {
          client_id: clientId.trim(),
          client_secret: clientSecret.trim() || null,
          use_app_data_folder: bootstrap.config.google_drive.use_app_data_folder,
        },
        addons_sync_mode: addonsMode,
        auto_start_enabled: autoStart,
      });
      const auth = await googleDriveLogin();
      await onRefresh();
      statusMsg = "Linked Google Drive (" + (auth.account_email ?? "Google Account") + ").";
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function handlePickLocalVault() {
    const picked = await pickFolder("Select Local Backup Vault Folder");
    if (!picked) return;
    localVaultDir = picked;
    await updateSettings({ local_vault_dir: picked, active_cloud_provider: "local" });
    await onRefresh();
    statusMsg = "Local backup vault configured: " + picked;
  }

  async function saveStep3AndContinue() {
    busy = true;
    errorMsg = null;
    try {
      await updateSettings({
        addons_sync_mode: addonsMode,
        auto_start_enabled: autoStart,
        google_drive: {
          client_id: clientId.trim(),
          client_secret: clientSecret.trim() || null,
          use_app_data_folder: bootstrap.config.google_drive.use_app_data_folder,
        },
      });
      await onRefresh();
      step = 4;
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function finishWizard() {
    busy = true;
    try {
      await updateSettings({ onboarding_completed: true });
      await onComplete();
    } finally {
      busy = false;
    }
  }

  const steps = [
    { num: 1, label: "WoW & Addon" },
    { num: 2, label: "Accounts" },
    { num: 3, label: "Cloud Sync" },
    { num: 4, label: "How It Works" },
  ];
</script>

<div class="fixed inset-0 z-50 bg-[#0B0C0F]/95 flex items-center justify-center p-6">
  <div class="w-full max-w-[820px] max-h-[90vh] rounded-xl bg-[#111318] border border-white/[0.08] shadow-2xl flex flex-col overflow-hidden">
    <div class="px-6 py-4 border-b border-white/[0.06] flex items-center justify-between gap-4">
      <div class="flex items-center gap-2.5">
        <div class="w-6 h-6 rounded-md bg-[#161920] border border-[#5B8DEF]/50 flex items-center justify-center">
          <svg class="w-3.5 h-3.5 text-[#5B8DEF]" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75">
            <rect x="3" y="4" width="18" height="16" rx="2" />
            <circle cx="12" cy="12" r="3" />
          </svg>
        </div>
        <div>
          <div class="text-[14px] font-semibold text-[#EDEFF5]">WTFVault First-Launch Setup</div>
          <div class="text-[11px] text-[#8E95A5]">Configure automatic WoW detection, cloud sync, and safety guards</div>
        </div>
      </div>

      <div class="flex items-center gap-1.5">
        {#each steps as s}
          <button
            onclick={() => (step = s.num)}
            class="px-2.5 py-1 rounded-md text-[11px] border {step === s.num
              ? 'bg-[#5B8DEF]/15 border-[#5B8DEF]/50 text-[#EDEFF5] font-medium'
              : step > s.num
                ? 'bg-[#34C77B]/10 border-[#34C77B]/25 text-[#34C77B]'
                : 'bg-[#161920] border-white/[0.06] text-[#5A6170]'}"
          >
            {s.num}. {s.label}
          </button>
        {/each}
      </div>
    </div>

    <div class="flex-1 overflow-y-auto p-6 space-y-4">
      {#if statusMsg}
        <div class="px-3.5 py-2 rounded-md bg-[#34C77B]/10 border border-[#34C77B]/25 text-[12px] text-[#34C77B]">
          {statusMsg}
        </div>
      {/if}
      {#if errorMsg}
        <div class="px-3.5 py-2 rounded-md bg-[#E55353]/10 border border-[#E55353]/25 text-[12px] text-[#E55353]">
          {errorMsg}
        </div>
      {/if}

      {#if step === 1}
        <div class="space-y-4">
          <div class="flex items-center justify-between">
            <div>
              <h2 class="text-[16px] font-semibold text-[#EDEFF5]">1. Automatic World of Warcraft Detection</h2>
              <p class="text-[12px] text-[#8E95A5] mt-0.5">
                WTFVault scanned Windows Registry, Battle.net config, and local drives to locate your WoW installation.
              </p>
            </div>
            <div class="flex items-center gap-2">
              <button
                disabled={busy}
                onclick={rescanWow}
                class="px-3 py-1.5 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[12px] text-[#EDEFF5]"
              >
                Re-scan
              </button>
              <button
                disabled={busy}
                onclick={browseWowRoot}
                class="px-3 py-1.5 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[12px] text-[#EDEFF5]"
              >
                Browse Folder...
              </button>
            </div>
          </div>

          {#if installations.length === 0}
            <div class="vault-card rounded-lg p-4 space-y-2">
              <div class="text-[13px] font-medium text-[#E5A93B]">No WoW installation auto-detected</div>
              <p class="text-[12px] text-[#8E95A5]">
                Click Browse Folder or enter the path to your World of Warcraft root directory (the folder containing _retail_ or _forever_).
              </p>
              <input
                type="text"
                bind:value={selectedRoot}
                placeholder="C:\Program Files (x86)\World of Warcraft"
                class="w-full px-3 py-2 rounded-md bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[12px] text-[#EDEFF5]"
              />
            </div>
          {:else}
            <div class="space-y-2.5">
              {#each installations as inst}
                <button
                  onclick={() => (selectedRoot = inst.path)}
                  class="w-full text-left p-4 rounded-lg border {selectedRoot.toLowerCase() === inst.path.toLowerCase()
                    ? 'bg-[#161920] border-[#5B8DEF]/60'
                    : 'bg-[#13161C] border-white/[0.06] hover:border-white/[0.12]'}"
                >
                  <div class="flex items-center justify-between gap-2">
                    <div class="font-mono-code text-[12.5px] text-[#EDEFF5] truncate">{inst.path}</div>
                    <span class="px-2 py-0.5 rounded bg-white/[0.05] text-[10.5px] text-[#8E95A5] shrink-0">
                      {sourceLabel(inst.source)}
                    </span>
                  </div>
                  <div class="mt-2 flex flex-wrap items-center gap-3 text-[11.5px] text-[#8E95A5]">
                    <span>Flavors: {inst.flavors.map((f) => f.id).join(", ")}</span>
                    <span>|</span>
                    <span>{inst.total_accounts} accounts detected</span>
                  </div>
                </button>
              {/each}
            </div>
          {/if}

          <div class="vault-card rounded-lg p-4 flex items-center justify-between gap-4">
            <div>
              <div class="flex items-center gap-2">
                <span class="text-[13px] font-semibold text-[#EDEFF5]">WTFVault Companion Addon (Retail 12.1.7)</span>
                {#if activeInstall?.companion_addon_installed}
                  <span class="px-2 py-0.5 rounded bg-[#34C77B]/10 border border-[#34C77B]/25 text-[10.5px] text-[#34C77B]">
                    Installed
                  </span>
                {:else}
                  <span class="px-2 py-0.5 rounded bg-[#E5A93B]/10 border border-[#E5A93B]/25 text-[10.5px] text-[#E5A93B]">
                    Not Installed
                  </span>
                {/if}
              </div>
              <p class="mt-1 text-[12px] text-[#8E95A5]">
                {activeInstall?.flavors.every(f=>f.id==="_forever_") ? "WoW Forever uses local files without Retail Companion." : "Install while playing. Use /reload after combat."}
              </p>
            </div>
            <button
              disabled={busy || !selectedRoot || !activeInstall?.flavors.some(f => f.id !== "_forever_")}
              onclick={handleInstallAddon}
              class="px-3.5 py-2 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12px] font-medium text-[#0B0C0F] shrink-0 disabled:opacity-50"
            >
              {activeInstall?.companion_addon_installed ? "Reinstall / Update Addon" : "Install Companion Addon"}
            </button>
          </div>
        </div>
      {:else if step === 2}
        <div class="space-y-4">
          <div>
            <h2 class="text-[16px] font-semibold text-[#EDEFF5]">2. Name Your WoW Accounts</h2>
            <p class="text-[12px] text-[#8E95A5] mt-0.5">
              WoW stores accounts by numeric Battle.net IDs. Give each account a readable alias so you can recognize it instantly across PCs.
            </p>
          </div>

          {#if accounts.length === 0}
            <div class="vault-card rounded-lg p-4 text-[12.5px] text-[#8E95A5]">
              No accounts found under the selected WoW folder yet. You can name them later in the left sidebar.
            </div>
          {:else}
            <div class="space-y-2 max-h-[360px] overflow-y-auto pr-1">
              {#each accounts as acc}
                <div class="vault-card rounded-lg p-3 flex items-center justify-between gap-4">
                  <div class="min-w-0">
                    <div class="font-mono-code text-[12.5px] text-[#EDEFF5]">{acc.account_id}</div>
                    <div class="text-[11px] text-[#8E95A5] tabular-nums">
                      {acc.flavor} | {acc.characters.length} characters | {acc.total_saved_vars_count} SavedVariables | {formatBytes(acc.total_bytes)}
                    </div>
                  </div>
                  <input
                    type="text"
                    bind:value={nicknames[acc.flavor + "::" + acc.account_id]}
                    placeholder="e.g. Main EU Account"
                    class="w-56 px-2.5 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] text-[12px] text-[#EDEFF5] placeholder-[#5A6170] outline-none focus:border-[#5B8DEF]/60"
                  />
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {:else if step === 3}
        <div class="space-y-4">
          <div>
            <h2 class="text-[16px] font-semibold text-[#EDEFF5]">3. Connect Cloud Storage</h2>
            <p class="text-[12px] text-[#8E95A5] mt-0.5">
              Sign in with MEGA for instant 20 GB end-to-end encrypted cloud sync (no API keys, no extra apps). Credentials stay in Windows Credential Manager.
            </p>
          </div>

          <!-- PRIMARY: MEGA (Recommended) -->
          <div class="vault-card rounded-lg p-4 space-y-3 border border-[#5B8DEF]/35">
            <div class="flex items-center justify-between gap-3">
              <div>
                <div class="flex items-center gap-2">
                  <span class="text-[13.5px] font-semibold text-[#EDEFF5]">MEGA Cloud Drive (20 GB Free)</span>
                  <span class="px-2 py-0.5 rounded bg-[#5B8DEF]/15 border border-[#5B8DEF]/35 text-[10.5px] text-[#5B8DEF]">
                    Recommended
                  </span>
                  {#if bootstrap.mega_auth.connected}
                    <span class="px-2 py-0.5 rounded bg-[#34C77B]/10 border border-[#34C77B]/25 text-[10.5px] text-[#34C77B]">
                      Connected ({bootstrap.mega_auth.account_email ?? "MEGA"})
                    </span>
                  {/if}
                </div>
                <div class="text-[11.5px] text-[#8E95A5]">
                  Sign in with your MEGA email and password — zero API setup, stores backups cleanly in /WTFVault.
                </div>
              </div>
              {#if bootstrap.mega_auth.connected}
                <button
                  disabled={busy}
                  onclick={handleDisconnectMega}
                  class="px-3 py-1.5 rounded-md bg-[#1D212B] hover:bg-[#E55353]/20 border border-white/[0.08] text-[12px] text-[#EDEFF5] shrink-0"
                >
                  Disconnect
                </button>
              {/if}
            </div>

            {#if !bootstrap.mega_auth.connected}
              <div class="grid grid-cols-1 md:grid-cols-2 gap-2.5">
                <input
                  type="email"
                  bind:value={megaEmail}
                  placeholder="MEGA Email"
                  class="w-full px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] text-[12px] text-[#EDEFF5] outline-none focus:border-[#5B8DEF]/60"
                />
                <input
                  type="password"
                  bind:value={megaPassword}
                  placeholder="MEGA Password"
                  class="w-full px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] text-[12px] text-[#EDEFF5] outline-none focus:border-[#5B8DEF]/60"
                />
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
                  onclick={handleConnectMega}
                  class="px-4 py-1.5 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12px] font-medium text-[#0B0C0F] shrink-0 disabled:opacity-50"
                >
                  {busy ? "Signing in to MEGA..." : "Connect MEGA"}
                </button>
              </div>

              {#if showMegaMfa}
                <input
                  type="text"
                  bind:value={megaMfa}
                  placeholder="6-digit MEGA 2FA code"
                  class="w-56 px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[12px] text-[#EDEFF5] outline-none focus:border-[#5B8DEF]/60"
                />
              {/if}
            {/if}
          </div>

          <!-- SECONDARY: Local Folder & Google Drive -->
          <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
            <div class="vault-card rounded-lg p-3.5 space-y-2">
              <div class="flex items-center justify-between">
                <span class="text-[12.5px] font-medium text-[#EDEFF5]">Local / Synced Folder</span>
                <button
                  onclick={handlePickLocalVault}
                  class="px-2.5 py-1 rounded bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[11.5px] text-[#EDEFF5]"
                >
                  Choose Folder...
                </button>
              </div>
              <div class="text-[11px] font-mono-code text-[#8E95A5] truncate">
                {localVaultDir ?? "Optional offline or NAS / OneDrive folder"}
              </div>
            </div>

            <div class="vault-card rounded-lg p-3.5 space-y-2">
              <div class="flex items-center justify-between">
                <span class="text-[12.5px] font-medium text-[#EDEFF5]">Google Drive (OAuth)</span>
                <button
                  onclick={() => (showGoogleSection = !showGoogleSection)}
                  class="px-2.5 py-1 rounded bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[11.5px] text-[#EDEFF5]"
                >
                  {showGoogleSection ? "Hide" : "Configure"}
                </button>
              </div>
              <div class="text-[11px] text-[#8E95A5]">
                {bootstrap.google_auth.connected
                  ? "Connected: " + (bootstrap.google_auth.account_email ?? "Google")
                  : "Optional — requires Google Cloud Desktop Client ID"}
              </div>
            </div>
          </div>

          {#if showGoogleSection}
            <div class="vault-card rounded-lg p-4 space-y-2.5">
              <div class="grid grid-cols-1 md:grid-cols-2 gap-2.5">
                <input
                  type="text"
                  bind:value={clientId}
                  placeholder="Google OAuth Desktop Client ID (*.apps.googleusercontent.com)"
                  class="w-full px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[11.5px] text-[#EDEFF5]"
                />
                <input
                  type="password"
                  bind:value={clientSecret}
                  placeholder="Client Secret (optional)"
                  class="w-full px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[11.5px] text-[#EDEFF5]"
                />
              </div>
              <div class="flex items-center justify-between">
                <button
                  onclick={() => (showGoogleGuide = !showGoogleGuide)}
                  class="text-[11.5px] text-[#5B8DEF] hover:underline"
                >
                  {showGoogleGuide ? "Hide Google setup guide" : "Quick Google Client ID setup"}
                </button>
                <button
                  disabled={busy || !clientId.trim()}
                  onclick={handleConnectGoogle}
                  class="px-3 py-1.5 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[12px] text-[#EDEFF5] disabled:opacity-50"
                >
                  Save &amp; Sign in with Google
                </button>
              </div>
              {#if showGoogleGuide}
                <div class="p-2.5 rounded bg-[#0B0C0F] border border-white/[0.06] text-[11px] text-[#8E95A5] flex items-center gap-2">
                  <button
                    onclick={() => openExternalUrl("https://console.cloud.google.com/apis/library/drive.googleapis.com")}
                    class="px-2 py-1 rounded bg-[#161920] border border-white/[0.08] text-[#EDEFF5]"
                  >
                    1. Enable Drive API
                  </button>
                  <button
                    onclick={() => openExternalUrl("https://console.cloud.google.com/apis/credentials")}
                    class="px-2 py-1 rounded bg-[#161920] border border-white/[0.08] text-[#EDEFF5]"
                  >
                    2. Create Desktop Client ID
                  </button>
                </div>
              {/if}
            </div>
          {/if}

          <div class="vault-card rounded-lg p-3.5 flex flex-wrap items-center justify-between gap-4 text-[12px]">
            <div class="flex items-center gap-4">
              <label class="flex items-center gap-2 cursor-pointer text-[#EDEFF5]">
                <input type="radio" name="wizAddons" value="hybrid" bind:group={addonsMode} class="accent-[#5B8DEF]" />
                <span>Hybrid AddOns (Recommended)</span>
              </label>
              <label class="flex items-center gap-2 cursor-pointer text-[#8E95A5]">
                <input type="radio" name="wizAddons" value="full_mirror" bind:group={addonsMode} class="accent-[#5B8DEF]" />
                <span>Full AddOns Mirror</span>
              </label>
            </div>
            <label class="flex items-center gap-2 cursor-pointer text-[#EDEFF5]">
              <input type="checkbox" bind:checked={autoStart} class="accent-[#5B8DEF]" />
              <span>Start minimized with Windows</span>
            </label>
          </div>
        </div>
      {:else}
        <div class="space-y-4">
          <div>
            <h2 class="text-[16px] font-semibold text-[#EDEFF5]">4. Your first sync</h2>
            <p class="text-[12px] text-[#8E95A5] mt-0.5">
              Keep WoW closed while transferring settings.
            </p>
          </div>

          <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
            <div class="vault-card rounded-lg p-4 space-y-1.5">
              <div class="text-[13px] font-semibold text-[#EDEFF5]">1. Back up the main PC</div>
              <p class="text-[12px] text-[#8E95A5]">
                Select your account and choose Backup Now. Settings include account-wide add-on data. Add-on files are optional.
              </p>
            </div>

            <div class="vault-card rounded-lg p-4 space-y-1.5">
              <div class="text-[13px] font-semibold text-[#EDEFF5]">2. Set up another PC</div>
              <p class="text-[12px] text-[#8E95A5]">
                Sign in to the same vault. Open Cloud backups and restore the latest version before starting WoW.
              </p>
            </div>

            <div class="vault-card rounded-lg p-4 space-y-1.5">
              <div class="text-[13px] font-semibold text-[#EDEFF5]">3. Switch computers</div>
              <p class="text-[12px] text-[#8E95A5]">
                Exit WoW and finish uploading before switching PCs. If both copies changed, review them first.
              </p>
            </div>

            <div class="vault-card rounded-lg p-4 space-y-1.5">
              <div class="text-[13px] font-semibold text-[#EDEFF5]">4. Set a main character</div>
              <p class="text-[12px] text-[#8E95A5]">
                Choose a main in Overview. Companion copies supported profiles on first login. Log in to your main once to save its Edit Mode layout.
              </p>
            </div>
          </div>
        </div>
      {/if}
    </div>

    <div class="px-6 py-4 border-t border-white/[0.06] bg-[#0F1116] flex items-center justify-between">
      <button
        disabled={busy}
        onclick={finishWizard}
        class="text-[12px] text-[#8E95A5] hover:text-[#EDEFF5]"
      >
        Skip setup for now
      </button>

      <div class="flex items-center gap-2">
        {#if step > 1}
          <button
            disabled={busy}
            onclick={() => (step -= 1)}
            class="px-3.5 py-1.5 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[12.5px] text-[#EDEFF5]"
          >
            Back
          </button>
        {/if}

        {#if step === 1}
          <button
            disabled={busy}
            onclick={saveStep1AndContinue}
            class="px-4 py-1.5 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12.5px] font-medium text-[#0B0C0F]"
          >
            Continue to Accounts
          </button>
        {:else if step === 2}
          <button
            disabled={busy}
            onclick={saveStep2AndContinue}
            class="px-4 py-1.5 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12.5px] font-medium text-[#0B0C0F]"
          >
            Continue to Cloud Sync
          </button>
        {:else if step === 3}
          <button
            disabled={busy}
            onclick={saveStep3AndContinue}
            class="px-4 py-1.5 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12.5px] font-medium text-[#0B0C0F]"
          >
            Continue to Guide
          </button>
        {:else}
          <button
            disabled={busy}
            onclick={finishWizard}
            class="px-4 py-1.5 rounded-md bg-[#34C77B] hover:bg-[#2DB86E] text-[12.5px] font-medium text-[#0B0C0F]"
          >
            Finish Setup &amp; Open Dashboard
          </button>
        {/if}
      </div>
    </div>
  </div>
</div>
