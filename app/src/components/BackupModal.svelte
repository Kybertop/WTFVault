<script lang="ts">
  import { onMount } from "svelte";
  import type { AccountSummary, BackupMode, BackupOptions, BackupPreview } from "../lib/types";
  import { getBackupPreview } from "../lib/api";
  import { formatBytes, formatTimestamp } from "../lib/format";

  let {
    account,
    cloudProviderLabel = "Cloud",
    busy = false,
    onClose,
    onStartBackup,
    onOpenCompare,
  }: {
    account: AccountSummary;
    cloudProviderLabel?: string;
    busy?: boolean;
    onClose: () => void;
    onStartBackup: (options: BackupOptions) => void;
    onOpenCompare: () => void;
  } = $props();

  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let preview = $state<BackupPreview | null>(null);
  let mode = $state<BackupMode>("settings_only");
  let confirmOverwrite = $state(false);
  let confirmGuard = $state(false);
  let pruneKeys = $state<string[]>([]);

  let hasConflict = $derived(Boolean(preview?.conflict));
  let hasGuard = $derived(Boolean(preview?.guard_alert));
  let canSubmit = $derived(
    !loading &&
      !busy &&
      !loadError &&
      (!hasConflict || confirmOverwrite) &&
      (!hasGuard || confirmGuard)
  );

  onMount(async () => {
    try {
      const p = await getBackupPreview(account.flavor, account.account_id);
      preview = p;
      mode = p.default_include_addons ? "settings_and_addons" : "settings_only";
    } catch (e) {
      loadError = String(e);
    } finally {
      loading = false;
    }
  });

  function togglePruneAccount(key: string) {
    if (pruneKeys.includes(key)) {
      pruneKeys = pruneKeys.filter((k) => k !== key);
    } else {
      pruneKeys = [...pruneKeys, key];
    }
  }

  function toggleAllOtherAccounts() {
    if (!preview) return;
    if (pruneKeys.length === preview.other_cloud_accounts.length) {
      pruneKeys = [];
    } else {
      pruneKeys = preview.other_cloud_accounts.map((a) => a.account_key);
    }
  }

  function submit() {
    if (!canSubmit) return;
    onStartBackup({
      mode,
      force_overwrite: hasConflict || hasGuard,
      clean_replace: true,
      prune_other_accounts: pruneKeys,
    });
  }
</script>

<div class="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4">
  <div class="w-full max-w-[600px] max-h-[88vh] flex flex-col rounded-lg bg-[#111318] border border-white/[0.08] shadow-2xl overflow-hidden">
    <!-- Header -->
    <div class="px-5 py-3.5 border-b border-white/[0.06] flex items-center justify-between">
      <div class="flex items-center gap-2.5 min-w-0">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" class="text-[#5B8DEF] shrink-0">
          <path d="M12 16V4m0 0-4 4m4-4 4 4M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
        <div class="min-w-0">
          <div class="text-[14px] font-semibold text-[#EDEFF5] truncate">
            Backup Account: {account.nickname || account.account_id}
          </div>
          <div class="text-[11px] font-mono-code text-[#8E95A5]">
            {account.flavor} / {account.account_id} -&gt; {cloudProviderLabel}
          </div>
        </div>
      </div>
      <button
        onclick={onClose}
        disabled={busy}
        class="p-1.5 rounded text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-white/[0.06] transition-colors disabled:opacity-40"
        title="Close"
      >
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75">
          <path d="M6 6l12 12M18 6L6 18" stroke-linecap="round" />
        </svg>
      </button>
    </div>

    <!-- Body -->
    <div class="p-5 overflow-y-auto space-y-4 text-[12.5px]">
      {#if loading}
        <div class="py-10 flex flex-col items-center justify-center gap-2.5 text-[#8E95A5]">
          <div class="w-5 h-5 rounded-full border-2 border-[#5B8DEF]/30 border-t-[#5B8DEF] animate-spin"></div>
          <span class="text-[12px]">Checking {cloudProviderLabel} snapshot status...</span>
        </div>
      {:else if loadError}
        <div class="p-3.5 rounded-md bg-[#E55353]/10 border border-[#E55353]/30 text-[#E55353] text-[12px]">
          {loadError}
        </div>
      {:else if preview}
        <!-- Conflict Alert -->
        {#if preview.conflict}
          <div class="p-3.5 rounded-md bg-[#E5A93B]/10 border border-[#E5A93B]/35 space-y-2.5">
            <div class="flex items-start justify-between gap-3">
              <div class="space-y-1">
                <div class="text-[12.5px] font-semibold text-[#E5A93B]">
                  Cloud snapshot from {preview.conflict.cloud_source_machine} is newer or diverged
                </div>
                <div class="text-[11.5px] text-[#EDEFF5]/80">
                  Last synced {formatTimestamp(preview.conflict.cloud_timestamp_utc)} ·
                  {preview.conflict.cloud_saved_vars_count} SavedVariables ({formatBytes(preview.conflict.cloud_bytes)}) ·
                  <span class="font-mono-code text-[11px] text-[#8E95A5]">{preview.conflict.cloud_hash.slice(0, 12)}</span>
                </div>
              </div>
              <button
                onclick={onOpenCompare}
                class="shrink-0 px-2.5 py-1 rounded bg-[#161920] hover:bg-[#1E232D] border border-white/[0.1] text-[#EDEFF5] text-[11px] font-medium transition-colors"
              >
                Compare &amp; Restore
              </button>
            </div>
            <label class="flex items-center gap-2 pt-1 text-[12px] text-[#EDEFF5] cursor-pointer select-none">
              <input
                type="checkbox"
                bind:checked={confirmOverwrite}
                class="accent-[#E5A93B] rounded"
              />
              <span>Overwrite cloud snapshot from <strong class="font-semibold">{preview.conflict.cloud_source_machine}</strong> with this PC's state</span>
            </label>
          </div>
        {/if}

        <!-- Empty Account Guard Alert -->
        {#if preview.guard_alert}
          <div class="p-3.5 rounded-md bg-[#E55353]/10 border border-[#E55353]/35 space-y-2">
            <div class="text-[12.5px] font-semibold text-[#E55353]">{preview.guard_alert.title}</div>
            <ul class="list-disc pl-4 space-y-0.5 text-[11.5px] text-[#EDEFF5]/85">
              {#each preview.guard_alert.reasons as reason}
                <li>{reason}</li>
              {/each}
            </ul>
            <label class="flex items-center gap-2 pt-1 text-[12px] text-[#EDEFF5] cursor-pointer select-none">
              <input type="checkbox" bind:checked={confirmGuard} class="accent-[#E55353]" />
              <span>I understand and want to replace the cloud backup anyway</span>
            </label>
          </div>
        {/if}

        <!-- Backup Scope Choice -->
        <div class="space-y-2">
          <div class="text-[11px] font-semibold uppercase tracking-wider text-[#8E95A5]">
            What to Back Up
          </div>
          <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
            <button
              type="button"
              onclick={() => (mode = "settings_only")}
              class="text-left p-3.5 rounded-md border transition-colors {mode === 'settings_only'
                ? 'bg-[#5B8DEF]/10 border-[#5B8DEF]/50'
                : 'bg-[#161920] border-white/[0.06] hover:border-white/[0.14]'}"
            >
              <div class="flex items-center justify-between gap-2 mb-1">
                <span class="font-semibold text-[#EDEFF5] text-[13px]">Settings Only</span>
                <span class="w-3.5 h-3.5 rounded-full border flex items-center justify-center {mode === 'settings_only' ? 'border-[#5B8DEF]' : 'border-[#5B6272]'}">
                  {#if mode === "settings_only"}
                    <span class="w-2 h-2 rounded-full bg-[#5B8DEF]"></span>
                  {/if}
                </span>
              </div>
              <p class="text-[11.5px] text-[#8E95A5] leading-relaxed">
                WTF settings, Config.wtf, keybinds, macros, and SavedVariables for this account only. Fast upload; removes old AddOn bundles from cloud.
              </p>
              <div class="mt-2 font-mono-code text-[11px] text-[#8E95A5]">
                {account.total_saved_vars_count} SavedVariables · {formatBytes(account.total_bytes)}
              </div>
            </button>

            <button
              type="button"
              onclick={() => (mode = "settings_and_addons")}
              class="text-left p-3.5 rounded-md border transition-colors {mode === 'settings_and_addons'
                ? 'bg-[#5B8DEF]/10 border-[#5B8DEF]/50'
                : 'bg-[#161920] border-white/[0.06] hover:border-white/[0.14]'}"
            >
              <div class="flex items-center justify-between gap-2 mb-1">
                <span class="font-semibold text-[#EDEFF5] text-[13px]">Settings + AddOns</span>
                <span class="w-3.5 h-3.5 rounded-full border flex items-center justify-center {mode === 'settings_and_addons' ? 'border-[#5B8DEF]' : 'border-[#5B6272]'}">
                  {#if mode === "settings_and_addons"}
                    <span class="w-2 h-2 rounded-full bg-[#5B8DEF]"></span>
                  {/if}
                </span>
              </div>
              <p class="text-[11.5px] text-[#8E95A5] leading-relaxed">
                Account settings PLUS a clean mirror of your current local Interface/AddOns. Old cloud AddOns are deleted automatically.
              </p>
              <div class="mt-2 font-mono-code text-[11px] text-[#8E95A5]">
                +{preview.local_addons_count} AddOns · {formatBytes(preview.local_addons_bytes)}
              </div>
            </button>
          </div>
        </div>

        <!-- Clean Mirror Info -->
        <div class="px-3.5 py-2.5 rounded-md bg-[#161920] border border-white/[0.06] flex items-start gap-2.5 text-[11.5px] text-[#8E95A5]">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" class="text-[#34C77B] shrink-0 mt-0.5">
            <path d="M9 12l2 2 4-4m6 2a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
          <span>
            <strong class="text-[#EDEFF5] font-medium">Clean cloud replacement:</strong>
            Only <span class="font-mono-code text-[#EDEFF5]">{account.account_id}</span> is backed up. Once the new snapshot is verified, superseded snapshots and old AddOn bundles are deleted from {cloudProviderLabel}.
          </span>
        </div>

        <!-- Other Accounts in Cloud Cleanup -->
        {#if preview.other_cloud_accounts.length > 0}
          <div class="rounded-md bg-[#161920] border border-white/[0.06] overflow-hidden">
            <div class="px-3.5 py-2.5 border-b border-white/[0.06] flex items-center justify-between">
              <div>
                <div class="text-[12px] font-semibold text-[#EDEFF5]">
                  Other Accounts Stored in {cloudProviderLabel} ({preview.other_cloud_accounts.length})
                </div>
                <div class="text-[11px] text-[#8E95A5]">
                  Check any old or unowned accounts to permanently delete them from cloud during this backup.
                </div>
              </div>
              <button
                type="button"
                onclick={toggleAllOtherAccounts}
                class="text-[11px] font-medium text-[#5B8DEF] hover:underline shrink-0"
              >
                {pruneKeys.length === preview.other_cloud_accounts.length ? "Uncheck all" : "Select all"}
              </button>
            </div>
            <div class="divide-y divide-white/[0.05] max-h-40 overflow-y-auto">
              {#each preview.other_cloud_accounts as other}
                <label class="px-3.5 py-2 flex items-center justify-between gap-3 hover:bg-white/[0.02] cursor-pointer select-none">
                  <div class="flex items-center gap-2.5 min-w-0">
                    <input
                      type="checkbox"
                      checked={pruneKeys.includes(other.account_key)}
                      onchange={() => togglePruneAccount(other.account_key)}
                      class="accent-[#E55353]"
                    />
                    <div class="min-w-0">
                      <div class="flex items-center gap-2">
                        <span class="font-mono-code text-[12px] text-[#EDEFF5] truncate">
                          {other.nickname ? other.nickname + " (" + other.account_id + ")" : other.account_id}
                        </span>
                        <span class="text-[10.5px] font-mono-code px-1.5 py-0.5 rounded bg-white/[0.05] text-[#8E95A5]">
                          {other.flavor}
                        </span>
                        {#if !other.exists_locally}
                          <span class="text-[10px] px-1.5 py-0.5 rounded bg-[#E5A93B]/10 text-[#E5A93B] border border-[#E5A93B]/25">
                            Not on this PC
                          </span>
                        {/if}
                      </div>
                      <div class="text-[11px] text-[#8E95A5]">
                        From {other.source_machine_name} · {formatTimestamp(other.last_updated_utc)} · {formatBytes(other.total_uncompressed_bytes)}
                      </div>
                    </div>
                  </div>
                  {#if pruneKeys.includes(other.account_key)}
                    <span class="text-[10.5px] font-medium text-[#E55353] shrink-0">Will delete</span>
                  {/if}
                </label>
              {/each}
            </div>
          </div>
        {/if}
      {/if}
    </div>

    <!-- Footer -->
    <div class="px-5 py-3.5 border-t border-white/[0.06] bg-[#0B0C0F]/60 flex items-center justify-between gap-3">
      <div class="text-[11px] text-[#8E95A5]">
        {#if pruneKeys.length > 0}
          <span class="text-[#E55353]">{pruneKeys.length} old cloud account(s) selected for deletion</span>
        {:else}
          Safe commit: old files are deleted only after upload succeeds
        {/if}
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          onclick={onClose}
          disabled={busy}
          class="px-3.5 py-1.5 rounded-md bg-[#161920] hover:bg-[#1E232D] border border-white/[0.08] text-[#EDEFF5] text-[12px] font-medium transition-colors disabled:opacity-40"
        >
          Cancel
        </button>
        <button
          type="button"
          onclick={submit}
          disabled={!canSubmit}
          class="px-4 py-1.5 rounded-md text-[12px] font-semibold transition-colors disabled:opacity-40 disabled:cursor-not-allowed {hasConflict
            ? 'bg-[#E5A93B] hover:bg-[#d69b2e] text-[#0B0C0F]'
            : 'bg-[#5B8DEF] hover:bg-[#4C7FE2] text-[#0B0C0F]'}"
        >
          {#if busy}
            Backing up...
          {:else if hasConflict}
            Overwrite &amp; Backup
          {:else}
            Start Backup
          {/if}
        </button>
      </div>
    </div>
  </div>
</div>
