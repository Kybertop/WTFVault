<script lang="ts">
  import type { ConfigWtfRestoreMode, RestoreOptions, SyncDiff } from "../lib/types";
  import { formatBytes, formatTimestamp } from "../lib/format";

  let {
    diff,
    wowRunning = false,
    defaultConfigMode = "portable_only",
    addonsSyncMode = "hybrid",
    busy = false,
    onClose,
    onUploadLocal,
    onRestoreCloud,
  }: {
    diff: SyncDiff;
    wowRunning: boolean;
    defaultConfigMode: ConfigWtfRestoreMode;
    addonsSyncMode: "hybrid" | "full_mirror";
    busy: boolean;
    onClose: () => void;
    onUploadLocal: (force: boolean) => Promise<void>;
    onRestoreCloud: (options: RestoreOptions, queueIfWowRunning: boolean) => Promise<void>;
  } = $props();

  let configMode = $state<ConfigWtfRestoreMode>("portable_only");
  let overrideServerSync = $state(false);
  let restoreAddons = $state(true);

  $effect(() => {
    configMode = defaultConfigMode;
  });

  function currentOptions(): RestoreOptions {
    return {
      config_wtf_mode: configMode,
      override_blizzard_server_sync: overrideServerSync,
      restore_addons: restoreAddons,
      rollback_retention: 5,
    };
  }
</script>

<div class="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-6">
  <div class="w-full max-w-[780px] rounded-xl bg-[#111318] border border-white/[0.08] shadow-2xl overflow-hidden">
    <div class="px-5 py-4 border-b border-white/[0.06] flex items-center justify-between">
      <div>
        <h2 class="text-[15px] font-semibold text-[#EDEFF5]">Sync &amp; Restore Comparison</h2>
        <div class="text-[11.5px] font-mono-code text-[#8E95A5]">
          {diff.flavor} / {diff.account_id} - Status: {diff.state.replaceAll("_", " ")}
        </div>
      </div>
      <button
        onclick={onClose}
        class="px-2 py-1 rounded text-[12px] text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-[#1D212B]"
      >
        Close
      </button>
    </div>

    <div class="p-5 space-y-4 max-h-[75vh] overflow-y-auto">
      {#if diff.guard_alert}
        <div class="p-3.5 rounded-lg bg-[#E55353]/10 border border-[#E55353]/35 space-y-1.5">
          <div class="text-[12.5px] font-semibold text-[#E55353]">{diff.guard_alert.title}</div>
          <ul class="list-disc pl-5 text-[12px] text-[#EDEFF5]/90 space-y-0.5">
            {#each diff.guard_alert.reasons as reason}
              <li>{reason}</li>
            {/each}
          </ul>
          <div class="text-[11px] text-[#8E95A5] pt-1">
            Automatic upload is paused to protect your cloud backup. Restore from Cloud instead, or explicitly force upload only if intentional.
          </div>
        </div>
      {/if}

      {#if wowRunning}
        <div class="p-3 rounded-lg bg-[#E5A93B]/10 border border-[#E5A93B]/30 text-[12px] text-[#E5A93B]">
          World of Warcraft is currently running. Direct file restore is locked to prevent corruption. You can queue restore to run automatically as soon as WoW closes.
        </div>
      {/if}

      <!-- Side-by-Side Choice Cards -->
      <div class="grid grid-cols-1 md:grid-cols-2 gap-3.5">
        <div class="vault-card rounded-lg p-4 space-y-2.5">
          <div class="flex items-center justify-between">
            <span class="text-[12.5px] font-semibold text-[#EDEFF5]">Local PC</span>
            <span class="px-2 py-0.5 rounded bg-white/[0.05] font-mono-code text-[10.5px] text-[#8E95A5]">
              {diff.local_hash.slice(0, 10)}
            </span>
          </div>
          <div class="space-y-1 text-[12px] text-[#8E95A5] tabular-nums">
            <div>Scanned: <span class="text-[#EDEFF5]">{formatTimestamp(diff.local_timestamp_utc)}</span></div>
            <div>SavedVariables: <span class="text-[#EDEFF5]">{diff.local_saved_vars_count} files</span></div>
            <div>Total size: <span class="text-[#EDEFF5]">{formatBytes(diff.local_bytes)}</span></div>
          </div>
          <button
            disabled={busy || wowRunning}
            onclick={() => onUploadLocal(Boolean(diff.guard_alert) || diff.state === "conflict" || diff.state === "cloud_ahead")}
            class="w-full mt-2 py-2 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[12px] font-medium text-[#EDEFF5] disabled:opacity-50"
          >
            {diff.guard_alert ? "Force Upload Local (Override Guard)" : "Upload Local to Cloud"}
          </button>
        </div>

        <div class="vault-card rounded-lg p-4 space-y-2.5">
          <div class="flex items-center justify-between">
            <span class="text-[12.5px] font-semibold text-[#EDEFF5]">Cloud Snapshot</span>
            {#if diff.cloud_hash}
              <span class="px-2 py-0.5 rounded bg-[#5B8DEF]/15 font-mono-code text-[10.5px] text-[#5B8DEF]">
                {diff.cloud_hash.slice(0, 10)}
              </span>
            {/if}
          </div>
          {#if diff.cloud_hash}
            <div class="space-y-1 text-[12px] text-[#8E95A5] tabular-nums">
              <div>Uploaded: <span class="text-[#EDEFF5]">{formatTimestamp(diff.cloud_timestamp_utc)}</span></div>
              <div>Source PC: <span class="text-[#EDEFF5]">{diff.cloud_source_machine || "Unknown"}</span></div>
              <div>SavedVariables: <span class="text-[#EDEFF5]">{diff.cloud_saved_vars_count ?? "--"} files</span></div>
              <div>Total size: <span class="text-[#EDEFF5]">{formatBytes(diff.cloud_bytes)}</span></div>
            </div>
            <button
              disabled={busy}
              onclick={() => onRestoreCloud(currentOptions(), wowRunning)}
              class="w-full mt-2 py-2 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12px] font-medium text-[#0B0C0F] disabled:opacity-50"
            >
              {wowRunning ? "Queue Restore After WoW Closes" : "Restore Cloud to This PC"}
            </button>
          {:else}
            <div class="text-[12px] text-[#8E95A5] py-4">
              No cloud snapshot exists for this account yet. Upload your local settings first.
            </div>
          {/if}
        </div>
      </div>

      <!-- Changed AddOns -->
      {#if diff.changed_addons.length > 0}
        <div class="vault-card rounded-lg p-3.5">
          <div class="text-[11.5px] font-medium text-[#8E95A5] mb-2">
            Changed AddOns ({diff.changed_addons.length})
          </div>
          <div class="flex flex-wrap gap-1.5">
            {#each diff.changed_addons as addon}
              <span class="px-2 py-0.5 rounded bg-[#1D212B] border border-white/[0.06] font-mono-code text-[11px] text-[#EDEFF5]">
                {addon}
              </span>
            {/each}
          </div>
        </div>
      {/if}

      <!-- Restore Safety Options -->
      <div class="vault-card rounded-lg p-4 space-y-3">
        <div class="flex items-center justify-between">
          <span class="text-[12px] font-semibold text-[#EDEFF5]">Restore Options</span>
          <span class="text-[11px] text-[#5A6170]">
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
    </div>
  </div>
</div>
