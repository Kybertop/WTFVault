<script lang="ts">
  import type {
    AccountSummary,
    CharacterCleanupResult,
    CharacterSummary,
    MainCharacterRef,
  } from "../lib/types";
  import { cleanupCharacters } from "../lib/api";
  import { classColor, formatBytes, formatGold } from "../lib/format";

  let {
    account,
    mainCharTemplate = null,
    wowRunning = false,
    onClose,
    onCompleted,
  }: {
    account: AccountSummary;
    mainCharTemplate?: MainCharacterRef | null;
    wowRunning?: boolean;
    onClose: () => void;
    onCompleted: (res: CharacterCleanupResult) => Promise<void> | void;
  } = $props();

  type CleanupMode = "inactive" | "keep_only";
  type InactiveRule = "365" | "180" | "90" | "unseen";

  let mode = $state<CleanupMode>("inactive");
  let inactiveRule = $state<InactiveRule>("365");
  let searchQuery = $state("");
  let realmFilter = $state("all");

  // Selection maps:
  // - In "inactive" mode: deleteSelected[key] === true means WILL DELETE
  // - In "keep_only" mode: keepSelected[key] === true means WILL KEEP
  let deleteSelected = $state<Record<string, boolean>>({});
  let keepSelected = $state<Record<string, boolean>>({});

  let confirming = $state(false);
  let busy = $state(false);
  let errorMsg = $state<string | null>(null);

  function charKey(c: CharacterSummary): string {
    return c.realm + "::" + c.name;
  }

  function isProtectedMain(c: CharacterSummary): boolean {
    if (!mainCharTemplate) return false;
    return (
      mainCharTemplate.realm.toLowerCase() === c.realm.toLowerCase() &&
      mainCharTemplate.character_name.toLowerCase() === c.name.toLowerCase()
    );
  }

  function isUnseen(c: CharacterSummary): boolean {
    return !c.seen_by_addon && !c.class_file;
  }

  function hasNoCharacterInfo(c: CharacterSummary): boolean {
    const noLevel = c.level == null || c.level === 0;
    const noIlvl = c.ilvl_equipped == null || c.ilvl_equipped === 0;
    const noGold = c.money_copper == null || c.money_copper === 0;
    const noLastSeen = c.last_seen_utc == null || c.last_seen_utc === 0;
    return !c.seen_by_addon && noLevel && noIlvl && noGold && noLastSeen;
  }

  function matchesInactiveRule(c: CharacterSummary, rule: InactiveRule): boolean {
    if (isProtectedMain(c)) return false;
    if (rule === "unseen") return isUnseen(c);
    const threshold = Number(rule);
    if (c.days_inactive !== null) return c.days_inactive > threshold;
    return !c.seen_by_addon;
  }

  let uniqueRealms = $derived(
    [...new Set(account.characters.map((c) => c.realm))].sort((a, b) => a.localeCompare(b))
  );

  function initInactiveSelection(rule: InactiveRule) {
    const next: Record<string, boolean> = {};
    for (const c of account.characters) {
      if (matchesInactiveRule(c, rule)) {
        next[charKey(c)] = true;
      }
    }
    deleteSelected = next;
    confirming = false;
  }

  function initKeepSelection() {
    const next: Record<string, boolean> = {};
    for (const c of account.characters) {
      // Pre-select active characters (<= 365 days) + protected main template
      if (isProtectedMain(c) || !matchesInactiveRule(c, "365")) {
        next[charKey(c)] = true;
      }
    }
    keepSelected = next;
    confirming = false;
  }

  // Initialize selections on mount / rule change
  $effect(() => {
    const r = inactiveRule;
    initInactiveSelection(r);
  });

  $effect(() => {
    // Initialize keepSelected once when account changes
    const _id = account.account_id;
    initKeepSelection();
  });

  let inactiveMatchedChars = $derived(
    account.characters
      .filter((c) => matchesInactiveRule(c, inactiveRule))
      .sort((a, b) => (b.days_inactive ?? 99999) - (a.days_inactive ?? 99999) || a.name.localeCompare(b.name))
  );

  let filteredInactiveChars = $derived(
    inactiveMatchedChars.filter((c) => {
      if (realmFilter !== "all" && c.realm !== realmFilter) return false;
      if (!searchQuery.trim()) return true;
      const q = searchQuery.trim().toLowerCase();
      return (c.name + " " + c.realm + " " + (c.class_file ?? "")).toLowerCase().includes(q);
    })
  );

  let filteredAllChars = $derived(
    [...account.characters]
      .filter((c) => {
        if (realmFilter !== "all" && c.realm !== realmFilter) return false;
        if (!searchQuery.trim()) return true;
        const q = searchQuery.trim().toLowerCase();
        return (c.name + " " + c.realm + " " + (c.class_file ?? "")).toLowerCase().includes(q);
      })
      .sort((a, b) => {
        const ap = isProtectedMain(a) ? 0 : 1;
        const bp = isProtectedMain(b) ? 0 : 1;
        if (ap !== bp) return ap - bp;
        return (a.days_inactive ?? 99999) - (b.days_inactive ?? 99999) || a.realm.localeCompare(b.realm) || a.name.localeCompare(b.name);
      })
  );

  let targetsToDelete = $derived.by((): CharacterSummary[] => {
    if (mode === "inactive") {
      return account.characters.filter((c) => !isProtectedMain(c) && Boolean(deleteSelected[charKey(c)]));
    }
    return account.characters.filter((c) => !isProtectedMain(c) && !keepSelected[charKey(c)]);
  });

  let keepCount = $derived(account.characters.length - targetsToDelete.length);
  let bytesToFree = $derived(targetsToDelete.reduce((sum, c) => sum + c.folder_bytes, 0));

  function toggleDelete(c: CharacterSummary) {
    if (isProtectedMain(c)) return;
    const k = charKey(c);
    deleteSelected = { ...deleteSelected, [k]: !deleteSelected[k] };
    confirming = false;
  }

  function toggleKeep(c: CharacterSummary) {
    if (isProtectedMain(c)) return;
    const k = charKey(c);
    keepSelected = { ...keepSelected, [k]: !keepSelected[k] };
    confirming = false;
  }

  function selectAllVisibleInactive() {
    const next = { ...deleteSelected };
    for (const c of filteredInactiveChars) {
      if (!isProtectedMain(c)) next[charKey(c)] = true;
    }
    deleteSelected = next;
    confirming = false;
  }

  function clearInactiveSelection() {
    deleteSelected = {};
    confirming = false;
  }

  function selectActiveToKeep() {
    initKeepSelection();
  }

  function selectAllToKeep() {
    const next: Record<string, boolean> = {};
    for (const c of account.characters) next[charKey(c)] = true;
    keepSelected = next;
    confirming = false;
  }

  function clearKeepExceptMain() {
    const next: Record<string, boolean> = {};
    for (const c of account.characters) {
      if (isProtectedMain(c)) next[charKey(c)] = true;
    }
    keepSelected = next;
    confirming = false;
  }

  async function executeCleanup() {
    if (wowRunning || busy || targetsToDelete.length === 0) return;
    busy = true;
    errorMsg = null;
    try {
      const res = await cleanupCharacters(
        account.flavor,
        account.account_id,
        targetsToDelete.map((c) => ({ realm: c.realm, name: c.name }))
      );
      await onCompleted(res);
    } catch (e) {
      errorMsg = String(e);
      confirming = false;
    } finally {
      busy = false;
    }
  }
</script>

<div class="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4">
  <div class="w-full max-w-[720px] max-h-[88vh] flex flex-col rounded-lg bg-[#111318] border border-white/[0.08] shadow-2xl overflow-hidden">
    <!-- Header -->
    <div class="px-5 py-3.5 border-b border-white/[0.06] flex items-center justify-between">
      <div class="flex items-center gap-2.5 min-w-0">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" class="text-[#E55353] shrink-0">
          <path d="M3 6h18M8 6V4a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1v2m-9 0 1 14a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1l1-14" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
        <div class="min-w-0">
          <div class="text-[14px] font-semibold text-[#EDEFF5] truncate">
            Clean Up Characters: {account.nickname || account.account_id}
          </div>
          <div class="text-[11px] font-mono-code text-[#8E95A5]">
            {account.flavor} / {account.account_id} · {account.characters.length} total character folder(s)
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
    <div class="p-5 flex-1 min-h-0 flex flex-col gap-3.5 overflow-hidden text-[12px]">
      {#if wowRunning}
        <div class="px-3.5 py-2.5 rounded-md bg-[#E5A93B]/10 border border-[#E5A93B]/35 text-[#E5A93B] text-[12px]">
          World of Warcraft is currently running. Close WoW before deleting character folders from disk.
        </div>
      {/if}

      {#if errorMsg}
        <div class="px-3.5 py-2.5 rounded-md bg-[#E55353]/10 border border-[#E55353]/35 text-[#E55353] text-[12px]">
          {errorMsg}
        </div>
      {/if}

      <!-- Mode Switcher -->
      <div class="grid grid-cols-2 gap-2">
        <button
          type="button"
          onclick={() => {
            mode = "inactive";
            confirming = false;
          }}
          class="text-left p-3 rounded-md border transition-colors {mode === 'inactive'
            ? 'bg-[#5B8DEF]/10 border-[#5B8DEF]/50'
            : 'bg-[#161920] border-white/[0.06] hover:border-white/[0.14]'}"
        >
          <div class="font-semibold text-[#EDEFF5] text-[12.5px]">Delete Inactive</div>
          <div class="text-[11px] text-[#8E95A5] mt-0.5">
            Select characters inactive past a threshold (e.g. &gt; 1 year) and remove their folders.
          </div>
        </button>

        <button
          type="button"
          onclick={() => {
            mode = "keep_only";
            confirming = false;
          }}
          class="text-left p-3 rounded-md border transition-colors {mode === 'keep_only'
            ? 'bg-[#5B8DEF]/10 border-[#5B8DEF]/50'
            : 'bg-[#161920] border-white/[0.06] hover:border-white/[0.14]'}"
        >
          <div class="font-semibold text-[#EDEFF5] text-[12.5px]">Keep Only Selected</div>
          <div class="text-[11px] text-[#8E95A5] mt-0.5">
            Check only the characters you actually play; every unchecked character folder is deleted.
          </div>
        </button>
      </div>

      <!-- Mode Controls -->
      {#if mode === "inactive"}
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap rounded-md bg-[#161920] border border-white/[0.06] p-0.5 text-[11px]">
            <button
              type="button"
              onclick={() => (inactiveRule = "365")}
              class="px-2.5 py-1 rounded {inactiveRule === '365' ? 'bg-[#1D212B] text-[#EDEFF5] font-medium' : 'text-[#8E95A5]'}"
            >
              &gt; 1 year (365d)
            </button>
            <button
              type="button"
              onclick={() => (inactiveRule = "180")}
              class="px-2.5 py-1 rounded {inactiveRule === '180' ? 'bg-[#1D212B] text-[#EDEFF5] font-medium' : 'text-[#8E95A5]'}"
            >
              &gt; 180 days
            </button>
            <button
              type="button"
              onclick={() => (inactiveRule = "90")}
              class="px-2.5 py-1 rounded {inactiveRule === '90' ? 'bg-[#1D212B] text-[#EDEFF5] font-medium' : 'text-[#8E95A5]'}"
            >
              &gt; 90 days
            </button>
            <button
              type="button"
              onclick={() => (inactiveRule = "unseen")}
              class="px-2.5 py-1 rounded {inactiveRule === 'unseen' ? 'bg-[#1D212B] text-[#EDEFF5] font-medium' : 'text-[#8E95A5]'}"
            >
              Unseen / Deleted
            </button>
          </div>

          <div class="flex items-center gap-1.5 text-[11px]">
            <button
              type="button"
              onclick={selectAllVisibleInactive}
              class="px-2 py-1 rounded bg-[#161920] hover:bg-[#1E232D] border border-white/[0.08] text-[#EDEFF5]"
            >
              Select Matched ({filteredInactiveChars.length})
            </button>
            <button
              type="button"
              onclick={clearInactiveSelection}
              class="px-2 py-1 rounded bg-[#161920] hover:bg-[#1E232D] border border-white/[0.08] text-[#8E95A5]"
            >
              Clear
            </button>
          </div>
        </div>
      {:else}
        <div class="flex flex-wrap items-center justify-between gap-2 text-[11px]">
          <span class="text-[#8E95A5]">
            Checked = <strong class="text-[#34C77B] font-medium">Keep</strong> · Unchecked = <strong class="text-[#E55353] font-medium">Delete</strong>
          </span>
          <div class="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onclick={selectActiveToKeep}
              class="px-2 py-1 rounded bg-[#161920] hover:bg-[#1E232D] border border-white/[0.08] text-[#EDEFF5]"
            >
              Select Active (&lt;=1y)
            </button>
            <button
              type="button"
              onclick={selectAllToKeep}
              class="px-2 py-1 rounded bg-[#161920] hover:bg-[#1E232D] border border-white/[0.08] text-[#EDEFF5]"
            >
              Select All
            </button>
            <button
              type="button"
              onclick={clearKeepExceptMain}
              class="px-2 py-1 rounded bg-[#161920] hover:bg-[#1E232D] border border-white/[0.08] text-[#8E95A5]"
            >
              Clear
            </button>
          </div>
        </div>
      {/if}

      <!-- Search + Realm Filter -->
      <div class="flex items-center gap-2">
        <input
          type="text"
          bind:value={searchQuery}
          placeholder="Filter by character name, realm, or class..."
          class="flex-1 px-3 py-1.5 rounded-md bg-[#161920] border border-white/[0.08] text-[12px] text-[#EDEFF5] placeholder-[#5A6170] outline-none focus:border-[#5B8DEF]/60"
        />
        <select
          bind:value={realmFilter}
          class="px-2.5 py-1.5 rounded-md bg-[#161920] border border-white/[0.08] text-[12px] text-[#EDEFF5] outline-none"
        >
          <option value="all">All Realms</option>
          {#each uniqueRealms as r}
            <option value={r}>{r}</option>
          {/each}
        </select>
      </div>

      <!-- Character List -->
      <div class="flex-1 min-h-0 overflow-y-auto rounded-md border border-white/[0.06] bg-[#0B0C0F]/60 divide-y divide-white/[0.05]">
        {#if mode === "inactive"}
          {#if filteredInactiveChars.length === 0}
            <div class="p-6 text-center text-[#8E95A5] text-[12px]">
              No characters match this inactivity threshold.
            </div>
          {:else}
            {#each filteredInactiveChars as ch (charKey(ch))}
              {@const checked = Boolean(deleteSelected[charKey(ch)])}
              <label class="px-3.5 py-2 flex items-center justify-between gap-3 hover:bg-white/[0.02] cursor-pointer select-none">
                <div class="flex items-center gap-2.5 min-w-0">
                  <input
                    type="checkbox"
                    checked={checked}
                    onchange={() => toggleDelete(ch)}
                    class="accent-[#E55353]"
                  />
                  <div class="min-w-0">
                    <div class="flex items-center gap-2">
                      <span class="font-medium truncate" style="color: {classColor(ch.class_file)}">
                        {ch.name}
                      </span>
                      <span class="text-[11px] text-[#8E95A5] truncate">{ch.realm}</span>
                      {#if ch.level}
                        <span class="text-[10.5px] font-mono-code px-1.5 py-0.2 rounded bg-white/[0.04] text-[#8E95A5]">
                          Lv {ch.level}
                        </span>
                      {/if}
                      {#if hasNoCharacterInfo(ch)}
                        <span
                          class="text-[10px] px-1.5 py-0.5 rounded bg-[#E5A93B]/10 border border-[#E5A93B]/25 text-[#E5A93B]"
                          title="Log in on this character with the WTFVault companion addon enabled to capture gold, level, ilvl, and last-played date."
                        >
                          No data - log in first
                        </span>
                      {/if}
                    </div>
                    <div class="text-[10.5px] text-[#5A6170] font-mono-code">
                      {ch.days_inactive !== null ? ch.days_inactive + "d inactive" : "Unseen"}
                      {#if ch.money_copper && ch.money_copper > 0}
                        · {formatGold(ch.money_copper)}
                      {/if}
                    </div>
                  </div>
                </div>
                <div class="flex items-center gap-2.5 shrink-0 font-mono-code text-[11px]">
                  <span class="text-[#8E95A5]">{formatBytes(ch.folder_bytes)}</span>
                  {#if checked}
                    <span class="text-[#E55353] text-[10.5px] font-sans font-medium">Delete</span>
                  {/if}
                </div>
              </label>
            {/each}
          {/if}
        {:else}
          {#each filteredAllChars as ch (charKey(ch))}
            {@const prot = isProtectedMain(ch)}
            {@const kept = prot || Boolean(keepSelected[charKey(ch)])}
            <label class="px-3.5 py-2 flex items-center justify-between gap-3 hover:bg-white/[0.02] {prot ? 'cursor-default bg-[#5B8DEF]/[0.04]' : 'cursor-pointer'} select-none">
              <div class="flex items-center gap-2.5 min-w-0">
                <input
                  type="checkbox"
                  checked={kept}
                  disabled={prot}
                  onchange={() => toggleKeep(ch)}
                  class="accent-[#34C77B]"
                />
                <div class="min-w-0">
                  <div class="flex items-center gap-2">
                    <span class="font-medium truncate" style="color: {classColor(ch.class_file)}">
                      {ch.name}
                    </span>
                    <span class="text-[11px] text-[#8E95A5] truncate">{ch.realm}</span>
                    {#if prot}
                      <span class="text-[10px] px-1.5 py-0.5 rounded bg-[#5B8DEF]/15 border border-[#5B8DEF]/35 text-[#5B8DEF] font-medium">
                        Main Template (Protected)
                      </span>
                    {/if}
                    {#if ch.level}
                      <span class="text-[10.5px] font-mono-code px-1.5 py-0.2 rounded bg-white/[0.04] text-[#8E95A5]">
                        Lv {ch.level}
                      </span>
                    {/if}
                    {#if hasNoCharacterInfo(ch)}
                      <span
                        class="text-[10px] px-1.5 py-0.5 rounded bg-[#E5A93B]/10 border border-[#E5A93B]/25 text-[#E5A93B]"
                        title="Log in on this character with the WTFVault companion addon enabled to capture gold, level, ilvl, and last-played date."
                      >
                        No data - log in first
                      </span>
                    {/if}
                  </div>
                  <div class="text-[10.5px] text-[#5A6170] font-mono-code">
                    {ch.days_inactive !== null ? ch.days_inactive + "d inactive" : "Unseen"}
                    {#if ch.money_copper && ch.money_copper > 0}
                      · {formatGold(ch.money_copper)}
                    {/if}
                  </div>
                </div>
              </div>
              <div class="flex items-center gap-2.5 shrink-0 font-mono-code text-[11px]">
                <span class="text-[#8E95A5]">{formatBytes(ch.folder_bytes)}</span>
                <span class="text-[10.5px] font-sans font-medium {kept ? 'text-[#34C77B]' : 'text-[#E55353]'}">
                  {kept ? "Keep" : "Delete"}
                </span>
              </div>
            </label>
          {/each}
        {/if}
      </div>

      <!-- Safety Note / Inline Confirm -->
      {#if confirming && targetsToDelete.length > 0}
        <div class="p-3.5 rounded-md bg-[#E55353]/10 border border-[#E55353]/35 space-y-2">
          <div class="text-[12.5px] font-semibold text-[#E55353]">
            Confirm deletion of {targetsToDelete.length} character folder(s) ({formatBytes(bytesToFree)})?
          </div>
          <p class="text-[11.5px] text-[#EDEFF5]/85 leading-relaxed">
            A full local <strong>Rollback History</strong> backup is saved automatically before deletion so you can undo anytime.
            If you ever log into one of these characters again, <strong>Auto-apply to new chars</strong> will transfer settings from your Main Char Template automatically.
          </p>
          <div class="flex items-center justify-end gap-2 pt-1">
            <button
              type="button"
              onclick={() => (confirming = false)}
              disabled={busy}
              class="px-3 py-1 rounded bg-[#161920] border border-white/[0.1] text-[#EDEFF5] text-[11.5px]"
            >
              Back
            </button>
            <button
              type="button"
              onclick={executeCleanup}
              disabled={wowRunning || busy}
              class="px-3.5 py-1 rounded bg-[#E55353] hover:bg-[#d44444] text-[#0B0C0F] font-semibold text-[11.5px] disabled:opacity-40"
            >
              {busy ? "Deleting & saving rollback..." : "Confirm Delete (" + targetsToDelete.length + ")"}
            </button>
          </div>
        </div>
      {/if}
    </div>

    <!-- Footer -->
    <div class="px-5 py-3.5 border-t border-white/[0.06] bg-[#0B0C0F]/60 flex flex-wrap items-center justify-between gap-3">
      <div class="text-[11.5px] font-mono-code text-[#8E95A5]">
        Keep <span class="text-[#34C77B] font-semibold">{keepCount}</span> ·
        Delete <span class="text-[#E55353] font-semibold">{targetsToDelete.length}</span> ·
        Frees <span class="text-[#EDEFF5] font-semibold">{formatBytes(bytesToFree)}</span>
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          onclick={onClose}
          disabled={busy}
          class="px-3.5 py-1.5 rounded-md bg-[#161920] hover:bg-[#1E232D] border border-white/[0.08] text-[#EDEFF5] text-[12px] font-medium disabled:opacity-40"
        >
          Cancel
        </button>
        {#if !confirming}
          <button
            type="button"
            onclick={() => (confirming = true)}
            disabled={wowRunning || busy || targetsToDelete.length === 0}
            class="px-4 py-1.5 rounded-md bg-[#E55353] hover:bg-[#d44444] text-[#0B0C0F] text-[12px] font-semibold transition-colors disabled:opacity-40 disabled:cursor-not-allowed"
          >
            Delete {targetsToDelete.length} Character(s)...
          </button>
        {/if}
      </div>
    </div>
  </div>
</div>
