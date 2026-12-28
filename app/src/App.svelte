<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import type {
    AccountSummary,
    AddOnsScanResult,
    AppBootstrapState,
    BackupOptions,
    RestoreOptions,
    RollbackReceipt,
    SyncConfirmationPayload,
    SyncDiff,
    SyncProgress,
    UpdateInfo,
    UpdateProgress,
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
    updateSettings,
    checkForUpdate,
    installUpdateAndRelaunch,
    syncCloudSettings,
  } from "./lib/api";
  import MediaSettings from "./components/MediaSettings.svelte";
  import GameLauncher from "./components/GameLauncher.svelte";
  import Titlebar from "./components/Titlebar.svelte";
  import Sidebar, { type NavView } from "./components/Sidebar.svelte";
  import TransferDialog from "./components/TransferDialog.svelte";
  import AccountOverview from "./components/AccountOverview.svelte";
  import CloudHistory from "./components/CloudHistory.svelte";
  import MountsView from "./components/MountsView.svelte";
  import AddonsView from "./components/AddonsView.svelte";
  import SettingsTreeBrowser from "./components/SettingsTreeBrowser.svelte";
  import SyncModal from "./components/SyncModal.svelte";
  import BackupModal from "./components/BackupModal.svelte";
  import RollbacksView from "./components/RollbacksView.svelte";
  import SettingsView from "./components/SettingsView.svelte";
  import ChangelogView from "./components/ChangelogView.svelte";
  import ArmoryModal from "./components/ArmoryModal.svelte";
  import NameCheckView from "./components/NameCheckView.svelte";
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
  let showBackupModal = $state(false);
  let armoryTarget = $state<{ region: string; realm: string; name: string } | null>(null);
  let busy = $state(false);
  let refreshing = $state(false);
  let startupSettingsPulled = false;
  let banner = $state<{ tone: "emerald" | "crimson"; text: string } | null>(null);
  let transferSource = $state<AccountSummary | null>(null);
  let showMedia = $state(false);
  let showLauncher = $state(false);
  let showWizard = $state(false);
  let syncProgress = $state<SyncProgress | null>(null);
  let pendingConfirmation = $state<SyncConfirmationPayload | null>(null);
  let updateAvailable = $state<UpdateInfo | null>(null);
  let updateProgress = $state<UpdateProgress | null>(null);
  let startupUpdateChecked = false;
  let installingUpdate = $state(false);
  let updateBlocked = $derived(busy || installingUpdate || !!transferSource ||
    !!pendingConfirmation || (!!syncProgress && syncProgress.phase !== "done"));

  async function installDesktopUpdate(info: UpdateInfo, automatic = false) {
    if (updateBlocked) return;
    installingUpdate = true;
    try {
      await installUpdateAndRelaunch(info, automatic);
    } catch (err) {
      banner = { tone: "crimson", text: (automatic ? "Auto-update failed: " : "") + String(err) };
    } finally {
      installingUpdate = false;
    }
  }

  let selectedAccount = $derived(
    accounts.find((a) => a.flavor + "::" + a.account_id === selectedKey) ?? null
  );

  let showMounts = $derived(selectedAccount?.mounto_installed === true);
  $effect(() => {
    if (activeView === "mounts" && !showMounts) activeView = "overview";
  });

  let addonsFolderBytes = $derived(
    addonsScan ? addonsScan.addons.reduce((acc, a) => acc + a.total_bytes, 0) : 0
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
        case "cleaning":
          return { label: "Cleaning old cloud files...", tone: "blue" };
        case "done":
          return { label: "Last sync saved", tone: "emerald" };
        case "error":
          return { label: "Sync error", tone: "crimson" };
      }
    }
    if (busy) return { label: "Working...", tone: "blue" };
    if (pendingConfirmation) return { label: "Out of sync", tone: "amber" };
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
    if (bs.companion_updates?.length) {
      const failed = bs.companion_updates.some(s => s.includes("update failed"));
      banner = {
        tone: failed ? "crimson" : "emerald",
        text: bs.companion_updates.join(" ") + (failed ? " Retry with Refresh." :
          bs.running_wow_process ? " Use /reload in each WoW window after combat." : "")
      };
    }
    if (!bs.config.onboarding_completed) {
      showWizard = true;
    }
    let settingsPull: Promise<void> | undefined;
    if (!startupSettingsPulled && bs.cloud_auth.connected && isTauriRuntime()) {
      startupSettingsPulled = true;
      settingsPull = syncCloudSettings()
        .then(async (merged) => {
          if (merged) await refreshAll();
        })
        .catch(() => {});
    }
    if (!startupUpdateChecked && isTauriRuntime()) {
      startupUpdateChecked = true;
      checkForUpdate()
        .then(async (info) => {
          await settingsPull;
          if (info.update_available) {
            updateAvailable = info;
            if (bootstrap?.config.auto_update_enabled && !showWizard) {
              await installDesktopUpdate(info, true);
            }
          }
        })
        .catch(() => {});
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

  async function handleManualRefresh() {
    if (refreshing) return;
    refreshing = true;
    try {
      if (bootstrap?.cloud_auth.connected && isTauriRuntime()) {
        await syncCloudSettings().catch(() => false);
      }
      await refreshAll();
    } finally {
      refreshing = false;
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

  async function backupBatch(targets:AccountSummary[],mode:BackupOptions["mode"]) {
    if (busy || !targets.length) return;
    showBackupModal=false;
    busy=true;
    const skipped:string[]=[];
    try {
      for (const [i,acc] of targets.entries()) {
        const label=acc.nickname||acc.account_id;
        banner={tone:"emerald",text:"Backup "+(i+1)+" / "+targets.length+" · "+label};
        try {
          const diff=await compareWithCloud(acc.flavor,acc.account_id);
          if(diff.guard_alert || diff.state==="conflict" || diff.state==="cloud_ahead" ||
            (diff.state==="local_ahead" && diff.removed_files.length>0)) throw new Error("review changes");
          if(diff.state==="in_sync" && diff.local_hash!==diff.cloud_hash) continue;
          await runBackup(acc.flavor,acc.account_id,{mode,force_overwrite:false,clean_replace:false,prune_other_accounts:[]});
        } catch(e) {skipped.push(label+" ("+String(e).slice(0,90)+")");}
      }
      await refreshAll();
      banner={tone:skipped.length?"crimson":"emerald",text:(targets.length-skipped.length)+" / "+targets.length+" accounts backed up or current."+(skipped.length?" Review: "+skipped.join(", "):"")};
    } finally {busy=false;syncProgress=null;}
  }

  async function handleExecuteBackup(options: BackupOptions) {
    if (!selectedAccount) return;
    showBackupModal = false;
    busy = true;
    banner = null;
    try {
      const res = await runBackup(selectedAccount.flavor, selectedAccount.account_id, options);
      const cleanupParts: string[] = [];
      if ((res.pruned_blobs ?? 0) > 0) {
        cleanupParts.push((res.pruned_blobs ?? 0) + " old bundle(s) deleted");
      }
      if ((res.pruned_accounts ?? 0) > 0) {
        cleanupParts.push((res.pruned_accounts ?? 0) + " old account(s) removed");
      }
      const cleanupSuffix = cleanupParts.length > 0 ? " - " + cleanupParts.join(", ") : "";
      banner = {
        tone: "emerald",
        text:
          "Backup complete: " +
          res.uploaded_blobs +
          " uploaded, " +
          res.deduplicated_blobs +
          " deduplicated (" +
          res.total_files +
          " files" +
          cleanupSuffix +
          ").",
      };
      activeDiff = null;
      pendingConfirmation = null;
      await refreshAll();
    } catch (e) {
      syncProgress = null;
      banner = { tone: "crimson", text: String(e) };
    } finally {
      busy = false;
    }
  }

  async function handleBackupNow(force = false) {
    if (!selectedAccount) return;
    const includeAddons = Boolean(bootstrap?.config.backup_scope.addons_files);
    await handleExecuteBackup({
      mode: includeAddons ? "settings_and_addons" : "settings_only",
      force_overwrite: force,
      clean_replace: false,
      prune_other_accounts: [],
    });
  }

  async function handleToggleIncludeAddons(enabled: boolean) {
    if (!bootstrap) return;
    busy = true;
    try {
      await updateSettings({
        backup_scope: {
          ...bootstrap.config.backup_scope,
          addons_files: enabled,
        },
        addons_sync_mode: enabled ? "full_mirror" : "hybrid",
      });
      await refreshAll();
      if (selectedAccount) {
        activeDiff = await compareWithCloud(selectedAccount.flavor, selectedAccount.account_id);
      }
    } catch (e) {
      banner = { tone: "crimson", text: String(e) };
    } finally {
      busy = false;
    }
  }

  async function handleReviewConfirmation() {
    if (!pendingConfirmation) return;
    const { flavor, account_id } = pendingConfirmation;
    selectedKey = flavor + "::" + account_id;
    pendingConfirmation = null;
    busy = true;
    try {
      activeDiff = await compareWithCloud(flavor, account_id);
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
        queueIfWowRunning,
        activeDiff
      );
      activeDiff = null;
      pendingConfirmation = null;
      if (receipt) {
        const skipped = receipt.skipped_locked_files?.length ?? 0;
        banner = {
          tone: "emerald",
          text:
            skipped > 0
              ? "Restored " +
                receipt.restored_files.length +
                " files (" +
                skipped +
                " locked while WoW was open - type /reload or restart WoW). Rollback ID: " +
                receipt.rollback_id
              : "Restored " +
                receipt.restored_files.length +
                " files cleanly. Rollback ID: " +
                receipt.rollback_id,
        };
      } else {
        banner = {
          tone: "emerald",
          text: "Restore queued. It will run automatically as soon as World of Warcraft closes.",
        };
      }
      await refreshAll();
    } catch (e) {
      syncProgress = null;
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
    listen("tray-sync-requested", () => {
      if (!busy && !showWizard && !activeDiff) handleOpenCompare();
    }).then((u) => unsubs.push(u));
    listen<string | null>("wow-process-changed", (ev) => {
      if (bootstrap && bootstrap.running_wow_process !== ev.payload) bootstrap = { ...bootstrap, running_wow_process: ev.payload };
    }).then((u) => unsubs.push(u));
    listen<string>("wow-resize-error", ev => {
      banner = { tone: "crimson", text: ev.payload };
    }).then(u => unsubs.push(u));
    listen("wtf-files-changed", () => {
      refreshAll();
    }).then((u) => unsubs.push(u));
    listen<SyncProgress>("sync-progress", (ev) => {
      if (ev.payload.phase === "error") {
        syncProgress = null;
        banner = { tone: "crimson", text: ev.payload.message };
        return;
      }
      syncProgress = ev.payload;
      if (ev.payload.phase === "done") {
        refreshAll();
      }
    }).then((u) => unsubs.push(u));
    listen<SyncConfirmationPayload>("sync-confirmation-needed", (ev) => {
      pendingConfirmation = ev.payload;
    }).then((u) => unsubs.push(u));
    listen<UpdateProgress>("update-progress", (ev) => {
      updateProgress = ev.payload.phase === "error" ? null : ev.payload;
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
      appVersion={bootstrap.app_version}
      runningWow={bootstrap.running_wow_process}
      cloudConnected={bootstrap.cloud_auth.connected}
      syncStatusLabel={headerStatus.label}
      syncStatusTone={headerStatus.tone}
      {refreshing}
      onMedia={() => showMedia = true}
      onPlay={() => showLauncher = true}
      onRefresh={handleManualRefresh}
      onOpenChangelog={() => (activeView = "changelog")}
    />

    {#if showMedia}<MediaSettings root={bootstrap.config.wow_root} close={() => showMedia = false} />{/if}
    {#if showLauncher}
      <GameLauncher
        flavors={bootstrap.flavors}
        preferred={selectedAccount?.flavor}
        running={Boolean(bootstrap.running_wow_process)}
        pending={pendingConfirmation}
        blocked={busy || !!updateProgress || (!!syncProgress && syncProgress.phase !== "done")}
        close={() => showLauncher = false}
        review={handleReviewConfirmation}
        launched={(message) => banner = { tone: "emerald", text: message }}
      />
    {/if}
    <div class="flex-1 flex min-h-0">
      <Sidebar
        {showMounts}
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
        {#if updateProgress}
          <div class="mx-6 mt-4 px-3.5 py-2.5 rounded-md border bg-[#5B8DEF]/10 border-[#5B8DEF]/35 text-[#EDEFF5] text-[12px] space-y-1.5">
            <div class="flex items-center justify-between gap-3">
              <span>{updateProgress.message}</span>
              <span class="font-mono-code text-[11px] text-[#5B8DEF] tabular-nums">{Math.round(updateProgress.percent)}%</span>
            </div>
            <div class="h-1.5 w-full rounded-full bg-white/[0.08] overflow-hidden">
              <div class="h-full rounded-full bg-[#5B8DEF] transition-all duration-200" style="width: {Math.min(100, Math.max(0, updateProgress.percent))}%"></div>
            </div>
          </div>
        {:else if updateAvailable && updateAvailable.update_available}
          <div class="mx-6 mt-4 px-3.5 py-2 rounded-md border bg-[#5B8DEF]/10 border-[#5B8DEF]/35 text-[#EDEFF5] flex items-center justify-between gap-3 text-[12px]">
            <span>WTFVault v{updateAvailable.latest_version} is available. {bootstrap.running_wow_process ? "Only WTFVault will restart. WoW stays open." : ""}</span>
            <div class="flex items-center gap-2 shrink-0">
              <button
                disabled={updateBlocked}
                onclick={() => updateAvailable && installDesktopUpdate(updateAvailable)}
                class="px-2.5 py-1 rounded bg-[#5B8DEF] hover:bg-[#4C7FE2] text-[#0B0C0F] font-medium text-[11.5px]"
              >
                {installingUpdate ? "Updating…" : "Update Now"}
              </button>
              <button onclick={() => (updateAvailable = null)} class="font-mono-code text-[11px] text-[#8E95A5] hover:text-[#EDEFF5]">
                x
              </button>
            </div>
          </div>
        {/if}

        {#if pendingConfirmation}
          <div class="mx-6 mt-4 px-3.5 py-2 rounded-md border bg-[#E5A93B]/10 border-[#E5A93B]/35 text-[#E5A93B] flex items-center justify-between gap-3 text-[12px]">
            <span>{pendingConfirmation.summary}</span>
            <div class="flex items-center gap-2 shrink-0">
              <button
                onclick={handleReviewConfirmation}
                class="px-2.5 py-1 rounded bg-[#E5A93B] hover:bg-[#d69b2e] text-[#0B0C0F] font-semibold text-[11.5px]"
              >
                Review &amp; Confirm
              </button>
              <button onclick={() => (pendingConfirmation = null)} class="font-mono-code text-[11px] opacity-80 hover:opacity-100">
                Dismiss
              </button>
            </div>
          </div>
        {/if}

        {#if banner}
          <div
            class="mx-6 mt-4 px-3.5 py-2 rounded-md border flex items-center justify-between text-[12px] {banner.tone === 'emerald'
              ? 'bg-[#34C77B]/10 border-[#34C77B]/25 text-[#34C77B]'
              : 'bg-[#E55353]/10 border-[#E55353]/25 text-[#E55353]'}"
          >
            <span class="max-h-24 overflow-auto break-words">{banner.text}</span>
            <button onclick={() => (banner = null)} class="font-mono-code text-[11px] opacity-80 hover:opacity-100">
              x
            </button>
          </div>
        {/if}

        <div class="flex-1 min-h-0 overflow-y-auto">
          {#if activeView === "overview"}
            {#if bootstrap.cloud_auth.connected && bootstrap.config.wow_root}
              <CloudHistory disabled={busy || Boolean(bootstrap.running_wow_process)} retention={bootstrap.config.rollback_retention} refresh={refreshAll} />
            {/if}
            {#key selectedKey}
            <AccountOverview
              account={selectedAccount}
              {addonsScan}
              wowRunning={Boolean(bootstrap.running_wow_process)}
              {busy}
              isMainAccount={selectedKey === bootstrap.config.main_account_key}
              syncState={selectedKey ? (bootstrap.config.account_sync_states[selectedKey] ?? null) : null}
              mainCharTemplate={selectedKey ? (bootstrap.config.main_character_per_account[selectedKey] ?? null) : null}
              onToggleMainAccount={() => handleSetMainAccount(selectedKey === bootstrap?.config.main_account_key ? null : selectedKey)}
              onRefresh={handleManualRefresh}
              onBackupNow={() => (showBackupModal = true)}
              onTransfer={accounts.some(a => a.flavor === selectedAccount?.flavor && a.account_id !== selectedAccount?.account_id)
                ? () => transferSource = selectedAccount : undefined}
              onOpenCompare={handleOpenCompare}
              onOpenTreeFile={(rel) => {
                initialTreeRelPath = rel;
                activeView = "tree";
              }}
              onOpenArmory={(region, realm, name) => {
                armoryTarget = { region, realm, name };
              }}
            />
            {/key}
          {:else if activeView === "mounts" && showMounts}
            <MountsView account={selectedAccount} inspect={(path)=>{initialTreeRelPath=path;activeView="tree";}} />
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
            {#key selectedKey}
            <SettingsTreeBrowser
              account={selectedAccount}
              initialRelPath={initialTreeRelPath}
              wowRunning={Boolean(bootstrap.running_wow_process)}
              onMutated={refreshAll}
            />
            {/key}

          {:else if activeView === "namecheck"}
            <NameCheckView
              {accounts}
              onInspectCharacter={(region, realm, name) => {
                armoryTarget = { region, realm, name };
              }}
            />
          {:else if activeView === "rollbacks"}
            <RollbacksView
              {rollbacks}
              wowRunning={Boolean(bootstrap.running_wow_process)}
              {busy}
              onUndo={handleUndoRollback}
            />
          {:else if activeView === "changelog"}
            <ChangelogView />
          {:else}
            <SettingsView {bootstrap} {addonsFolderBytes} onRefresh={refreshAll} onOpenWizard={() => (showWizard = true)} />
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

    {#if armoryTarget}
      <ArmoryModal
        initialRegion={armoryTarget.region}
        initialRealm={armoryTarget.realm}
        initialName={armoryTarget.name}
        onClose={() => (armoryTarget = null)}
      />
    {/if}

    {#if transferSource && bootstrap}
      <TransferDialog source={transferSource} {accounts} mains={bootstrap.config.main_character_per_account}
        running={Boolean(bootstrap.running_wow_process)}
        close={() => transferSource = null}
        done={label => {
          transferSource = null;
          banner = { tone: "emerald", text: "Settings copied to " + label + ". Undo in Rollback History." };
          refreshAll();
        }} />
    {/if}

    {#if showBackupModal && selectedAccount}
      <BackupModal
        {accounts}
        onBatch={backupBatch}
        account={selectedAccount}
        {cloudProviderLabel}
        {busy}
        onClose={() => (showBackupModal = false)}
        onStartBackup={handleExecuteBackup}
        onOpenCompare={() => {
          showBackupModal = false;
          handleOpenCompare();
        }}
      />
    {/if}

    {#if activeDiff}
      <SyncModal
        diff={activeDiff}
        wowRunning={Boolean(bootstrap.running_wow_process)}
        defaultConfigMode={bootstrap.config.default_config_restore_mode}
        addonsSyncMode={bootstrap.config.addons_sync_mode}
        includeAddonsFiles={bootstrap.config.backup_scope.addons_files}
        {addonsFolderBytes}
        {cloudProviderLabel}
        {syncProgress}
        {busy}
        onClose={() => (activeDiff = null)}
        onToggleIncludeAddons={handleToggleIncludeAddons}
        onUploadLocal={(review) => {
          if (review) {
            activeDiff = null;
            showBackupModal = true;
            return Promise.resolve();
          }
          return handleBackupNow(false);
        }}
        onRestoreCloud={handleRestoreCloud}
      />
    {/if}
  </div>
{/if}
