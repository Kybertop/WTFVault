<script lang="ts">
  import type { AccountSummary, AccountSyncState, AuthStatus, CloudProviderKind, StorageQuota } from "../lib/types";
  import { formatBytes } from "../lib/format";

  export type NavView = "overview" | "mounts" | "addons" | "tree" | "namecheck" | "rollbacks" | "settings" | "changelog";

  let {
    showMounts,
    accounts = [],
    selectedKey = null,
    mainAccountKey = null,
    syncStates = {},
    activeView = "overview",
    activeProvider = "mega",
    cloudAuth,
    cloudQuota,
    onSelectAccount,
    onSelectView,
    onRenameAccount,
    onSetMainAccount,
  }: {
    showMounts: boolean;
    accounts: AccountSummary[];
    selectedKey: string | null;
    mainAccountKey?: string | null;
    syncStates?: Record<string, AccountSyncState>;
    activeView: NavView;
    activeProvider?: CloudProviderKind;
    cloudAuth: AuthStatus;
    cloudQuota: StorageQuota | null;
    onSelectAccount: (flavor: string, accountId: string) => void;
    onSelectView: (view: NavView) => void;
    onRenameAccount: (flavor: string, accountId: string, nickname: string) => Promise<void>;
    onSetMainAccount?: (key: string | null) => void;
  } = $props();

  let sortedAccounts = $derived(
    [...accounts].sort((a, b) => {
      const ka = a.flavor + "::" + a.account_id;
      const kb = b.flavor + "::" + b.account_id;
      if (ka === mainAccountKey) return -1;
      if (kb === mainAccountKey) return 1;
      return a.account_id.localeCompare(b.account_id);
    })
  );
  let editingKey = $state<string | null>(null);
  let editValue = $state("");

  function startEdit(acc: AccountSummary, ev: MouseEvent) {
    ev.stopPropagation();
    editingKey = acc.flavor + "::" + acc.account_id;
    editValue = acc.nickname ?? "";
  }

  async function commitEdit(acc: AccountSummary) {
    await onRenameAccount(acc.flavor, acc.account_id, editValue);
    editingKey = null;
  }

  let quotaPct = $derived(
    cloudQuota && cloudQuota.total_bytes && cloudQuota.total_bytes > 0
      ? Math.min(100, Math.round((cloudQuota.used_bytes / cloudQuota.total_bytes) * 100))
      : 0
  );
</script>

<aside class="w-[244px] shrink-0 bg-[#111318] border-r border-white/[0.06] flex flex-col justify-between select-none">
  <div class="flex flex-col min-h-0 flex-1">
    <div class="px-3 pt-3 pb-2">
      <div class="text-[10px] font-medium uppercase tracking-wider text-[#5A6170] px-2 mb-1.5">
        Workspace
      </div>
      <nav class="space-y-0.5">
        <button
          onclick={() => onSelectView("overview")}
          class="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-md text-[13px] text-left {activeView === 'overview'
            ? 'bg-[#1D212B] text-[#EDEFF5] font-medium'
            : 'text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-[#161920]'}"
        >
          <svg class="w-4 h-4 shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
            <rect x="3" y="3" width="7" height="7" rx="1" />
            <rect x="14" y="3" width="7" height="7" rx="1" />
            <rect x="3" y="14" width="7" height="7" rx="1" />
            <rect x="14" y="14" width="7" height="7" rx="1" />
          </svg>
          <span>Account Overview</span>
        </button>
        {#if showMounts}
        <button onclick={() => onSelectView("mounts")} class="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-md text-[13px] {activeView === 'mounts' ? 'bg-[#1D212B] text-[#EDEFF5]' : 'text-[#8E95A5] hover:bg-[#161920]'}">
          <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5"><path d="M4 20L9 11 4 12 2 9 10 3V1l5 4c4 3 5 9 5 15Z"/><circle cx="10" cy="7" r="1"/></svg>
          Mounts
        </button>
        {/if}
        <button
          onclick={() => onSelectView("addons")}
          class="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-md text-[13px] text-left {activeView === 'addons'
            ? 'bg-[#1D212B] text-[#EDEFF5] font-medium'
            : 'text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-[#161920]'}"
        >
          <svg class="w-4 h-4 shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
            <path d="M12 2L2 7l10 5 10-5-10-5z" />
            <path d="M2 17l10 5 10-5" />
            <path d="M2 12l10 5 10-5" />
          </svg>
          <span>Installed AddOns</span>
        </button>



        <button
          onclick={() => onSelectView("namecheck")}
          class="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-md text-[13px] text-left {activeView === 'namecheck'
            ? 'bg-[#1D212B] text-[#EDEFF5] font-medium'
            : 'text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-[#161920]'}"
        >
          <svg class="w-4 h-4 shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
            <circle cx="11" cy="11" r="7" />
            <path d="M21 21l-4.35-4.35" />
            <path d="M8.5 11.5l1.7 1.7 3.3-3.4" />
          </svg>
          <span>Name Check</span>
        </button>

        <button
          onclick={() => onSelectView("tree")}
          class="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-md text-[13px] text-left {activeView === 'tree'
            ? 'bg-[#1D212B] text-[#EDEFF5] font-medium'
            : 'text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-[#161920]'}"
        >
          <svg class="w-4 h-4 shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
            <path d="M3 7h6l2 2h10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z" />
          </svg>
          <span>Settings Tree Browser</span>
        </button>

        <button
          onclick={() => onSelectView("rollbacks")}
          class="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-md text-[13px] text-left {activeView === 'rollbacks'
            ? 'bg-[#1D212B] text-[#EDEFF5] font-medium'
            : 'text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-[#161920]'}"
        >
          <svg class="w-4 h-4 shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
            <path d="M3 12a9 9 0 1 0 3-6.7L3 8" />
            <path d="M3 3v5h5" />
            <path d="M12 7v5l3 2" />
          </svg>
          <span>Rollback History</span>
        </button>

        <button
          onclick={() => onSelectView("settings")}
          class="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-md text-[13px] text-left {activeView === 'settings'
            ? 'bg-[#1D212B] text-[#EDEFF5] font-medium'
            : 'text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-[#161920]'}"
        >
          <svg class="w-4 h-4 shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
            <circle cx="12" cy="12" r="3" />
            <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.09a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.09a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
          </svg>
          <span>Cloud &amp; Security</span>
        </button>
        <button
          onclick={() => onSelectView("changelog")}
          class="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-md text-[13px] text-left {activeView === 'changelog'
            ? 'bg-[#1D212B] text-[#EDEFF5] font-medium'
            : 'text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-[#161920]'}"
        >
          <svg class="w-4 h-4 shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
            <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
            <polyline points="14 2 14 8 20 8" />
            <line x1="8" y1="13" x2="16" y2="13" />
            <line x1="8" y1="17" x2="13" y2="17" />
          </svg>
          <span>Changelog</span>
        </button>
      </nav>
    </div>

    <div class="px-3 pt-2 flex-1 min-h-0 flex flex-col">
      <div class="text-[10px] font-medium uppercase tracking-wider text-[#5A6170] px-2 mb-1.5">
        WoW Accounts ({accounts.length})
      </div>

      <div class="scroll-fade-y flex-1 space-y-1 pr-1 pb-3">
        {#if accounts.length === 0}
          <div class="px-2.5 py-3 rounded-md bg-[#161920] border border-white/[0.06] text-[12px] text-[#8E95A5]">
            No accounts detected. Set your World of Warcraft path in Cloud &amp; Security.
          </div>
        {:else}
          {#each sortedAccounts as acc}
            {const key = $derived(acc.flavor + "::" + acc.account_id)}
            {const isSelected = $derived(selectedKey === key)}
            <div
              role="button"
              tabindex="0"
              onclick={() => onSelectAccount(acc.flavor, acc.account_id)}
              onkeydown={(e) => e.key === "Enter" && onSelectAccount(acc.flavor, acc.account_id)}
              class="group w-full px-2.5 py-2 rounded-md border text-left cursor-pointer {isSelected
                ? 'bg-[#1D212B] border-[#5B8DEF]/40 text-[#EDEFF5]'
                : 'bg-transparent border-transparent hover:bg-[#161920] text-[#8E95A5]'}"
            >
              <div class="flex items-center justify-between gap-1.5">
                {#if editingKey === key}
                  <input
                    type="text"
                    bind:value={editValue}
                    onclick={(e) => e.stopPropagation()}
                    onkeydown={(e) => {
                      if (e.key === "Enter") commitEdit(acc);
                      if (e.key === "Escape") editingKey = null;
                    }}
                    onblur={() => commitEdit(acc)}
                    placeholder="Account alias..."
                    class="w-full bg-[#0B0C0F] border border-[#5B8DEF]/60 rounded px-1.5 py-0.5 text-[12px] text-[#EDEFF5] outline-none"
                  />
                {:else}
                  <div class="min-w-0">
                    <div class="text-[12.5px] font-medium truncate text-[#EDEFF5]">
                      {acc.nickname || acc.account_id}
                    </div>
                    <div class="text-[10.5px] font-mono-code text-[#5A6170] truncate">
                      {acc.flavor === "_forever_" ? "WoW Forever" : acc.flavor.replaceAll("_","")} {acc.nickname ? "" : "· Unnamed"}
                    </div>
                  </div>
                  <button
                    onclick={(e) => startEdit(acc, e)}
                    title="Rename account"
                    class="opacity-0 group-hover:opacity-100 p-1 rounded hover:bg-white/[0.06] text-[#8E95A5] hover:text-[#EDEFF5]"
                  >
                    <svg class="w-3 h-3" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
                      <path d="M12 20h9" />
                      <path d="M16.5 3.5a2.12 2.12 0 1 1 3 3L7 19l-4 1 1-4Z" />
                    </svg>
                  </button>
                {/if}
              </div>
              <div class="mt-1.5 flex items-center justify-between text-[10.5px] text-[#5A6170] tabular-nums">
                <span>{acc.characters.length} chars</span>
                {#if syncStates[key]}
                  <span class="text-[#34C77B]">Synced</span>
                {:else}
                  <span>{formatBytes(acc.total_bytes)}</span>
                {/if}
              </div>
            </div>
          {/each}
        {/if}
      </div>
    </div>
  </div>

  <div class="p-3 border-t border-white/[0.06] bg-[#0F1116]">
    <div class="flex items-center justify-between text-[11px]">
      <span class="font-medium text-[#EDEFF5]">{activeProvider === "mega" ? "MEGA" : activeProvider === "local" ? "Local Folder" : "Google Drive"}</span>
      <span class="flex items-center gap-1.5 text-[10.5px] {cloudAuth.connected ? 'text-[#34C77B]' : 'text-[#5A6170]'}">
        <span class="w-1.5 h-1.5 rounded-full {cloudAuth.connected ? 'bg-[#34C77B]' : 'bg-[#5A6170]'}"></span>
        {cloudAuth.connected ? "Connected" : "Not linked"}
      </span>
    </div>
    {#if cloudQuota}
      <div class="mt-2 h-1.5 w-full rounded-full bg-white/[0.06] overflow-hidden">
        <div class="h-full bg-[#5B8DEF] rounded-full" style="width: {quotaPct}%"></div>
      </div>
      <div class="mt-1.5 flex items-center justify-between text-[10.5px] text-[#8E95A5] tabular-nums">
        <span>{formatBytes(cloudQuota.used_bytes)}</span>
        <span>{cloudQuota.total_bytes ? formatBytes(cloudQuota.total_bytes) : "Unlimited"}</span>
      </div>
    {/if}
  </div>
</aside>
