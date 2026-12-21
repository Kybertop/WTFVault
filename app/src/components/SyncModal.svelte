<script lang="ts">
  import type { ConfigWtfRestoreMode, RestoreOptions, SyncDiff, SyncProgress } from "../lib/types";
  import { formatBytes, formatTimestamp } from "../lib/format";

  let {
    diff,
    wowRunning = false,
    defaultConfigMode = "portable_only",
    addonsSyncMode = "hybrid",
    includeAddonsFiles = true,
    addonsFolderBytes = 0,
    cloudProviderLabel = "MEGA",
    syncProgress = null,
    busy = false,
    onClose,
    onToggleIncludeAddons,
    onUploadLocal,
    onRestoreCloud,
  }: {
    diff: SyncDiff;
    wowRunning: boolean;
    defaultConfigMode: ConfigWtfRestoreMode;
    addonsSyncMode: "hybrid" | "full_mirror";
    includeAddonsFiles: boolean;
    addonsFolderBytes: number;
    cloudProviderLabel: string;
    syncProgress: SyncProgress | null;
    busy: boolean;
    onClose: () => void;
    onToggleIncludeAddons: (enabled: boolean) => Promise<void>;
    onUploadLocal: (force: boolean) => Promise<void>;
    onRestoreCloud: (options: RestoreOptions, queueIfWowRunning: boolean) => Promise<void>;
  } = $props();

  let configMode = $state<ConfigWtfRestoreMode>("portable_only");
  let overrideServerSync = $state(false);
  let restoreAddons = $state(true);
  let showChangedAddons = $state(false);
  let showRestoreOptions = $state(false);

  $effect(() => {
    configMode = defaultConfigMode;
  });

  let hasCloudBackup = $derived(Boolean(diff.cloud_hash));
  let sourcePcName = $derived(diff.cloud_source_machine ?? "Cloud");
  let cloudFileCount = $derived(diff.cloud_saved_vars_count ?? 0);

  let recommendDownload = $derived(
    hasCloudBackup &&
      (Boolean(diff.guard_alert) ||
        diff.state === "cloud_ahead" ||
        cloudFileCount > diff.local_saved_vars_count)
  );

  let recommendUpload = $derived(
    !diff.guard_alert &&
      (!hasCloudBackup ||
        diff.state === "no_cloud_snapshot" ||
        diff.state === "local_ahead")
  );

  let shrinkPercent = $derived(
    cloudFileCount > 0 && diff.local_saved_vars_count < cloudFileCount
      ? Math.round(((cloudFileCount - diff.local_saved_vars_count) / cloudFileCount) * 100)
      : 0
  );

  let modalProgress = $derived(
    syncProgress && syncProgress.account_key === diff.flavor + "::" + diff.account_id
      ? syncProgress
      : null
  );

  function phaseLabel(phase: string): string {
    switch (phase) {
      case "queued":
        return "QUEUED";
      case "downloading":
        return "DOWNLOADING";
      case "verifying":
        return "VERIFYING";
      case "rollback":
        return "SAVING ROLLBACK";
      case "applying":
        return "APPLYING FILES";
      case "scanning":
        return "SCANNING";
      case "packing":
        return "PACKING";
      case "uploading":
        return "UPLOADING";
      case "done":
        return "COMPLETE";
      case "error":
        return "ERROR";
      default:
        return phase.toUpperCase();
    }
  }

  let fullAddonsEnabled = $derived(includeAddonsFiles && addonsSyncMode === "full_mirror");

  function currentOptions(forceWhileWowRunning = false): RestoreOptions {
    return {
      config_wtf_mode: configMode,
      override_blizzard_server_sync: overrideServerSync,
      restore_addons: restoreAddons,
      rollback_retention: 5,
      force_while_wow_running: forceWhileWowRunning,
    };
  }
</script>

<div class="fixed inset-0 z-50 bg-black/75 flex items-center justify-center p-5">
  <div class="w-full max-w-[820px] rounded-xl bg-[#111318] border border-white/[0.08] shadow-2xl overflow-hidden flex flex-col max-h-[88vh]">
    <!-- Header -->
    <div class="px-5 py-3.5 border-b border-white/[0.06] flex items-center justify-between shrink-0">
      <div>
        <h2 class="text-[15px] font-semibold text-[#EDEFF5]">Sync &amp; Restore</h2>
        <div class="text-[11.5px] font-mono-code text-[#8E95A5]">
          {diff.flavor} / {diff.account_id} - {diff.state.replaceAll("_", " ")}
        </div>
      </div>
      <button
        onclick={onClose}
        class="px-2.5 py-1 rounded text-[12px] text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-[#1D212B]"
      >
        Close
      </button>
    </div>

    <div class="p-5 space-y-4 overflow-y-auto">
      <!-- Compact 1-line WoW Running Banner -->
      {#if wowRunning}
        <div class="px-3.5 py-2.5 rounded-lg bg-[#E5A93B]/10 border border-[#E5A93B]/30 text-[12px] text-[#E5A93B] flex items-center gap-2">
          <span class="w-1.5 h-1.5 rounded-full bg-[#E5A93B] shrink-0"></span>
          <span>World of Warcraft is open - close WoW to restore now, or click Queue Download below to restore automatically when WoW closes.</span>
        </div>
      {/if}

      <!-- Live Progress Panel inside Modal -->
      {#if modalProgress}
        <div
          class="p-3.5 rounded-lg border space-y-2 {modalProgress.phase === 'error'
            ? 'bg-[#E55353]/10 border-[#E55353]/35'
            : modalProgress.phase === 'done'
              ? 'bg-[#34C77B]/10 border-[#34C77B]/35'
              : modalProgress.phase === 'queued'
                ? 'bg-[#E5A93B]/10 border-[#E5A93B]/30'
                : 'bg-[#161920] border-[#5B8DEF]/35'}"
        >
          <div class="flex items-center justify-between gap-3 text-[12px]">
            <div class="flex items-center gap-2 min-w-0">
              <span
                class="px-1.5 py-0.5 rounded font-mono-code text-[10px] font-semibold tracking-wide shrink-0 {modalProgress.phase === 'error'
                  ? 'bg-[#E55353]/20 text-[#E55353]'
                  : modalProgress.phase === 'done'
                    ? 'bg-[#34C77B]/20 text-[#34C77B]'
                    : modalProgress.phase === 'queued'
                      ? 'bg-[#E5A93B]/20 text-[#E5A93B]'
                      : 'bg-[#5B8DEF]/20 text-[#5B8DEF]'}"
              >
                {phaseLabel(modalProgress.phase)}
              </span>
              <span class="text-[#EDEFF5] truncate">{modalProgress.message}</span>
            </div>
            <div class="flex items-center gap-2.5 text-[11px] font-mono-code text-[#8E95A5] tabular-nums shrink-0">
              {#if modalProgress.speed_bytes_per_sec > 0}
                <span>{(modalProgress.speed_bytes_per_sec / (1024 * 1024)).toFixed(1)} MB/s</span>
              {/if}
              {#if modalProgress.eta_seconds !== null && modalProgress.phase !== "done" && modalProgress.phase !== "queued"}
                <span>ETA ~{modalProgress.eta_seconds}s</span>
              {/if}
              {#if modalProgress.phase !== "queued"}
                <span
                  class="font-semibold {modalProgress.phase === 'error'
                    ? 'text-[#E55353]'
                    : modalProgress.phase === 'done'
                      ? 'text-[#34C77B]'
                      : 'text-[#5B8DEF]'}"
                >
                  {Math.round(modalProgress.percent)}%
                </span>
              {/if}
            </div>
          </div>
          {#if modalProgress.phase !== "queued"}
            <div class="h-1.5 w-full rounded-full bg-white/[0.06] overflow-hidden">
              <div
                class="h-full rounded-full transition-all duration-200 {modalProgress.phase === 'error'
                  ? 'bg-[#E55353]'
                  : modalProgress.phase === 'done'
                    ? 'bg-[#34C77B]'
                    : 'bg-[#5B8DEF]'}"
                style="width: {Math.min(100, Math.max(0, modalProgress.percent))}%"
              ></div>
            </div>
          {/if}
        </div>
      {/if}

      <!-- Two Directional Action Cards Side-by-Side -->
      <div class="grid grid-cols-1 md:grid-cols-2 gap-3.5">
        <!-- CARD 1: Cloud -> This PC (Download Backup) -->
        <div
          class="rounded-lg p-4 flex flex-col justify-between gap-3.5 bg-[#161920] border {recommendDownload
            ? 'border-[#5B8DEF]/55 shadow-[0_0_0_1px_rgba(91,141,239,0.18)]'
            : 'border-white/[0.07]'}"
        >
          <div class="space-y-2.5">
            <div class="flex items-center justify-between gap-2">
              <div class="flex items-center gap-2">
                <svg class="w-4 h-4 text-[#5B8DEF] shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75">
                  <path d="M12 3v12m0 0l-4-4m4 4l4-4" />
                  <path d="M4 17v2a2 2 0 002 2h12a2 2 0 002-2v-2" />
                </svg>
                <span class="text-[13.5px] font-semibold text-[#EDEFF5]">Cloud -&gt; This PC</span>
              </div>
              {#if recommendDownload}
                <span class="px-2 py-0.5 rounded bg-[#5B8DEF]/15 border border-[#5B8DEF]/35 text-[10.5px] font-medium text-[#5B8DEF]">
                  Recommended
                </span>
              {:else}
                <span class="text-[11px] text-[#8E95A5]">Download Backup</span>
              {/if}
            </div>

            <p class="text-[12px] text-[#8E95A5] leading-relaxed">
              {#if hasCloudBackup}
                Downloads backup from <span class="text-[#EDEFF5]">{sourcePcName}</span> and replaces WTF files on this PC (creates an automatic rollback first).
              {:else}
                No backup found on {cloudProviderLabel} for this account yet.
              {/if}
            </p>

            {#if hasCloudBackup}
              <div class="grid grid-cols-2 gap-x-3 gap-y-1 pt-1 text-[11.5px] text-[#8E95A5] tabular-nums">
                <div>Source PC: <span class="text-[#EDEFF5]">{sourcePcName}</span></div>
                <div>Files: <span class="text-[#EDEFF5]">{diff.cloud_saved_vars_count}</span></div>
                <div class="col-span-2">Uploaded: <span class="text-[#EDEFF5]">{formatTimestamp(diff.cloud_timestamp_utc)}</span></div>
                <div>Size: <span class="text-[#EDEFF5]">{formatBytes(diff.cloud_bytes)}</span></div>
              </div>
            {/if}
          </div>

          <div class="space-y-2">
            <button
              disabled={busy || !hasCloudBackup}
              onclick={() => onRestoreCloud(currentOptions(false), wowRunning)}
              class="w-full py-2.5 px-3 rounded-md text-[12.5px] font-medium transition-colors disabled:opacity-45 {recommendDownload
                ? 'bg-[#5B8DEF] hover:bg-[#4C7FE2] text-[#0B0C0F] font-semibold'
                : 'bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.1] text-[#EDEFF5]'}"
            >
              {#if !hasCloudBackup}
                No Cloud Backup Available
              {:else if wowRunning}
                Queue Download (Runs when WoW closes)
              {:else}
                Download Cloud Backup to This PC
              {/if}
            </button>

            {#if wowRunning && hasCloudBackup}
              <button
                disabled={busy}
                onclick={() => onRestoreCloud(currentOptions(true), false)}
                class="w-full py-2 px-3 rounded-md text-[12px] font-medium transition-colors disabled:opacity-45 bg-[#E5A93B]/15 hover:bg-[#E5A93B]/25 border border-[#E5A93B]/40 text-[#E5A93B]"
              >
                Restore Anyway (While WoW Is Open)
              </button>
              <div class="text-[11px] text-[#E5A93B]/90 leading-snug">
                Warning: WoW is running. Some files may not be replaced while open, and changes may require /reload or restarting WoW.
              </div>
            {/if}
          </div>
        </div>

        <!-- CARD 2: This PC -> Cloud (Upload Backup) -->
        <div
          class="rounded-lg p-4 flex flex-col justify-between gap-3.5 bg-[#161920] border {recommendUpload
            ? 'border-[#5B8DEF]/55 shadow-[0_0_0_1px_rgba(91,141,239,0.18)]'
            : 'border-white/[0.07]'}"
        >
          <div class="space-y-2.5">
            <div class="flex items-center justify-between gap-2">
              <div class="flex items-center gap-2">
                <svg class="w-4 h-4 text-[#8E95A5] shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75">
                  <path d="M12 15V3m0 0l-4 4m4-4l4 4" />
                  <path d="M4 17v2a2 2 0 002 2h12a2 2 0 002-2v-2" />
                </svg>
                <span class="text-[13.5px] font-semibold text-[#EDEFF5]">This PC -&gt; Cloud</span>
              </div>
              {#if recommendUpload}
                <span class="px-2 py-0.5 rounded bg-[#5B8DEF]/15 border border-[#5B8DEF]/35 text-[10.5px] font-medium text-[#5B8DEF]">
                  Recommended
                </span>
              {:else}
                <span class="text-[11px] text-[#8E95A5]">Upload Backup</span>
              {/if}
            </div>

            <p class="text-[12px] text-[#8E95A5] leading-relaxed">
              Uploads this PC's WTF settings to {cloudProviderLabel} so other PCs can download them.
            </p>

            <div class="grid grid-cols-2 gap-x-3 gap-y-1 pt-1 text-[11.5px] text-[#8E95A5] tabular-nums">
              <div>Local PC: <span class="text-[#EDEFF5]">This PC</span></div>
              <div>Files: <span class="text-[#EDEFF5]">{diff.local_saved_vars_count}</span></div>
              <div class="col-span-2">Scanned: <span class="text-[#EDEFF5]">{formatTimestamp(diff.local_timestamp_utc)}</span></div>
              <div>Size: <span class="text-[#EDEFF5]">{formatBytes(diff.local_bytes)}</span></div>
            </div>

            {#if diff.guard_alert}
              <div class="px-2.5 py-2 rounded-md bg-[#E55353]/10 border border-[#E55353]/30 text-[11.5px] text-[#E55353] leading-snug">
                {#if shrinkPercent > 0}
                  Warning: {shrinkPercent}% fewer files than Cloud ({diff.cloud_saved_vars_count} -&gt; {diff.local_saved_vars_count}). Uploading will overwrite your full backup.
                {:else}
                  Warning: {diff.guard_alert.reasons[0] ?? diff.guard_alert.title} Uploading will overwrite your cloud backup.
                {/if}
              </div>
            {/if}
          </div>

          <button
            disabled={busy}
            onclick={() => onUploadLocal(Boolean(diff.guard_alert))}
            class="w-full py-2.5 px-3 rounded-md text-[12.5px] font-medium transition-colors disabled:opacity-45 {diff.guard_alert
              ? 'bg-[#E55353]/15 hover:bg-[#E55353]/25 border border-[#E55353]/40 text-[#E55353]'
              : recommendUpload
                ? 'bg-[#5B8DEF] hover:bg-[#4C7FE2] text-[#0B0C0F] font-semibold'
                : 'bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.1] text-[#EDEFF5]'}"
          >
            {#if diff.guard_alert}
              Force Upload (Overwrites Cloud)
            {:else}
              Upload This PC to Cloud
            {/if}
          </button>
        </div>
      </div>

      <!-- Full AddOns Sync Toggle + Storage/Time Warning -->
      <div class="p-3 rounded-lg bg-[#161920] border border-white/[0.07] space-y-2">
        <div class="flex items-center justify-between gap-3">
          <label class="flex items-center gap-2.5 text-[12px] text-[#EDEFF5] cursor-pointer">
            <input
              type="checkbox"
              checked={fullAddonsEnabled}
              disabled={busy}
              onchange={(e) => onToggleIncludeAddons((e.currentTarget as HTMLInputElement).checked)}
              class="accent-[#5B8DEF]"
            />
            <span class="font-medium">Include AddOns (Interface/AddOns) in Cloud Sync</span>
          </label>
          {#if addonsFolderBytes > 0}
            <span class="text-[11px] font-mono-code text-[#8E95A5] tabular-nums shrink-0">
              Local AddOns: {formatBytes(addonsFolderBytes)}
            </span>
          {/if}
        </div>
        {#if fullAddonsEnabled}
          <div class="px-2.5 py-1.5 rounded bg-[#E5A93B]/10 border border-[#E5A93B]/30 text-[11.5px] text-[#E5A93B]">
            Warning: Backing up AddOns (Interface/AddOns) uses significantly more cloud storage and takes longer to upload and download.
          </div>
        {:else}
          <div class="text-[11px] text-[#8E95A5]">
            Turn this on to upload and download missing AddOn folders across PCs (Full Mirror).
          </div>
        {/if}
      </div>

      <!-- Compact Collapsible Controls Row: Changed AddOns + Restore Options -->
      <div class="flex flex-wrap items-center gap-2 pt-0.5">
        {#if diff.changed_addons.length > 0}
          <button
            onclick={() => (showChangedAddons = !showChangedAddons)}
            class="px-3 py-1.5 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.07] text-[11.5px] text-[#8E95A5] hover:text-[#EDEFF5] transition-colors"
          >
            {showChangedAddons ? "Hide" : "Show"} {diff.changed_addons.length} changed addons
          </button>
        {/if}

        <button
          onclick={() => (showRestoreOptions = !showRestoreOptions)}
          class="px-3 py-1.5 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.07] text-[11.5px] text-[#8E95A5] hover:text-[#EDEFF5] transition-colors"
        >
          {showRestoreOptions ? "Hide" : "Restore"} options ({configMode === "portable_only" ? "Portable Config.wtf" : "Full Exact"})
        </button>
      </div>

      <!-- Collapsed-by-default Changed AddOns -->
      {#if showChangedAddons && diff.changed_addons.length > 0}
        <div class="p-3 rounded-lg bg-[#0B0C0F] border border-white/[0.06] space-y-2">
          <div class="text-[11px] font-medium text-[#8E95A5] uppercase tracking-wider">
            Changed AddOns ({diff.changed_addons.length})
          </div>
          <div class="flex flex-wrap gap-1.5 max-h-36 overflow-y-auto">
            {#each diff.changed_addons as addon}
              <span class="px-2 py-0.5 rounded bg-[#161920] border border-white/[0.06] font-mono-code text-[11px] text-[#EDEFF5]">
                {addon}
              </span>
            {/each}
          </div>
        </div>
      {/if}

      <!-- Collapsed-by-default Restore Options -->
      {#if showRestoreOptions}
        <div class="p-3.5 rounded-lg bg-[#0B0C0F] border border-white/[0.06] space-y-3">
          <div class="flex items-center justify-between">
            <span class="text-[11.5px] font-medium text-[#8E95A5] uppercase tracking-wider">Restore Options</span>
            <span class="text-[11px] text-[#5A6170] font-mono-code">
              AddOns mode: {addonsSyncMode === "hybrid" ? "Hybrid (Manifest + Custom)" : "Full Binary Mirror"}
            </span>
          </div>

          <div class="grid grid-cols-1 md:grid-cols-2 gap-2.5 text-[12px]">
            <label class="flex items-start gap-2.5 p-2.5 rounded-md bg-[#111318] border border-white/[0.06] cursor-pointer">
              <input type="radio" name="cfgMode" value="portable_only" bind:group={configMode} class="mt-0.5 accent-[#5B8DEF]" />
              <div>
                <div class="font-medium text-[#EDEFF5]">Portable Config.wtf (Cross-PC)</div>
                <div class="text-[11px] text-[#8E95A5]">Preserves this PC's GPU, monitor, resolution, and audio CVars.</div>
              </div>
            </label>
            <label class="flex items-start gap-2.5 p-2.5 rounded-md bg-[#111318] border border-white/[0.06] cursor-pointer">
              <input type="radio" name="cfgMode" value="full_exact" bind:group={configMode} class="mt-0.5 accent-[#5B8DEF]" />
              <div>
                <div class="font-medium text-[#EDEFF5]">Full Exact Config.wtf (Reinstall)</div>
                <div class="text-[11px] text-[#8E95A5]">Restores every CVar identically (ideal for OS reinstall on same PC).</div>
              </div>
            </label>
          </div>

          <label class="flex items-center gap-2.5 text-[12px] text-[#EDEFF5] cursor-pointer">
            <input type="checkbox" bind:checked={overrideServerSync} class="accent-[#5B8DEF]" />
            <span>Override Blizzard server-synced CVars/Bindings/Macros (temporarily disables sync CVars; companion addon re-enables after login)</span>
          </label>

          <label class="flex items-center gap-2.5 text-[12px] text-[#EDEFF5] cursor-pointer">
            <input type="checkbox" bind:checked={restoreAddons} class="accent-[#5B8DEF]" />
            <span>Include backed-up custom AddOns &amp; Interface media</span>
          </label>
        </div>
      {/if}
    </div>
  </div>
</div>
