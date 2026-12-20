<script lang="ts">
  import type {
    AccountSummary,
    AddOnsScanResult,
    CharacterSummary,
    MainCharacterRef,
  } from "../lib/types";
  import { copyCharacterSettings, setMainCharacterTemplate } from "../lib/api";
  import { classColor, formatBytes, formatGold } from "../lib/format";

  let {
    account,
    addonsScan,
    wowRunning = false,
    busy = false,
    isMainAccount = false,
    mainCharTemplate = null,
    onToggleMainAccount,
    onRefresh,
    onBackupNow,
    onOpenCompare,
    onOpenTreeFile,
  }: {
    account: AccountSummary | null;
    addonsScan: AddOnsScanResult | null;
    wowRunning: boolean;
    busy: boolean;
    isMainAccount?: boolean;
    mainCharTemplate?: MainCharacterRef | null;
    onToggleMainAccount?: () => void;
    onRefresh?: () => Promise<void>;
    onBackupNow: () => void;
    onOpenCompare: () => void;
    onOpenTreeFile: (relPath: string) => void;
  } = $props();

  type CharSortKey = "realm" | "name" | "level" | "ilvl" | "gold" | "class" | "faction";

  let sortBy = $state<CharSortKey>("realm");
  let groupByRealm = $state(true);
  let realmFilter = $state<string>("all");
  let addonQuery = $state("");
  let addonFilter = $state<"all" | "public" | "custom">("all");

  // Copy Character Settings Modal state
  let showCopyModal = $state(false);
  let copySourceKey = $state("");
  let copyTargetKey = $state("");
  let copyBusy = $state(false);
  let copyBanner = $state<{ tone: "emerald" | "crimson"; text: string } | null>(null);

  let uniqueRealms = $derived(
    account ? [...new Set(account.characters.map((c) => c.realm))].sort((a, b) => a.localeCompare(b)) : []
  );

  function sortChars(list: CharacterSummary[]): CharacterSummary[] {
    return [...list].sort((a, b) => {
      if (sortBy === "realm") return a.realm.localeCompare(b.realm) || a.name.localeCompare(b.name);
      if (sortBy === "name") return a.name.localeCompare(b.name);
      if (sortBy === "level") return (b.level ?? 0) - (a.level ?? 0) || a.name.localeCompare(b.name);
      if (sortBy === "ilvl") return (b.ilvl_equipped ?? 0) - (a.ilvl_equipped ?? 0) || a.name.localeCompare(b.name);
      if (sortBy === "gold") return (b.money_copper ?? 0) - (a.money_copper ?? 0) || a.name.localeCompare(b.name);
      if (sortBy === "class") return (a.class_file ?? "").localeCompare(b.class_file ?? "") || a.name.localeCompare(b.name);
      return (a.faction ?? "ZZZ").localeCompare(b.faction ?? "ZZZ") || a.name.localeCompare(b.name);
    });
  }

  let visibleChars = $derived(
    account
      ? sortChars(
          account.characters.filter((c) => realmFilter === "all" || c.realm === realmFilter)
        )
      : []
  );

  let realmGroups = $derived(() => {
    const map = new Map<string, CharacterSummary[]>();
    for (const ch of visibleChars) {
      const arr = map.get(ch.realm) ?? [];
      arr.push(ch);
      map.set(ch.realm, arr);
    }
    return [...map.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  });

  let filteredAddons = $derived(
    (addonsScan?.addons ?? []).filter((a) => {
      if (addonFilter !== "all" && a.classification !== addonFilter) return false;
      if (addonQuery.trim()) {
        const q = addonQuery.trim().toLowerCase();
        return a.title.toLowerCase().includes(q) || a.folder_name.toLowerCase().includes(q);
      }
      return true;
    })
  );

  function charKey(c: CharacterSummary): string {
    return c.realm + "::" + c.name;
  }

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

  function openCopyFor(targetChar?: CharacterSummary) {
    if (!account || account.characters.length < 2) return;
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
        text: "Main template set to " + c.name + " - " + c.realm + (autoApply ? " (auto-apply to new characters enabled)." : "."),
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
</script>

{#if !account}
  <div class="h-full flex items-center justify-center text-[#8E95A5] text-[13px]">
    Select a WoW account from the sidebar to inspect characters, addons, and cloud sync status.
  </div>
{:else}
  <div class="p-6 max-w-[1180px] mx-auto space-y-6">
    <!-- Account Header -->
    <div class="flex flex-wrap items-start justify-between gap-4">
      <div>
        <div class="flex items-center gap-2.5">
          <h1 class="text-[20px] font-semibold tracking-tight text-[#EDEFF5]">
            {account.nickname || account.account_id}
          </h1>
          <span class="px-2 py-0.5 rounded bg-[#161920] border border-white/[0.06] font-mono-code text-[11px] text-[#8E95A5]">
            {account.flavor}
          </span>
          {#if isMainAccount}
            <span class="px-2 py-0.5 rounded bg-[#5B8DEF]/15 border border-[#5B8DEF]/40 text-[10.5px] font-semibold text-[#5B8DEF]">
              MAIN ACCOUNT
            </span>
          {/if}
          {#if account.companion_integrity?.populated}
            <span class="px-2 py-0.5 rounded bg-[#34C77B]/10 border border-[#34C77B]/25 text-[11px] text-[#34C77B]">
              Companion Verified
            </span>
          {/if}
        </div>
        <p class="mt-1 font-mono-code text-[11.5px] text-[#5A6170]">
          ID: {account.account_id} | {account.characters.length} characters | {account.total_saved_vars_count} SavedVariables | {formatBytes(account.total_bytes)}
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

    <!-- Top Stat Cards (including Total Gold) -->
    <div class="grid grid-cols-2 lg:grid-cols-4 gap-3">
      <div class="vault-card rounded-lg p-3.5">
        <div class="text-[11px] text-[#8E95A5]">Total Account Gold</div>
        <div class="mt-1 text-[18px] font-semibold text-[#E5B84B] tabular-nums">
          {account.total_money_copper > 0 ? formatGold(account.total_money_copper) : "--"}
        </div>
        <div class="mt-0.5 text-[10.5px] text-[#5A6170]">
          {account.total_money_copper > 0 ? "Sum of logged-in characters" : "Log in once with WTFVault addon"}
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
        <div class="mt-0.5 text-[10.5px] text-[#5A6170]">{formatBytes(account.total_bytes)} uncompressed</div>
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
              checked={mainCharTemplate.auto_apply_to_new_chars}
              onchange={handleToggleAutoApply}
              class="accent-[#5B8DEF]"
            />
            <span>Auto-apply to new chars</span>
          </label>
        {:else}
          <div class="mt-0.5 text-[10.5px] text-[#5A6170]">Pick a character below</div>
        {/if}
      </div>
    </div>

    <!-- Characters Section with Sort / Group / Filter / Copy -->
    <section class="space-y-3">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <h2 class="text-[12px] font-semibold uppercase tracking-wider text-[#8E95A5]">
          Characters ({visibleChars.length})
        </h2>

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
            <option value="class">Sort: Class</option>
            <option value="faction">Sort: Faction</option>
          </select>

          <label class="px-2.5 py-1 rounded-md bg-[#161920] border border-white/[0.08] flex items-center gap-1.5 cursor-pointer text-[#EDEFF5]">
            <input type="checkbox" bind:checked={groupByRealm} class="accent-[#5B8DEF]" />
            <span>Group by Realm</span>
          </label>

          {#if account.characters.length >= 2}
            <button
              disabled={wowRunning || copyBusy}
              onclick={() => openCopyFor()}
              class="px-3 py-1 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[#EDEFF5] disabled:opacity-50"
            >
              Copy Settings...
            </button>
          {/if}
        </div>
      </div>

      {#if visibleChars.length === 0}
        <div class="vault-card rounded-lg p-5 text-[12.5px] text-[#8E95A5]">
          No characters discovered yet. Log into World of Warcraft with the WTFVault companion addon to capture level, ilvl, gold, faction, and specs.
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
                  <div class="vault-card rounded-lg p-3.5 space-y-2.5">
                    <div class="flex items-start justify-between gap-2">
                      <div class="min-w-0">
                        <div class="flex items-center gap-1.5">
                          <span class="text-[14px] font-semibold truncate" style="color: {classColor(ch.class_file)}">
                            {ch.name}
                          </span>
                          {#if isMainTemplateChar(ch)}
                            <span class="px-1.5 py-0.2 rounded bg-[#5B8DEF]/20 border border-[#5B8DEF]/40 text-[9.5px] font-semibold text-[#5B8DEF]">
                              MAIN TEMPLATE
                            </span>
                          {/if}
                        </div>
                        <div class="text-[11.5px] text-[#8E95A5]">
                          {ch.spec_name ? ch.spec_name + " " : ""}{ch.class_file ?? "Character"}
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
                      <span class="text-[#5A6170] ml-auto">{ch.saved_vars_count} SV</span>
                    </div>

                    <div class="pt-2 border-t border-white/[0.05] flex items-center justify-between gap-2 text-[11px]">
                      <button
                        disabled={copyBusy}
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
            <div class="vault-card rounded-lg p-3.5 space-y-2.5">
              <div class="flex items-start justify-between gap-2">
                <div class="min-w-0">
                  <div class="flex items-center gap-1.5">
                    <span class="text-[14px] font-semibold truncate" style="color: {classColor(ch.class_file)}">
                      {ch.name}
                    </span>
                    {#if isMainTemplateChar(ch)}
                      <span class="px-1.5 py-0.2 rounded bg-[#5B8DEF]/20 border border-[#5B8DEF]/40 text-[9.5px] font-semibold text-[#5B8DEF]">
                        MAIN TEMPLATE
                      </span>
                    {/if}
                  </div>
                  <div class="text-[11.5px] text-[#8E95A5]">
                    {ch.realm} | {ch.spec_name ? ch.spec_name + " " : ""}{ch.class_file ?? ""}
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
                <span class="text-[#5A6170] ml-auto">{ch.saved_vars_count} SV</span>
              </div>

              <div class="pt-2 border-t border-white/[0.05] flex items-center justify-between gap-2 text-[11px]">
                <button
                  disabled={copyBusy}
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

    <!-- Installed AddOns Table -->
    <section class="space-y-3">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <h2 class="text-[12px] font-semibold uppercase tracking-wider text-[#8E95A5]">
          Installed AddOns ({filteredAddons.length})
        </h2>
        <div class="flex items-center gap-2">
          <div class="flex rounded-md bg-[#161920] border border-white/[0.06] p-0.5 text-[11.5px]">
            <button
              onclick={() => (addonFilter = "all")}
              class="px-2.5 py-1 rounded {addonFilter === 'all' ? 'bg-[#1D212B] text-[#EDEFF5]' : 'text-[#8E95A5]'}"
            >
              All
            </button>
            <button
              onclick={() => (addonFilter = "public")}
              class="px-2.5 py-1 rounded {addonFilter === 'public' ? 'bg-[#1D212B] text-[#EDEFF5]' : 'text-[#8E95A5]'}"
            >
              Public
            </button>
            <button
              onclick={() => (addonFilter = "custom")}
              class="px-2.5 py-1 rounded {addonFilter === 'custom' ? 'bg-[#1D212B] text-[#EDEFF5]' : 'text-[#8E95A5]'}"
            >
              Custom
            </button>
          </div>
          <input
            type="text"
            bind:value={addonQuery}
            placeholder="Filter addons..."
            class="w-48 px-2.5 py-1 rounded-md bg-[#161920] border border-white/[0.08] text-[12px] text-[#EDEFF5] placeholder-[#5A6170] outline-none focus:border-[#5B8DEF]/60"
          />
        </div>
      </div>

      <div class="vault-card rounded-lg overflow-hidden">
        <table class="w-full text-left border-collapse text-[12.5px]">
          <thead>
            <tr class="border-b border-white/[0.06] text-[11px] uppercase tracking-wider text-[#5A6170] bg-[#13161C]">
              <th class="py-2.5 px-4 font-medium">AddOn</th>
              <th class="py-2.5 px-3 font-medium">Sync Type</th>
              <th class="py-2.5 px-3 font-medium">Version</th>
              <th class="py-2.5 px-3 font-medium">ID</th>
              <th class="py-2.5 px-3 font-medium text-right">Size</th>
              <th class="py-2.5 px-4 font-medium text-right">Settings</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-white/[0.04]">
            {#each filteredAddons as addon}
              <tr class="hover:bg-[#1D212B]/60">
                <td class="py-2.5 px-4">
                  <div class="font-medium text-[#EDEFF5]">{addon.title}</div>
                  <div class="font-mono-code text-[11px] text-[#5A6170]">{addon.folder_name}</div>
                </td>
                <td class="py-2.5 px-3">
                  {#if addon.classification === "public"}
                    <span class="px-2 py-0.5 rounded bg-white/[0.04] border border-white/[0.06] text-[11px] text-[#8E95A5]">
                      Manifest
                    </span>
                  {:else}
                    <span class="px-2 py-0.5 rounded bg-[#5B8DEF]/12 border border-[#5B8DEF]/25 text-[11px] text-[#5B8DEF]">
                      Custom Backup
                    </span>
                  {/if}
                </td>
                <td class="py-2.5 px-3 font-mono-code text-[11.5px] text-[#8E95A5]">
                  {addon.version ?? "-"}
                </td>
                <td class="py-2.5 px-3 font-mono-code text-[11px] text-[#5A6170]">
                  {#if addon.curse_project_id}CF:{addon.curse_project_id}{:else if addon.wago_id}Wago:{addon.wago_id}{:else}Local{/if}
                </td>
                <td class="py-2.5 px-3 text-right tabular-nums text-[#8E95A5]">
                  {formatBytes(addon.total_bytes)}
                </td>
                <td class="py-2.5 px-4 text-right">
                  {#if account.account_saved_vars.find((sv) => sv.name.toLowerCase() === (addon.folder_name + ".lua").toLowerCase())}
                    <button
                      onclick={() => {
                        const m = account.account_saved_vars.find(
                          (sv) => sv.name.toLowerCase() === (addon.folder_name + ".lua").toLowerCase()
                        );
                        if (m) onOpenTreeFile(m.rel_path);
                      }}
                      class="px-2 py-1 rounded bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.06] text-[11px] text-[#EDEFF5]"
                    >
                      Inspect Lua
                    </button>
                  {:else}
                    <span class="text-[11px] text-[#5A6170]">-</span>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>
  </div>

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
          {#if wowRunning}
            <div class="px-3 py-2 rounded bg-[#E55353]/10 border border-[#E55353]/25 text-[12px] text-[#E55353]">
              Close World of Warcraft before copying character settings so live files are not overwritten.
            </div>
          {/if}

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
          </div>

          <div class="p-3 rounded-md bg-[#161920] border border-white/[0.06] text-[11.5px] text-[#8E95A5] space-y-1">
            <div class="font-medium text-[#EDEFF5]">Safe &amp; Automatic Rollback:</div>
            <div>- Copies per-character SavedVariables, keybinds, macros, chat &amp; layout files.</div>
            <div>- Surgically updates account-level AceDB / ElvUI / Details / Plater profileKeys.</div>
            <div>- Saves an automatic rollback backup of target files before modifying anything.</div>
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
            disabled={wowRunning || copyBusy || !copySourceKey || !copyTargetKey || copySourceKey === copyTargetKey}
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
