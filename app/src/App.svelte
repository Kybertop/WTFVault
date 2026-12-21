<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import type {
    AccountSummary,
    AddOnsScanResult,
    AppBootstrapState,
    RestoreOptions,
    RollbackReceipt,
    SyncDiff,
    SyncProgress,
  } from "./lib/types";
  import {
    compareWithCloud,
    discoverAllAccounts,
    getAppState,
    isTauriRuntime,
    listRollbacks,
    renameAccount,
    runBackup,
    runRestore,
    setMainAccount,
    scanFlavorAddons,
    undoRollback,
  } from "./lib/api";
  import Titlebar from "./components/Titlebar.svelte";
  import Sidebar, { type NavView } from "./components/Sidebar.svelte";
  import AccountOverview from "./components/AccountOverview.svelte";
  import AddonsView from "./components/AddonsView.svelte";
  import SettingsTreeBrowser from "./components/SettingsTreeBrowser.svelte";
  import SyncModal from "./components/SyncModal.svelte";
  import RollbacksView from "./components/RollbacksView.svelte";
  import SettingsView from "./components/SettingsView.svelte";
  import PopoutView from "./components/PopoutView.svelte";
  import OnboardingWizard from "./components/OnboardingWizard.svelte";

  const isPopoutRoute =
    typeof window !== "undefined" &&
    new URLSearchParams(window.location.search).get("view") === "popout";

  let bootstrap = $state<AppBootstrapState | null>(null);
  let accounts = $state<AccountSummary[]>([]);
  let selectedKey = $state<string | null>(null);
  let activeView = $state<NavView>("overview");
  let addonsScan = $state<AddOnsScanResult | null>(null);
  let rollbacks = $state<RollbackReceipt[]>([]);
  let initialTreeRelPath = $state<string | null>(null);
  let activeDiff = $state<SyncDiff | null>(null);
  let busy = $state(false);
  let banner = $state<{ tone: "emerald" | "crimson"; text: string } | null>(null);
  let showWizard = $state(false);
  let syncProgress = $state<SyncProgress | null>(null);

  let selectedAccount = $derived(
    accounts.find((a) => a.flavor + "::" + a.account_id === selectedKey) ?? null
  );

  let cloudProviderLabel = $derived(
    bootstrap?.config.active_cloud_provider === "mega"
      ? "MEGA"
      : bootstrap?.config.active_cloud_provider === "google_drive"
        ? "Google Drive"
        : "Local Folder"
  );

  let headerStatus = $derived.by((): {
    label: string;
    tone: "emerald" | "blue" | "amber" | "crimson" | "muted";
  } => {
    if (syncProgress) {
      const pct = Math.round(syncProgress.percent);
      const eta =
        syncProgress.eta_seconds !== null && syncProgress.eta_seconds > 0
          ? " - " + syncProgress.eta_seconds + "s"
          : "";
      switch (syncProgress.phase) {
        case "queued":
          return { label: "Waiting for WoW to close...", tone: "amber" };
        case "downloading":
          return { label: "Downloading " + pct + "%" + eta, tone: "blue" };
        case "verifying":
          return { label: "Verifying archive...", tone: "blue" };
        case "rollback":
          return { label: "Saving rollback...", tone: "blue" };
        case "applying":
          return { label: "Applying files...", tone: "blue" };
        case "scanning":
        case "packing":
          return { label: "Preparing backup...", tone: "blue" };
        case "uploading":
          return { label: "Uploading " + pct + "%" + eta, tone: "blue" };
        case "done":
          return { label: "Synced", tone: "emerald" };
        case "error":
          return { label: "Sync error", tone: "crimson" };
      }
    }
    if (busy) return { label: "Working...", tone: "blue" };
    if (selectedKey && bootstrap?.config.account_sync_states[selectedKey]) {
      return { label: "Synced", tone: "emerald" };
    }
    return {
      label: "Ready",
      tone: bootstrap?.running_wow_process
        ? "amber"
        : bootstrap?.cloud_auth.connected
          ? "emerald"
          : "muted",
    };
  });

  async function refreshAll() {
    const [bs, accs, rbs] = await Promise.all([
      getAppState(),
      discoverAllAccounts(),
      listRollbacks(),
    ]);
    bootstrap = bs;
    if (!bs.config.onboarding_completed) {
      showWizard = true;
    }
    accounts = accs;
    rollbacks = rbs;
    if (!selectedKey && accs.length > 0) {
      const mainKey = bs.config.main_account_key;
      const hasMain = mainKey && accs.some((a) => a.flavor + "::" + a.account_id === mainKey);
      selectedKey = hasMain && mainKey ? mainKey : accs[0].flavor + "::" + accs[0].account_id;
    }
    const sel = accs.find((a) => a.flavor + "::" + a.account_id === selectedKey);
    if (sel) {
      addonsScan = await scanFlavorAddons(sel.flavor).catch(() => null);
    }
  }

  async function handleSelectAccount(flavor: string, accountId: string) {
    selectedKey = flavor + "::" + accountId;
    initialTreeRelPath = null;
    addonsScan = await scanFlavorAddons(flavor).catch(() => null);
  }

  async function handleSetMainAccount(key: string | null) {
    try {
      await setMainAccount(key);
      await refreshAll();
      banner = { tone: "emerald", text: key ? "Main account updated." : "Main account cleared." };
    } catch (e) {
      banner = { tone: "crimson", text: String(e) };
    }
  }

  async function handleRenameAccount(flavor: string, accountId: string, nickname: string) {
    await renameAccount(flavor, accountId, nickname);
    await refreshAll();
  }

  async function handleBackupNow(force = false) {
    if (!selectedAccount) return;
    busy = true;
    banner = null;
    try {
      const res = await runBackup(selectedAccount.flavor, selectedAccount.account_id, force);
      banner = {
        tone: "emerald",
        text:
          "Backup complete: " +
          res.uploaded_blobs +
          " uploaded, " +
          res.deduplicated_blobs +
          " deduplicated (" +
          res.total_files +
          " files).",
      };
      activeDiff = null;
      await refreshAll();
    } catch (e) {
      banner = { tone: "crimson", text: String(e) };
    } finally {
      busy = false;
    }
  }

  async function handleOpenCompare() {
    if (!selectedAccount) return;
    busy = true;
    banner = null;
    try {
      activeDiff = await compareWithCloud(selectedAccount.flavor, selectedAccount.account_id);
    } catch (e) {
      banner = { tone: "crimson", text: String(e) };
    } finally {
      busy = false;
    }
  }

  async function handleRestoreCloud(options: RestoreOptions, queueIfWowRunning: boolean) {
    if (!selectedAccount) return;
    busy = true;
    banner = null;
    try {
      const receipt = await runRestore(
        selectedAccount.flavor,
        selectedAccount.account_id,
        null,
        options,
        queueIfWowRunning
      );
      activeDiff = null;
      if (receipt) {
        banner = {
          tone: "emerald",
          text: "Restored " + receipt.restored_files.length + " files cleanly. Rollback ID: " + receipt.rollback_id,
        };
      } else {
        banner = {
          tone: "emerald",
          text: "Restore queued. It will run automatically as soon as World of Warcraft closes.",
        };
      }
      await refreshAll();
    } catch (e) {
      banner = { tone: "crimson", text: String(e) };
    } finally {
      busy = false;
    }
  }

  async function handleUndoRollback(rollbackId: string) {
    busy = true;
    banner = null;
    try {
      await undoRollback(rollbackId);
      banner = { tone: "emerald", text: "Rolled back local files from " + rollbackId + "." };
      await refreshAll();
    } catch (e) {
      banner = { tone: "crimson", text: String(e) };
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    if (isPopoutRoute) return;
    refreshAll();
    if (!isTauriRuntime()) return;
    const unsubs: Array<() => void> = [];
    listen<string | null>("wow-process-changed", (ev) => {
      if (bootstrap) bootstrap = { ...bootstrap, running_wow_process: ev.payload };
    }).then((u) => unsubs.push(u));
    listen("wtf-files-changed", () => {
      refreshAll();
    }).then((u) => unsubs.push(u));
    listen<SyncProgress>("sync-progress", (ev) => {
      syncProgress = ev.payload;
      if (ev.payload.phase === "done") {
        refreshAll();
      }
    }).then((u) => unsubs.push(u));
    return () => {
      for (const u of unsubs) u();
    };
  });
</script>

{#if isPopoutRoute}
  <PopoutView />
{:else if !bootstrap}
  <div class="h-screen w-screen bg-[#0B0C0F] flex items-center justify-center text-[13px] text-[#8E95A5]">
    Initializing WTFVault...
  </div>
{:else}
  <div class="h-screen w-screen flex flex-col bg-[#0B0C0F] text-[#EDEFF5] overflow-hidden">
    <Titlebar
      runningWow={bootstrap.running_wow_process}
      cloudConnected={bootstrap.cloud_auth.connected}
      syncStatusLabel={headerStatus.label}
      syncStatusTone={headerStatus.tone}
    />

    <div class="flex-1 flex min-h-0">
      <Sidebar
        {accounts}
        {selectedKey}
        mainAccountKey={bootstrap.config.main_account_key}
        syncStates={bootstrap.config.account_sync_states}
        {activeView}
        cloudAuth={bootstrap.cloud_auth}
        cloudQuota={bootstrap.cloud_quota}
        onSelectAccount={handleSelectAccount}
        onSelectView={(v) => (activeView = v)}
        onRenameAccount={handleRenameAccount}
        onSetMainAccount={handleSetMainAccount}
      />

      <main class="flex-1 flex flex-col min-w-0 min-h-0 bg-[#0B0C0F]">
        {#if banner}
          <div
            class="mx-6 mt-4 px-3.5 py-2 rounded-md border flex items-center justify-between text-[12px] {banner.tone === 'emerald'
              ? 'bg-[#34C77B]/10 border-[#34C77B]/25 text-[#34C77B]'
              : 'bg-[#E55353]/10 border-[#E55353]/25 text-[#E55353]'}"
          >
            <span>{banner.text}</span>
            <button onclick={() => (banner = null)} class="font-mono-code text-[11px] opacity-80 hover:opacity-100">
              x
            </button>
          </div>
        {/if}

        <div class="flex-1 min-h-0 overflow-y-auto">
          {#if activeView === "overview"}
            <AccountOverview
              account={selectedAccount}
              {addonsScan}
              wowRunning={Boolean(bootstrap.running_wow_process)}
              {busy}
              isMainAccount={selectedKey === bootstrap.config.main_account_key}
              syncState={selectedKey ? (bootstrap.config.account_sync_states[selectedKey] ?? null) : null}
              mainCharTemplate={selectedKey ? (bootstrap.config.main_character_per_account[selectedKey] ?? null) : null}
              onToggleMainAccount={() => handleSetMainAccount(selectedKey === bootstrap?.config.main_account_key ? null : selectedKey)}
              onRefresh={refreshAll}
              onBackupNow={() => handleBackupNow(false)}
              onOpenCompare={handleOpenCompare}
              onOpenTreeFile={(rel) => {
                initialTreeRelPath = rel;
                activeView = "tree";
              }}
            />
          {:else if activeView === "addons"}
            <AddonsView
              account={selectedAccount}
              {addonsScan}
              onOpenTreeFile={(rel) => {
                initialTreeRelPath = rel;
                activeView = "tree";
              }}
            />
          {:else if activeView === "tree"}
            <SettingsTreeBrowser
              account={selectedAccount}
              initialRelPath={initialTreeRelPath}
              wowRunning={Boolean(bootstrap.running_wow_process)}
              onMutated={refreshAll}
            />
          {:else if activeView === "rollbacks"}
            <RollbacksView
              {rollbacks}
              wowRunning={Boolean(bootstrap.running_wow_process)}
              {busy}
              onUndo={handleUndoRollback}
            />
          {:else}
            <SettingsView {bootstrap} onRefresh={refreshAll} onOpenWizard={() => (showWizard = true)} />
          {/if}
        </div>

        {#if syncProgress}
          <div class="px-5 py-2.5 border-t border-white/[0.06] bg-[#111318] flex items-center gap-4 text-[12px]">
            <div class="flex-1 min-w-0 space-y-1">
              <div class="flex items-center justify-between gap-2">
                <span class="text-[#EDEFF5] truncate">{syncProgress.message}</span>
                <div class="flex items-center gap-3 text-[11px] font-mono-code text-[#8E95A5] tabular-nums shrink-0">
                  {#if syncProgress.speed_bytes_per_sec > 0}
                    <span>{(syncProgress.speed_bytes_per_sec / (1024 * 1024)).toFixed(1)} MB/s</span>
                  {/if}
                  {#if syncProgress.eta_seconds !== null && syncProgress.phase !== "done"}
                    <span>ETA ~{syncProgress.eta_seconds}s</span>
                  {/if}
                  <span class="{syncProgress.phase === 'error' ? 'text-[#E55353]' : syncProgress.phase === 'done' ? 'text-[#34C77B]' : syncProgress.phase === 'queued' ? 'text-[#E5A93B]' : 'text-[#5B8DEF]'} font-semibold">
                    {syncProgress.phase === "queued" ? "QUEUED" : Math.round(syncProgress.percent) + "%"}
                  </span>
                </div>
              </div>
              <div class="h-1.5 w-full rounded-full bg-white/[0.06] overflow-hidden">
                <div
                  class="h-full rounded-full transition-all duration-200 {syncProgress.phase === 'error'
                    ? 'bg-[#E55353]'
                    : syncProgress.phase === 'done'
                      ? 'bg-[#34C77B]'
                      : 'bg-[#5B8DEF]'}"
                  style="width: {Math.min(100, Math.max(0, syncProgress.percent))}%"
                ></div>
              </div>
            </div>
            {#if syncProgress.phase === "done" || syncProgress.phase === "error"}
              <button
                onclick={() => (syncProgress = null)}
                class="text-[11px] font-mono-code text-[#8E95A5] hover:text-[#EDEFF5]"
              >
                Dismiss
              </button>
            {/if}
          </div>
        {/if}
      </main>
    </div>

    {#if showWizard && bootstrap}
      <OnboardingWizard
        {bootstrap}
        {accounts}
        onRefresh={refreshAll}
        onComplete={async () => {
          showWizard = false;
          await refreshAll();
        }}
      />
    {/if}

    {#if activeDiff}
      <SyncModal
        diff={activeDiff}
        wowRunning={Boolean(bootstrap.running_wow_process)}
        defaultConfigMode={bootstrap.config.default_config_restore_mode}
        addonsSyncMode={bootstrap.config.addons_sync_mode}
        {cloudProviderLabel}
        {syncProgress}
        {busy}
        onClose={() => (activeDiff = null)}
        onUploadLocal={(force) => handleBackupNow(force)}
        onRestoreCloud={handleRestoreCloud}
      />
    {/if}
  </div>
{/if}
