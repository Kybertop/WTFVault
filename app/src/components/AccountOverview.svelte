<script lang="ts">
  import TrackerDetail from "./TrackerDetail.svelte";
  import type {
    AccountSummary,
    AccountSyncState,
    AddOnsScanResult,
    CharacterSummary,
    MainCharacterRef,
  } from "../lib/types";
  import {
    buildBlizzardArmoryUrl,
    buildRaiderIoUrl,
    copyCharacterSettings,
    cleanupCharacters,
    openExternalUrl,
    setMainCharacterTemplate,
  } from "../lib/api";
  import { classColor, formatBytes, formatGold } from "../lib/format";
  import CharacterCleanupModal from "./CharacterCleanupModal.svelte";

  let {
    account,
    addonsScan,
    wowRunning = false,
    busy = false,
    isMainAccount = false,
    mainCharTemplate = null,
    syncState = null,
    onToggleMainAccount,
    onRefresh,
    onBackupNow,
    onOpenCompare,
    onTransfer,
    onOpenTreeFile,
    onOpenArmory,
  }: {
    account: AccountSummary | null;
    addonsScan: AddOnsScanResult | null;
    wowRunning: boolean;
    busy: boolean;
    isMainAccount?: boolean;
    mainCharTemplate?: MainCharacterRef | null;
    syncState?: AccountSyncState | null;
    onToggleMainAccount?: () => void;
    onRefresh?: () => Promise<void>;
    onBackupNow: () => void;
    onOpenCompare: () => void;
    onTransfer?: () => void;
    onOpenTreeFile: (relPath: string) => void;
    onOpenArmory?: (region: string, realm: string, name: string) => void;
  } = $props();

  type CharSortKey = "realm" | "name" | "level" | "ilvl" | "gold" | "class" | "faction" | "inactive";
  type GhostMode = "active" | "inactive_year" | "stale" | "all";

  let charQuery = $state("");
  let sortBy = $state<CharSortKey>("realm");
  let stars = $state<Record<string,boolean>>({});
  try { stars = JSON.parse(localStorage.getItem("favoriteCharacters") || "{}") ?? {}; } catch {}
  function starId(ch:CharacterSummary) { return JSON.stringify([account?.flavor,account?.account_id,ch.realm,ch.name]); }
  function rank(ch:CharacterSummary) { return isMainTemplateChar(ch) ? 0 : stars[starId(ch)] ? 1 : 2; }
  function favorite(ch:CharacterSummary) {
    const key=starId(ch);
    stars[key]=!stars[key];
    localStorage.setItem("favoriteCharacters",JSON.stringify(stars));
  }
  let tracker = $state<CharacterSummary | null>(null);
  let groupByRealm = $state(true);
  let realmFilter = $state<string>("all");
  let ghostMode = $state<GhostMode>("active");
  let staleThresholdDays = $state<number>(180);
  let selectedGhosts = $state<Record<string, boolean>>({});
  let showDeleteConfirm = $state(false);
  let showCleanupModal = $state(false);

  // Copy Character Settings Modal state
  let showCopyModal = $state(false);
  let copySourceKey = $state("");
  let prepareNew=$state(false);
  let newName=$state("");
  let newRealm=$state("");
  let copyTargetKey = $state("");
  let copyBusy = $state(false);
  let copyBanner = $state<{ tone: "emerald" | "crimson"; text: string } | null>(null);

  let uniqueRealms = $derived(
    account ? [...new Set(account.characters.map((c) => c.realm))].sort((a, b) => a.localeCompare(b)) : []
  );

  function charKey(c: CharacterSummary): string {
    return c.realm + "::" + c.name;
  }

  function isUnseenChar(c: CharacterSummary): boolean {
    return !c.seen_by_addon && !c.class_file;
  }

  function hasNoCharacterInfo(c: CharacterSummary): boolean {
    const noLevel = c.level == null || c.level === 0;
    const noIlvl = c.ilvl_equipped == null || c.ilvl_equipped === 0;
    const noGold = c.money_copper == null || c.money_copper === 0;
    const noLastSeen = c.last_seen_utc == null || c.last_seen_utc === 0;
    return !c.seen_by_addon && noLevel && noIlvl && noGold && noLastSeen;
  }

  function isInactiveOverYear(c: CharacterSummary): boolean {
    if (rank(c)<2 || (account?.flavor === "_forever_" && c.days_inactive == null)) return false;
    if (c.days_inactive !== null) return c.days_inactive > 365;
    return !c.seen_by_addon;
  }

  function isStaleChar(c: CharacterSummary): boolean {
    if (isMainTemplateChar(c)) return false;
    if (c.seen_by_addon && (c.days_inactive ?? 0) < staleThresholdDays) return false;
    return isUnseenChar(c) || (c.days_inactive ?? 9999) >= staleThresholdDays;
  }

  let activeCharCount = $derived(
    account ? account.characters.filter((c) => !isInactiveOverYear(c)).length : 0
  );
  let inactiveOverYearCount = $derived(
    account ? account.characters.filter((c) => isInactiveOverYear(c)).length : 0
  );
  let staleCharCount = $derived(
    account ? account.characters.filter((c) => isStaleChar(c)).length : 0
  );

  function sortChars(list: CharacterSummary[]): CharacterSummary[] {
    return [...list].sort((a, b) => {
      if(rank(a)!==rank(b)) return rank(a)-rank(b);
      if (sortBy === "realm") return a.realm.localeCompare(b.realm) || a.name.localeCompare(b.name);
      if (sortBy === "name") return a.name.localeCompare(b.name);
      if (sortBy === "level") return (b.level ?? 0) - (a.level ?? 0) || a.name.localeCompare(b.name);
      if (sortBy === "ilvl") return (b.ilvl_equipped ?? 0) - (a.ilvl_equipped ?? 0) || a.name.localeCompare(b.name);
      if (sortBy === "gold") return (b.money_copper ?? 0) - (a.money_copper ?? 0) || a.name.localeCompare(b.name);
      if (sortBy === "class") return (a.class_file ?? "").localeCompare(b.class_file ?? "") || a.name.localeCompare(b.name);
      if (sortBy === "inactive") return (b.days_inactive ?? 0) - (a.days_inactive ?? 0) || a.name.localeCompare(b.name);
      return (a.faction ?? "ZZZ").localeCompare(b.faction ?? "ZZZ") || a.name.localeCompare(b.name);
    });
  }

  let visibleChars = $derived(
    account
      ? sortChars(
          account.characters.filter((c) => {
            if (realmFilter !== "all" && c.realm !== realmFilter) return false;
            if (ghostMode === "active" && isInactiveOverYear(c)) return false;
            if (ghostMode === "inactive_year" && !isInactiveOverYear(c)) return false;
            if (ghostMode === "stale" && !isStaleChar(c)) return false;
            if (charQuery.trim()) {
              const q = charQuery.trim().toLowerCase();
              const hay = [c.name, c.realm, c.class_file ?? "", c.spec_name ?? "", c.guild_name ?? "", c.zone_name ?? ""]
                .join(" ")
                .toLowerCase();
              if (!hay.includes(q)) return false;
            }
            return true;
          })
        )
      : []
  );

  let selectedGhostTargets = $derived(
    account
      ? account.characters
          .filter((c) => selectedGhosts[charKey(c)])
          .map((c) => ({ realm: c.realm, name: c.name, bytes: c.folder_bytes }))
      : []
  );

  let realmGroups = $derived(() => {
    const map = new Map<string, CharacterSummary[]>();
    for (const ch of visibleChars) {
      const arr = map.get(ch.realm) ?? [];
      arr.push(ch);
      map.set(ch.realm, arr);
    }
    return [...map.entries()].sort((a, b) => rank(a[1][0])-rank(b[1][0]) || a[0].localeCompare(b[0]));
  });

  function isMainTemplateChar(c: CharacterSummary): boolean {
    if (!mainCharTemplate) return false;
    return (
      mainCharTemplate.realm.toLowerCase() === c.realm.toLowerCase() &&
      mainCharTemplate.character_name.toLowerCase() === c.name.toLowerCase()
    );
  }

  function factionColor(f: string | null): string {
    if (f === "Horde") return "text-[#E05252] bg-[#E05252]/10 border-[#E05252]/25";
    if (f === "Alliance") return "text-[#5B8DEF] bg-[#5B8DEF]/10 border-[#5B8DEF]/25";
    return "text-[#8E95A5] bg-white/[0.04] border-white/[0.08]";
  }

  function toggleGhostSelect(c: CharacterSummary) {
    const k = charKey(c);
    selectedGhosts = { ...selectedGhosts, [k]: !selectedGhosts[k] };
  }

  function selectAllVisibleStale() {
    const next = { ...selectedGhosts };
    for (const c of visibleChars) {
      if (isStaleChar(c)) {
        next[charKey(c)] = true;
      }
    }
    selectedGhosts = next;
  }

  function clearGhostSelection() {
    selectedGhosts = {};
  }

  async function executeGhostDelete() {
    if (!account || selectedGhostTargets.length === 0) return;
    copyBusy = true;
    copyBanner = null;
    try {
      const res = await cleanupCharacters(
        account.flavor,
        account.account_id,
        selectedGhostTargets.map((t) => ({ realm: t.realm, name: t.name }))
      );
      selectedGhosts = {};
      showDeleteConfirm = false;
      if (onRefresh) await onRefresh();
      copyBanner = {
        tone: "emerald",
        text:
          "Removed " +
          res.deleted_count +
          " character folder(s), freed " +
          formatBytes(res.bytes_freed) +
          " (rollback backup saved).",
      };
    } catch (e) {
      copyBanner = { tone: "crimson", text: String(e) };
    } finally {
      copyBusy = false;
    }
  }

  function openCopyFor(targetChar?: CharacterSummary) {
    if (!account || !account.characters.length) return;
    prepareNew=account.characters.length===1;
    newName="";
    newRealm=mainCharTemplate?.realm||account.characters[0].realm;
    copyBanner = null;
    if (mainCharTemplate) {
      copySourceKey = mainCharTemplate.realm + "::" + mainCharTemplate.character_name;
    } else {
      copySourceKey = charKey(account.characters[0]);
    }
    if (targetChar) {
      copyTargetKey = charKey(targetChar);
      if (copySourceKey === copyTargetKey) {
        const other = account.characters.find((c) => charKey(c) !== copyTargetKey);
        if (other) copySourceKey = charKey(other);
      }
    } else {
      const other = account.characters.find((c) => charKey(c) !== copySourceKey);
      copyTargetKey = other ? charKey(other) : copySourceKey;
    }
    showCopyModal = true;
  }

  async function handleSetMainTemplate(c: CharacterSummary, autoApply = true) {
    if (!account) return;
    copyBusy = true;
    copyBanner = null;
    try {
      await setMainCharacterTemplate(account.flavor, account.account_id, c.realm, c.name, autoApply);
      if (onRefresh) await onRefresh();
      copyBanner = {
        tone: "emerald",
        text: "Main template set to " + c.name + " - " + c.realm + (autoApply ? " (auto-apply enabled)." : "."),
      };
    } catch (e) {
      copyBanner = { tone: "crimson", text: String(e) };
    } finally {
      copyBusy = false;
    }
  }

  async function handleToggleAutoApply() {
    if (!account || !mainCharTemplate) return;
    await setMainCharacterTemplate(
      account.flavor,
      account.account_id,
      mainCharTemplate.realm,
      mainCharTemplate.character_name,
      !mainCharTemplate.auto_apply_to_new_chars
    );
    if (onRefresh) await onRefresh();
  }

  async function executeCopySettings() {
    if (prepareNew && account) {
      if(!/^\p{L}{2,12}$/u.test(newName)||!newRealm||account.characters.some(ch=>ch.realm===newRealm&&ch.name.toLowerCase()===newName.toLowerCase()))return;
      copyTargetKey=newRealm+"::"+newName[0].toUpperCase()+newName.slice(1).toLowerCase();
    }
    if (!account || !copySourceKey || !copyTargetKey || copySourceKey === copyTargetKey) return;
    const [srcRealm, srcChar] = copySourceKey.split("::");
    const [dstRealm, dstChar] = copyTargetKey.split("::");
    copyBusy = true;
    copyBanner = null;
    try {
      const res = await copyCharacterSettings(
        account.flavor,
        account.account_id,
        srcRealm,
        srcChar,
        dstRealm,
        dstChar
      );
      showCopyModal = false;
      if (onRefresh) await onRefresh();
      copyBanner = {
        tone: "emerald",
        text:
          "Copied " +
          res.copied_files +
          " character files and synced " +
          res.updated_profile_addons.length +
          " addon profileKeys from " +
          res.source +
          " to " +
          res.target +
          " (rollback saved).",
      };
    } catch (e) {
      copyBanner = { tone: "crimson", text: String(e) };
    } finally {
      copyBusy = false;
    }
  }

  function formatSyncDate(iso: string): string {
    try {
      return new Date(iso).toLocaleString();
    } catch {
      return iso;
    }
  }
</script>

{#if !account}
  <div class="h-full flex items-center justify-center text-[#8E95A5] text-[13px]">
    Select a WoW account from the sidebar to inspect characters and cloud sync status.
  </div>
{:else}
  <div class="p-6 max-w-[1180px] mx-auto space-y-6">
    <!-- Account Header -->
    <div class="flex flex-wrap items-start justify-between gap-4">
      <div>
        <div class="flex flex-wrap items-center gap-2">
          <h1 class="text-[20px] font-semibold tracking-tight text-[#EDEFF5]">
            {account.nickname || account.account_id}
          </h1>
          <span class="px-2 py-0.5 rounded bg-[#161920] border border-white/[0.06] font-mono-code text-[11px] text-[#8E95A5]">
            {account.flavor.replaceAll("_","")}
          </span>
          {#if isMainAccount}
            <span class="px-2 py-0.5 rounded bg-[#5B8DEF]/15 border border-[#5B8DEF]/40 text-[10.5px] font-semibold text-[#5B8DEF]">
              MAIN ACCOUNT
            </span>
          {/if}
          {#if syncState}
            <span class="px-2 py-0.5 rounded bg-[#34C77B]/10 border border-[#34C77B]/25 text-[11px] text-[#34C77B]">
              Last sync ({syncState.provider}) - {formatSyncDate(syncState.last_synced_utc)}
            </span>
          {/if}
        </div>
        <p class="mt-1 font-mono-code text-[11.5px] text-[#5A6170]">
          {account.characters.length} character folders | {account.total_saved_vars_count} SavedVariables | {formatBytes(account.total_bytes)}
        </p>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        {#if onToggleMainAccount}
          <button
            onclick={onToggleMainAccount}
            class="px-3 py-1.5 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[12px] text-[#EDEFF5]"
          >
            {isMainAccount ? "Unset Main Account" : "Set as Main Account"}
          </button>
        {/if}
        {#if onTransfer}
          <button disabled={busy} onclick={onTransfer}
            class="px-3 py-1.5 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[12px] text-[#EDEFF5]">
            Transfer AddOns
          </button>
        {/if}
        <button
          disabled={busy}
          onclick={onOpenCompare}
          class="px-3.5 py-1.5 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[12.5px] font-medium text-[#EDEFF5] disabled:opacity-50"
        >
          Compare &amp; Restore
        </button>
        <button
          disabled={busy}
          onclick={onBackupNow}
          class="px-3.5 py-1.5 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12.5px] font-medium text-[#0B0C0F] disabled:opacity-50"
        >
          {busy ? "Syncing..." : "Backup Now"}
        </button>
      </div>
    </div>

    {#if copyBanner}
      <div
        class="px-4 py-2.5 rounded-lg border flex items-center justify-between text-[12.5px] {copyBanner.tone === 'emerald'
          ? 'bg-[#34C77B]/10 border-[#34C77B]/25 text-[#34C77B]'
          : 'bg-[#E55353]/10 border-[#E55353]/25 text-[#E55353]'}"
      >
        <span>{copyBanner.text}</span>
        <button onclick={() => (copyBanner = null)} class="font-mono-code text-[11px] opacity-80">x</button>
      </div>
    {/if}

    <!-- Top Stat Cards -->
    <div class="grid grid-cols-2 lg:grid-cols-4 gap-3">
      <div class="vault-card rounded-lg p-3.5">
        <div class="text-[11px] text-[#8E95A5]">Total Account Gold</div>
        <div class="mt-1 text-[18px] font-semibold text-[#E5B84B] tabular-nums">
          {account.total_money_copper > 0 ? formatGold(account.total_money_copper) : "--"}
        </div>
        <div class="mt-0.5 text-[10.5px] text-[#5A6170]">
          {account.total_money_copper > 0 ? "Last recorded per character" : "Log in once with WTFVault addon"}
        </div>
      </div>

      <div class="vault-card rounded-lg p-3.5">
        <div class="text-[11px] text-[#8E95A5]">Characters</div>
        <div class="mt-1 text-[18px] font-semibold text-[#EDEFF5] tabular-nums">{account.characters.length}</div>
        <div class="mt-0.5 text-[10.5px] text-[#5A6170]">{uniqueRealms.length} realm(s)</div>
      </div>

      <div class="vault-card rounded-lg p-3.5">
        <div class="text-[11px] text-[#8E95A5]">SavedVariables</div>
        <div class="mt-1 text-[18px] font-semibold text-[#EDEFF5] tabular-nums">{account.total_saved_vars_count}</div>
        <div class="mt-0.5 text-[10.5px] text-[#5A6170]">{formatBytes(account.total_bytes)} | {addonsScan?.addons.length ?? 0} addons</div>
      </div>

      <div class="vault-card rounded-lg p-3.5">
        <div class="text-[11px] text-[#8E95A5]">Main Char Template</div>
        <div class="mt-1 text-[13.5px] font-semibold text-[#EDEFF5] truncate">
          {mainCharTemplate ? mainCharTemplate.character_name + " - " + mainCharTemplate.realm : "Not set"}
        </div>
        {#if mainCharTemplate}
          <label class="mt-1 flex items-center gap-1.5 text-[10.5px] text-[#8E95A5] cursor-pointer">
            <input
              type="checkbox"
              disabled={wowRunning || busy}
              checked={mainCharTemplate.auto_apply_to_new_chars}
              onchange={handleToggleAutoApply}
              class="accent-[#5B8DEF]"
            />
            <span title={wowRunning ? "Close WoW to change the template." : "Companion copies supported profiles when a new character first logs in."}>Apply profiles on first login</span>
          </label>
        {:else}
          <div class="mt-0.5 text-[10.5px] text-[#5A6170]">Pick a character below</div>
        {/if}
      </div>
    </div>

    {#if tracker && account.characters.some(c => c.realm === tracker?.realm && c.name === tracker?.name)}
      <TrackerDetail {account} character={tracker} close={() => tracker = null} />
    {/if}
    <!-- Characters Toolbar: Search + Ghost Cleanup + Sort + Group -->
    <section class="space-y-3">
      <div class="flex flex-wrap items-center justify-between gap-2.5">
        <div class="flex flex-wrap items-center gap-2">
          <input
            type="text"
            bind:value={charQuery}
            placeholder="Search character, realm, class, guild..."
            class="w-60 px-3 py-1.5 rounded-md bg-[#161920] border border-white/[0.08] text-[12px] text-[#EDEFF5] placeholder-[#5A6170] outline-none focus:border-[#5B8DEF]/60"
          />

          <div class="flex rounded-md bg-[#161920] border border-white/[0.06] p-0.5 text-[11.5px]">
            <button
              onclick={() => (ghostMode = "active")}
              class="px-2.5 py-1 rounded {ghostMode === 'active' ? 'bg-[#1D212B] text-[#EDEFF5] font-medium' : 'text-[#8E95A5]'}"
            >
              Active ({activeCharCount})
            </button>
            <button
              onclick={() => (ghostMode = "inactive_year")}
              class="px-2.5 py-1 rounded {ghostMode === 'inactive_year' ? 'bg-[#E5A93B]/15 text-[#E5A93B] font-medium' : 'text-[#8E95A5]'}"
            >
              Inactive &gt;1y ({inactiveOverYearCount})
            </button>
            <button
              onclick={() => (ghostMode = "stale")}
              class="px-2.5 py-1 rounded {ghostMode === 'stale' ? 'bg-[#E55353]/20 text-[#E55353] font-medium' : 'text-[#8E95A5]'}"
            >
              Review inactive ({staleCharCount})
            </button>
            <button
              onclick={() => (ghostMode = "all")}
              class="px-2.5 py-1 rounded {ghostMode === 'all' ? 'bg-[#1D212B] text-[#EDEFF5] font-medium' : 'text-[#8E95A5]'}"
            >
              All ({account.characters.length})
            </button>
          </div>

          {#if ghostMode === "stale"}
            <select
              bind:value={staleThresholdDays}
              class="px-2.5 py-1 rounded-md bg-[#161920] border border-white/[0.08] text-[11.5px] text-[#EDEFF5]"
            >
              <option value={90}>Inactive &gt; 90 days</option>
              <option value={180}>Inactive &gt; 180 days</option>
              <option value={365}>Inactive &gt; 1 year</option>
            </select>
          {/if}
        </div>

        <div class="flex flex-wrap items-center gap-2 text-[12px]">
          <select
            bind:value={realmFilter}
            class="px-2.5 py-1 rounded-md bg-[#161920] border border-white/[0.08] text-[#EDEFF5] outline-none"
          >
            <option value="all">All Realms</option>
            {#each uniqueRealms as r}
              <option value={r}>{r}</option>
            {/each}
          </select>

          <select
            bind:value={sortBy}
            class="px-2.5 py-1 rounded-md bg-[#161920] border border-white/[0.08] text-[#EDEFF5] outline-none"
          >
            <option value="realm">Sort: Realm</option>
            <option value="name">Sort: Name</option>
            <option value="level">Sort: Level</option>
            <option value="ilvl">Sort: ilvl</option>
            <option value="gold">Sort: Gold</option>
            <option value="inactive">Sort: Oldest Modified</option>
            <option value="class">Sort: Class</option>
            <option value="faction">Sort: Faction</option>
          </select>

          <label class="px-2.5 py-1 rounded-md bg-[#161920] border border-white/[0.08] flex items-center gap-1.5 cursor-pointer text-[#EDEFF5]">
            <input type="checkbox" bind:checked={groupByRealm} class="accent-[#5B8DEF]" />
            <span>Group by Realm</span>
          </label>

          {#if account.flavor !== "_forever_" && onOpenArmory}
            <button
              onclick={() => onOpenArmory("eu", account.characters[0]?.realm ?? "", account.characters[0]?.name ?? "")}
              class="px-3 py-1 rounded-md bg-[#5B8DEF]/15 hover:bg-[#5B8DEF]/25 border border-[#5B8DEF]/35 text-[#5B8DEF] font-medium"
            >
              Armory Lookup
            </button>
          {/if}
          {#if account.characters.length >= 1}
            <button
              disabled={wowRunning || copyBusy}
              onclick={() => openCopyFor()}
              class="px-3 py-1 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[#EDEFF5] disabled:opacity-50"
            >
              Copy Settings...
            </button>
          {/if}
          {#if account.characters.length > 0}
            <button
              disabled={copyBusy}
              onclick={() => (showCleanupModal = true)}
              class="px-3 py-1 rounded-md bg-[#E55353]/12 hover:bg-[#E55353]/20 border border-[#E55353]/30 text-[#E55353] font-medium disabled:opacity-50"
            >
              Clean Up...
            </button>
          {/if}
        </div>
      </div>

      {#if ghostMode === "active" && inactiveOverYearCount > 0}
        <div class="px-3.5 py-2 rounded-md bg-[#161920] border border-white/[0.06] flex flex-wrap items-center justify-between gap-2 text-[11.5px] text-[#8E95A5]">
          <span>
            <strong class="text-[#EDEFF5] font-medium">{inactiveOverYearCount}</strong> character(s) inactive for more than 1 year are hidden from the main list.
          </span>
          <div class="flex items-center gap-2.5">
            <button
              onclick={() => (ghostMode = "inactive_year")}
              class="text-[#5B8DEF] hover:underline font-medium"
            >
              Show Inactive
            </button>
            <button
              onclick={() => (showCleanupModal = true)}
              class="text-[#E55353] hover:underline font-medium"
            >
              Clean Up...
            </button>
          </div>
        </div>
      {/if}

      <!-- Ghost Cleanup Action Bar -->
      {#if ghostMode === "stale" || selectedGhostTargets.length > 0}
        <div class="px-4 py-2.5 rounded-lg bg-[#161920] border border-white/[0.08] flex flex-wrap items-center justify-between gap-3 text-[12px]">
          <div class="text-[#8E95A5]">
            Showing <span class="text-[#EDEFF5] font-medium">{visibleChars.length}</span> character folder(s) |
            Selected: <span class="text-[#EDEFF5] font-medium">{selectedGhostTargets.length}</span>
            ({formatBytes(selectedGhostTargets.reduce((a, b) => a + b.bytes, 0))})
          </div>
          <div class="flex items-center gap-2">
            <button
              onclick={selectAllVisibleStale}
              class="px-2.5 py-1 rounded bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[#EDEFF5]"
            >
              Select visible inactive
            </button>
            {#if selectedGhostTargets.length > 0}
              <button
                onclick={clearGhostSelection}
                class="px-2.5 py-1 rounded bg-[#111318] border border-white/[0.08] text-[#8E95A5]"
              >
                Clear
              </button>
              <button
                disabled={wowRunning || copyBusy}
                onclick={() => (showDeleteConfirm = true)}
                class="px-3 py-1 rounded bg-[#E55353] hover:bg-[#D14343] text-[#0B0C0F] font-medium disabled:opacity-50"
              >
                Delete Selected ({selectedGhostTargets.length})
              </button>
            {/if}
          </div>
        </div>
      {/if}

      {#if visibleChars.length === 0}
        <div class="vault-card rounded-lg p-5 text-[12.5px] text-[#8E95A5]">
          No characters match the current filter.
        </div>
      {:else if groupByRealm}
        <div class="space-y-4">
          {#each realmGroups() as [realm, chars]}
            <div class="space-y-2">
              <div class="flex items-center justify-between px-1">
                <div class="text-[12px] font-semibold text-[#EDEFF5]">{realm}</div>
                <div class="text-[11px] text-[#5A6170] tabular-nums">{chars.length} character(s)</div>
              </div>
              <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-3">
                {#each chars as ch}
                  <div class="vault-card rounded-lg p-3.5 space-y-2.5 {selectedGhosts[charKey(ch)] ? 'border-[#E55353]/60' : ''}">
                    <div class="flex items-start justify-between gap-2">
                      <div class="flex items-start gap-2 min-w-0">
                        <input
                          type="checkbox"
                          checked={Boolean(selectedGhosts[charKey(ch)])}
                          onchange={() => toggleGhostSelect(ch)}
                          class="mt-1 accent-[#E55353]"
                        />
                        <div class="min-w-0">
                          <div class="flex items-center gap-1.5">
                            <span class="text-[14px] font-semibold truncate" style="color: {classColor(ch.class_file)}">
                              {ch.name}
                            </span>
                            {#if isMainTemplateChar(ch)}
                              <span class="px-1.5 py-0.2 rounded bg-[#5B8DEF]/20 border border-[#5B8DEF]/40 text-[9.5px] font-semibold text-[#5B8DEF]">
                                MAIN
                              </span>
                            {/if}
                          </div>
                          <div class="text-[11px] text-[#8E95A5]">
                            {ch.spec_name ? ch.spec_name + " " : ""}{ch.class_file ?? "Character"}
                            {#if !ch.seen_by_addon}<span class="text-[#E5A93B]"> · Log in with WTFVault, then exit WoW</span>{/if}
                            {#if ch.days_inactive != null && !ch.seen_by_addon}
                              | {ch.days_inactive}d inactive
                            {/if}
                          </div>
                        </div>
                      </div>
                      <span class="px-2 py-0.5 rounded border text-[10.5px] font-medium shrink-0 {factionColor(ch.faction)}">
                        {ch.faction ?? "--"}
                      </span>
                    </div>

                    <div class="flex flex-wrap items-center gap-2 text-[11px] tabular-nums">
                      <span class="px-1.5 py-0.5 rounded bg-[#111318] border border-white/[0.06] text-[#EDEFF5]">
                        Lv {ch.level ?? "--"}
                      </span>
                      <span class="px-1.5 py-0.5 rounded bg-[#111318] border border-white/[0.06] text-[#EDEFF5]">
                        ilvl {ch.ilvl_equipped ? Math.round(ch.ilvl_equipped) : "--"}
                      </span>
                      <span class="px-1.5 py-0.5 rounded bg-[#111318] border border-white/[0.06] text-[#E5B84B]">
                        {formatGold(ch.money_copper)}
                      </span>
                      <span class="text-[#5A6170] ml-auto">{formatBytes(ch.folder_bytes)}</span>
                    </div>
                    <div class="flex items-center justify-between gap-2 text-[11px]">
                      <span class="text-[#8E95A5]">{ch.last_seen_utc ? new Date(ch.last_seen_utc*1000).toLocaleString() : "No recorded login"}</span>
                      <button aria-pressed={Boolean(stars[starId(ch)])} title="Favorite" class="text-base text-[#E5B84B]" onclick={()=>favorite(ch)}>{stars[starId(ch)]?"★":"☆"}</button>
                    </div>
                    {#if hasNoCharacterInfo(ch)}
                      <div
                        class="text-[10.5px] text-[#E5A93B]/85 leading-snug"
                        title={account.flavor === "_forever_" ? "WoW Forever · Local files" : "Log in with Companion enabled to record character details."}
                      >
                        {account.flavor === "_forever_" ? "Local character folder" : "No data yet - log in to populate"}
                      </div>
                    {/if}

                    <div class="pt-2 border-t border-white/[0.05] flex flex-wrap items-center justify-between gap-1.5 text-[11px]">
                      {#if account.account_saved_vars.some(f => f.name === "Super Instance Tracker.lua")}
                        <button class="px-2 py-1 rounded bg-teal-400/10 text-teal-300 hover:bg-teal-400/20"
                          onclick={() => tracker = ch}>Instances</button>
                      {/if}
                      {#if account.flavor !== "_forever_"}
                      {#if onOpenArmory}
                        <button
                          onclick={() => onOpenArmory("eu", ch.realm, ch.name)}
                          class="px-2 py-0.5 rounded bg-[#5B8DEF]/15 hover:bg-[#5B8DEF]/25 border border-[#5B8DEF]/30 text-[#5B8DEF] font-medium"
                          title="Open in-app Armory & 3D character preview"
                        >
                          Armory 3D
                        </button>
                      {/if}
                      <div class="flex items-center gap-1">
                        <button
                          onclick={() => openExternalUrl(buildBlizzardArmoryUrl("eu", ch.realm, ch.name))}
                          class="px-1.5 py-0.5 rounded bg-[#111318] hover:bg-[#1D212B] border border-white/[0.07] text-[10.5px] text-[#8E95A5] hover:text-[#EDEFF5]"
                          title="Open on Blizzard Armory"
                        >
                          Blizzard
                        </button>
                        <button
                          onclick={() => openExternalUrl(buildRaiderIoUrl("eu", ch.realm, ch.name))}
                          class="px-1.5 py-0.5 rounded bg-[#111318] hover:bg-[#1D212B] border border-white/[0.07] text-[10.5px] text-[#8E95A5] hover:text-[#EDEFF5]"
                          title="Open on Raider.IO"
                        >
                          RIO
                        </button>
                      </div>
                {/if}
                    </div>

                    <div class="pt-1.5 border-t border-white/[0.04] flex items-center justify-between gap-2 text-[11px]">
                      <button
                        disabled={wowRunning || copyBusy}
                        onclick={() => handleSetMainTemplate(ch, true)}
                        class="text-[#8E95A5] hover:text-[#5B8DEF]"
                      >
                        {isMainTemplateChar(ch) ? "Main Template" : "Set as Main"}
                      </button>
                      {#if account.characters.length >= 2}
                        <button
                          disabled={wowRunning || copyBusy}
                          onclick={() => openCopyFor(ch)}
                          class="text-[#5B8DEF] hover:underline disabled:opacity-40"
                        >
                          Copy Settings to Here
                        </button>
                      {/if}
                    </div>
                  </div>
                {/each}
              </div>
            </div>
          {/each}
        </div>
      {:else}
        <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-3">
          {#each visibleChars as ch}
            <div class="vault-card rounded-lg p-3.5 space-y-2.5 {selectedGhosts[charKey(ch)] ? 'border-[#E55353]/60' : ''}">
              <div class="flex items-start justify-between gap-2">
                <div class="flex items-start gap-2 min-w-0">
                  <input
                    type="checkbox"
                    checked={Boolean(selectedGhosts[charKey(ch)])}
                    onchange={() => toggleGhostSelect(ch)}
                    class="mt-1 accent-[#E55353]"
                  />
                  <div class="min-w-0">
                    <div class="flex items-center gap-1.5">
                      <span class="text-[14px] font-semibold truncate" style="color: {classColor(ch.class_file)}">
                        {ch.name}
                      </span>
                      {#if isMainTemplateChar(ch)}
                        <span class="px-1.5 py-0.2 rounded bg-[#5B8DEF]/20 border border-[#5B8DEF]/40 text-[9.5px] font-semibold text-[#5B8DEF]">
                          MAIN
                        </span>
                      {/if}
                    </div>
                    <div class="text-[11px] text-[#8E95A5]">
                      {ch.realm} | {ch.spec_name ? ch.spec_name + " " : ""}{ch.class_file ?? ""}
                    </div>
                  </div>
                </div>
                <span class="px-2 py-0.5 rounded border text-[10.5px] font-medium shrink-0 {factionColor(ch.faction)}">
                  {ch.faction ?? "--"}
                </span>
              </div>

              <div class="flex flex-wrap items-center gap-2 text-[11px] tabular-nums">
                <span class="px-1.5 py-0.5 rounded bg-[#111318] border border-white/[0.06] text-[#EDEFF5]">
                  Lv {ch.level ?? "--"}
                </span>
                <span class="px-1.5 py-0.5 rounded bg-[#111318] border border-white/[0.06] text-[#EDEFF5]">
                  ilvl {ch.ilvl_equipped ? Math.round(ch.ilvl_equipped) : "--"}
                </span>
                <span class="px-1.5 py-0.5 rounded bg-[#111318] border border-white/[0.06] text-[#E5B84B]">
                  {formatGold(ch.money_copper)}
                </span>
                <span class="text-[#5A6170] ml-auto">{formatBytes(ch.folder_bytes)}</span>
              </div>
              <div class="flex items-center justify-between gap-2 text-[11px]">
                      <span class="text-[#8E95A5]">{ch.last_seen_utc ? new Date(ch.last_seen_utc*1000).toLocaleString() : "No recorded login"}</span>
                      <button aria-pressed={Boolean(stars[starId(ch)])} title="Favorite" class="text-base text-[#E5B84B]" onclick={()=>favorite(ch)}>{stars[starId(ch)]?"★":"☆"}</button>
                    </div>
                    {#if hasNoCharacterInfo(ch)}
                <div
                  class="text-[10.5px] text-[#E5A93B]/85 leading-snug"
                  title={account.flavor === "_forever_" ? "WoW Forever · Local files" : "Log in with Companion enabled to record character details."}
                >
                  {account.flavor === "_forever_" ? "Local character folder" : "No data yet - log in to populate"}
                </div>
              {/if}

              <div class="pt-2 border-t border-white/[0.05] flex flex-wrap items-center justify-between gap-1.5 text-[11px]">
                {#if account.account_saved_vars.some(f => f.name === "Super Instance Tracker.lua")}
                  <button class="px-2 py-1 rounded bg-teal-400/10 text-teal-300 hover:bg-teal-400/20"
                    onclick={() => tracker = ch}>Instances</button>
                {/if}
                {#if account.flavor !== "_forever_"}
                {#if onOpenArmory}
                  <button
                    onclick={() => onOpenArmory("eu", ch.realm, ch.name)}
                    class="px-2 py-0.5 rounded bg-[#5B8DEF]/15 hover:bg-[#5B8DEF]/25 border border-[#5B8DEF]/30 text-[#5B8DEF] font-medium"
                    title="Open in-app Armory & 3D character preview"
                  >
                    Armory 3D
                  </button>
                {/if}
                <div class="flex items-center gap-1">
                  <button
                    onclick={() => openExternalUrl(buildBlizzardArmoryUrl("eu", ch.realm, ch.name))}
                    class="px-1.5 py-0.5 rounded bg-[#111318] hover:bg-[#1D212B] border border-white/[0.07] text-[10.5px] text-[#8E95A5] hover:text-[#EDEFF5]"
                    title="Open on Blizzard Armory"
                  >
                    Blizzard
                  </button>
                  <button
                    onclick={() => openExternalUrl(buildRaiderIoUrl("eu", ch.realm, ch.name))}
                    class="px-1.5 py-0.5 rounded bg-[#111318] hover:bg-[#1D212B] border border-white/[0.07] text-[10.5px] text-[#8E95A5] hover:text-[#EDEFF5]"
                    title="Open on Raider.IO"
                  >
                    RIO
                  </button>
                </div>
                {/if}
              </div>

              <div class="pt-1.5 border-t border-white/[0.04] flex items-center justify-between gap-2 text-[11px]">
                <button
                  disabled={wowRunning || copyBusy}
                  onclick={() => handleSetMainTemplate(ch, true)}
                  class="text-[#8E95A5] hover:text-[#5B8DEF]"
                >
                  {isMainTemplateChar(ch) ? "Main Template" : "Set as Main"}
                </button>
                {#if account.characters.length >= 2}
                  <button
                    disabled={wowRunning || copyBusy}
                    onclick={() => openCopyFor(ch)}
                    class="text-[#5B8DEF] hover:underline disabled:opacity-40"
                  >
                    Copy Settings to Here
                  </button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  </div>

  <!-- Ghost Delete Confirmation Modal -->
  {#if showCleanupModal && account}
  <CharacterCleanupModal
    {account}
    {mainCharTemplate}
    {wowRunning}
    onClose={() => (showCleanupModal = false)}
    onCompleted={async (res) => {
      showCleanupModal = false;
      selectedGhosts = {};
      if (onRefresh) await onRefresh();
      copyBanner = {
        tone: "emerald",
        text:
          "Deleted " +
          res.deleted_count +
          " character folder(s)" +
          (res.removed_empty_realms > 0 ? " and " + res.removed_empty_realms + " empty realm(s)" : "") +
          ", freed " +
          formatBytes(res.bytes_freed) +
          " (Rollback ID: " +
          res.rollback_snapshot_id +
          ").",
      };
    }}
  />
{/if}

{#if showDeleteConfirm}
    <div class="fixed inset-0 z-50 bg-black/75 flex items-center justify-center p-4">
      <div class="w-full max-w-[460px] rounded-xl bg-[#111318] border border-white/[0.08] shadow-2xl overflow-hidden">
        <div class="px-5 py-4 border-b border-white/[0.06]">
          <h3 class="text-[15px] font-semibold text-[#EDEFF5]">Delete {selectedGhostTargets.length} Character Folder(s)?</h3>
          <p class="text-[12px] text-[#8E95A5] mt-1">
            WTFVault will save a full rollback backup of every selected folder before removing it from WTF\Account\{account.account_id}.
          </p>
        </div>
        <div class="px-5 py-3.5 bg-[#0F1116] flex items-center justify-end gap-2">
          <button
            onclick={() => (showDeleteConfirm = false)}
            class="px-3.5 py-1.5 rounded-md bg-[#161920] border border-white/[0.08] text-[12px] text-[#EDEFF5]"
          >
            Cancel
          </button>
          <button
            disabled={wowRunning || copyBusy}
            onclick={executeGhostDelete}
            class="px-4 py-1.5 rounded-md bg-[#E55353] hover:bg-[#D14343] text-[12px] font-medium text-[#0B0C0F] disabled:opacity-50"
          >
            {copyBusy ? "Removing..." : "Backup & Delete"}
          </button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Copy Character Settings Modal -->
  {#if showCopyModal}
    <div class="fixed inset-0 z-50 bg-black/75 flex items-center justify-center p-4">
      <div class="w-full max-w-[520px] rounded-xl bg-[#111318] border border-white/[0.08] shadow-2xl overflow-hidden">
        <div class="px-5 py-4 border-b border-white/[0.06] flex items-center justify-between">
          <div>
            <h3 class="text-[15px] font-semibold text-[#EDEFF5]">Copy Character Settings &amp; Addon Profiles</h3>
            <p class="text-[11.5px] text-[#8E95A5]">Clone layout, keybinds, macros, per-char SavedVariables, and account profileKeys.</p>
          </div>
          <button onclick={() => (showCopyModal = false)} class="text-[#8E95A5] hover:text-[#EDEFF5] font-mono-code">x</button>
        </div>

        <div class="p-5 space-y-4">
          <div class="space-y-2">
            <label for="copy-src" class="block text-[11.5px] text-[#8E95A5]">Source Character (copy FROM)</label>
            <select
              id="copy-src"
              bind:value={copySourceKey}
              class="w-full px-3 py-2 rounded-md bg-[#0B0C0F] border border-white/[0.08] text-[12.5px] text-[#EDEFF5]"
            >
              {#each account.characters as c}
                <option value={charKey(c)}>{c.name} - {c.realm} ({c.class_file ?? "Char"})</option>
              {/each}
            </select>
          </div>

          <div class="space-y-2">
            <label class="block text-xs"><input type="checkbox" bind:checked={prepareNew}/> Prepare a new character before first login</label>
            {#if prepareNew}
              <select class="bg-[#161920] p-2 text-xs" bind:value={newRealm}>{#each uniqueRealms as r}<option>{r}</option>{/each}</select>
              <input class="bg-[#161920] p-2 text-xs" placeholder="Exact character name" bind:value={newName} maxlength={12}/>
              <p class="text-xs text-[#8E95A5]">Only use a name you created on this realm. WoW must be closed.</p>
            {:else}
            <label for="copy-dst" class="block text-[11.5px] text-[#8E95A5]">Target Character (copy TO)</label>
            <select
              id="copy-dst"
              bind:value={copyTargetKey}
              class="w-full px-3 py-2 rounded-md bg-[#0B0C0F] border border-white/[0.08] text-[12.5px] text-[#EDEFF5]"
            >
              {#each account.characters as c}
                <option value={charKey(c)}>{c.name} - {c.realm} ({c.class_file ?? "Char"})</option>
              {/each}
            </select>
            {/if}
          </div>
        </div>

        <div class="px-5 py-3.5 border-t border-white/[0.06] bg-[#0F1116] flex items-center justify-end gap-2">
          <button
            onclick={() => (showCopyModal = false)}
            class="px-3.5 py-1.5 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[12px] text-[#EDEFF5]"
          >
            Cancel
          </button>
          <button
            disabled={wowRunning || copyBusy || !copySourceKey || (prepareNew ? !/^\p{L}{2,12}$/u.test(newName)||!newRealm||account.characters.some(ch=>ch.realm===newRealm&&ch.name.toLowerCase()===newName.toLowerCase()) : !copyTargetKey || copySourceKey === copyTargetKey)}
            onclick={executeCopySettings}
            class="px-4 py-1.5 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12px] font-medium text-[#0B0C0F] disabled:opacity-50"
          >
            {copyBusy ? "Copying..." : "Copy Settings Now"}
          </button>
        </div>
      </div>
    </div>
  {/if}
{/if}
