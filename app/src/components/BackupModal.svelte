<script lang="ts">
  import { onMount } from "svelte";
  import type { AccountSummary, BackupMode, BackupOptions, BackupPreview } from "../lib/types";
  import { getBackupPreview } from "../lib/api";
  import { formatBytes, formatTimestamp } from "../lib/format";

  let {
    account,
    accounts,
    onBatch,
    cloudProviderLabel = "Cloud",
    busy = false,
    onClose,
    onStartBackup,
    onOpenCompare,
  }: {
    account: AccountSummary;
    accounts: AccountSummary[];
    onBatch: (targets:AccountSummary[],mode:BackupMode)=>void;
    cloudProviderLabel?: string;
    busy?: boolean;
    onClose: () => void;
    onStartBackup: (options: BackupOptions) => void;
    onOpenCompare: () => void;
  } = $props();

  const identity=(a:AccountSummary)=>a.flavor+"::"+a.account_id;
  let selected=$state<string[]>([]);
  let targets=$derived(accounts.filter(a=>selected.includes(identity(a))));
  let single=$derived(targets.length===1 && identity(targets[0])===identity(account));
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let preview = $state<BackupPreview | null>(null);
  let mode = $state<BackupMode>("settings_only");
  let confirmOverwrite = $state(false);
  let confirmGuard = $state(false);

  let hasConflict = $derived(Boolean(preview?.conflict));
  let hasGuard = $derived(Boolean(preview?.guard_alert));
  let canSubmit = $derived(
    targets.length>0 && (!single ? !busy : (
      !loading &&
      !busy &&
      !loadError &&
      (!hasConflict || confirmOverwrite) &&
      (!hasGuard || confirmGuard)))
  );

  onMount(async () => {
    selected=[identity(account)];
    try {
      const p = await getBackupPreview(account.flavor, account.account_id);
      preview = p;
      if(single) mode = p.default_include_addons ? "settings_and_addons" : "settings_only";
    } catch (e) {
      loadError = String(e);
    } finally {
      loading = false;
    }
  });

  function submit() {
    if (!canSubmit) return;
    if(!single){onBatch(targets,mode);return;}
    onStartBackup({
      mode,
      reviewed_cloud_path: preview?.reviewed_cloud_path,
      force_overwrite: hasConflict || hasGuard,
      clean_replace: false,
      prune_other_accounts: [],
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

    {#if accounts.length>1}
      <details class="px-5 py-3 bg-[#161920] text-xs border-b border-white/5">
        <summary class="cursor-pointer">Accounts · {targets.length} of {accounts.length}</summary>
        <div class="my-2 flex gap-4 text-[#80ABFF]">
          <button onclick={()=>selected=accounts.map(identity)}>Select all</button>
          <button onclick={()=>selected=[identity(account)]}>Current only</button>
        </div>
        <div class="grid grid-cols-2 gap-2 max-h-28 overflow-auto">
          {#each accounts as item}
            <label class="truncate"><input type="checkbox" value={identity(item)} bind:group={selected} /> {item.nickname||item.account_id} · {item.flavor.replaceAll("_","")}</label>
          {/each}
        </div>
      </details>
    {/if}
    <!-- Body -->
    <div class="p-5 overflow-y-auto space-y-4 text-[12.5px]">
      {#if !single}
        <p>Each account is checked separately. Conflicts and shrinking backups are skipped for review.</p>
        <label class="flex items-center gap-2"><input type="checkbox" checked={mode==="settings_and_addons"} onchange={e=>mode=e.currentTarget.checked?"settings_and_addons":"settings_only"}/> Include add-on files</label>
      {:else}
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
                WTF settings, Config.wtf, keybinds, macros, and SavedVariables for this account only. Includes a list of installed add-ons.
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
                Account settings PLUS a clean mirror of your current local Interface/AddOns. Older versions stay in cloud history.
              </p>
              <div class="mt-2 font-mono-code text-[11px] text-[#8E95A5]">
                +{preview.local_addons_count} AddOns · {formatBytes(preview.local_addons_bytes)}
              </div>
            </button>
          </div>
        </div>

      {/if}
      {/if}
    </div>

    <!-- Footer -->
    <div class="px-5 py-3.5 border-t border-white/[0.06] bg-[#0B0C0F]/60 flex items-center justify-between gap-3">
      <div class="text-[11px] text-[#8E95A5]">
        Up to 20 versions are listed in Cloud backups.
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
          {:else if !single}
            Back up {targets.length} accounts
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
