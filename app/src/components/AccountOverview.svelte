<script lang="ts">
  import type { AccountSummary, AddOnsScanResult } from "../lib/types";
  import { classColor, formatBytes, formatUnixUtc } from "../lib/format";

  let {
    account,
    addonsScan = null,
    wowRunning = false,
    busy = false,
    onBackupNow,
    onOpenCompare,
    onOpenTreeFile,
  }: {
    account: AccountSummary | null;
    addonsScan: AddOnsScanResult | null;
    wowRunning: boolean;
    busy: boolean;
    onBackupNow: () => void;
    onOpenCompare: () => void;
    onOpenTreeFile: (relPath: string) => void;
  } = $props();

  let addonFilter = $state("");

  let filteredAddons = $derived(
    (addonsScan?.addons ?? []).filter((a) => {
      const q = addonFilter.trim().toLowerCase();
      if (!q) return true;
      return (
        a.folder_name.toLowerCase().includes(q) ||
        a.title.toLowerCase().includes(q) ||
        a.classification.includes(q)
      );
    })
  );
</script>

{#if !account}
  <div class="h-full flex items-center justify-center p-8 text-[#8E95A5] text-[13px]">
    Select a World of Warcraft account from the left rail to inspect characters, addons, and sync status.
  </div>
{:else}
  <div class="h-full overflow-y-auto p-6 space-y-6">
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
          {#if account.companion_integrity?.populated}
            <span class="px-2 py-0.5 rounded bg-[#34C77B]/10 border border-[#34C77B]/25 text-[11px] text-[#34C77B]">
              Companion Verified
            </span>
          {:else}
            <span class="px-2 py-0.5 rounded bg-[#E5A93B]/10 border border-[#E5A93B]/25 text-[11px] text-[#E5A93B]">
              Companion Not Detected
            </span>
          {/if}
        </div>
        <div class="mt-1 font-mono-code text-[11.5px] text-[#5A6170]">
          Account ID: {account.account_id} | {account.total_saved_vars_count} SavedVariables | {formatBytes(account.total_bytes)}
        </div>
      </div>

      <div class="flex items-center gap-2">
        <button
          disabled={busy}
          onclick={onOpenCompare}
          class="px-3.5 py-2 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[12.5px] font-medium text-[#EDEFF5] disabled:opacity-50"
        >
          Compare &amp; Restore
        </button>
        <button
          disabled={busy || wowRunning}
          onclick={onBackupNow}
          class="px-3.5 py-2 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12.5px] font-medium text-[#0B0C0F] disabled:opacity-50"
        >
          {busy ? "Syncing..." : "Backup to Cloud"}
        </button>
      </div>
    </div>

    <!-- Summary Metrics -->
    <div class="grid grid-cols-4 gap-3">
      <div class="vault-card rounded-lg p-3.5">
        <div class="text-[11px] text-[#8E95A5]">Characters</div>
        <div class="mt-1 text-[20px] font-semibold tabular-nums text-[#EDEFF5]">
          {account.characters.length}
        </div>
      </div>
      <div class="vault-card rounded-lg p-3.5">
        <div class="text-[11px] text-[#8E95A5]">SavedVariables Files</div>
        <div class="mt-1 text-[20px] font-semibold tabular-nums text-[#EDEFF5]">
          {account.total_saved_vars_count}
        </div>
      </div>
      <div class="vault-card rounded-lg p-3.5">
        <div class="text-[11px] text-[#8E95A5]">Installed AddOns</div>
        <div class="mt-1 text-[20px] font-semibold tabular-nums text-[#EDEFF5]">
          {addonsScan?.addons.length ?? 0}
        </div>
      </div>
      <div class="vault-card rounded-lg p-3.5">
        <div class="text-[11px] text-[#8E95A5]">Last Companion Capture</div>
        <div class="mt-1 text-[13px] font-medium font-mono-code text-[#EDEFF5] truncate">
          {formatUnixUtc(account.companion_integrity?.last_saved_utc)}
        </div>
      </div>
    </div>

    <!-- Characters Grid -->
    <section>
      <div class="flex items-center justify-between mb-2.5">
        <h2 class="text-[13px] font-semibold text-[#EDEFF5]">Realms &amp; Characters</h2>
        <span class="text-[11px] text-[#5A6170]">Metadata enriched by WTFVault companion addon</span>
      </div>
      {#if account.characters.length === 0}
        <div class="vault-card rounded-lg p-4 text-[12.5px] text-[#8E95A5]">
          No character folders found under this account yet.
        </div>
      {:else}
        <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-2.5">
          {#each account.characters as ch}
            <div
              class="vault-card rounded-lg p-3.5 relative overflow-hidden"
              style="border-left: 3px solid {classColor(ch.class_file)};"
            >
              <div class="flex items-center justify-between gap-2">
                <div class="font-medium text-[13.5px] text-[#EDEFF5] truncate">{ch.name}</div>
                {#if ch.level}
                  <span class="text-[11px] font-mono-code text-[#8E95A5] tabular-nums">Lv {ch.level}</span>
                {/if}
              </div>
              <div class="mt-0.5 text-[11.5px] text-[#8E95A5] truncate">
                {ch.realm} {ch.spec_name ? " - " + ch.spec_name : ""}
              </div>
              <div class="mt-2.5 flex items-center justify-between text-[11px] text-[#5A6170] tabular-nums">
                <span>{ch.saved_vars_count} char SV files</span>
                <span>{formatBytes(ch.total_bytes)}</span>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>

    <!-- Installed AddOns Table -->
    <section>
      <div class="flex items-center justify-between gap-3 mb-2.5">
        <h2 class="text-[13px] font-semibold text-[#EDEFF5]">Installed AddOns ({filteredAddons.length})</h2>
        <input
          type="text"
          bind:value={addonFilter}
          placeholder="Filter addons..."
          class="w-56 px-2.5 py-1 rounded-md bg-[#111318] border border-white/[0.08] text-[12px] text-[#EDEFF5] placeholder-[#5A6170] outline-none focus:border-[#5B8DEF]/60"
        />
      </div>

      <div class="vault-card rounded-lg overflow-hidden">
        <table class="w-full text-left border-collapse text-[12px]">
          <thead>
            <tr class="border-b border-white/[0.06] text-[11px] text-[#5A6170] bg-[#13161C]">
              <th class="py-2 px-3 font-medium">AddOn</th>
              <th class="py-2 px-3 font-medium">Sync Type</th>
              <th class="py-2 px-3 font-medium">Version</th>
              <th class="py-2 px-3 font-medium">Catalog ID</th>
              <th class="py-2 px-3 font-medium text-right">Size</th>
              <th class="py-2 px-3 font-medium text-right">Settings</th>
            </tr>
          </thead>
          <tbody class="divide-y divide-white/[0.04]">
            {#each filteredAddons as addon}
              {@const svMatch = account.account_saved_vars.find(
                (sv) => sv.name.toLowerCase() === (addon.folder_name + ".lua").toLowerCase()
              )}
              <tr class="hover:bg-[#1D212B]/60">
                <td class="py-2 px-3">
                  <div class="font-medium text-[#EDEFF5]">{addon.title}</div>
                  <div class="font-mono-code text-[10.5px] text-[#5A6170]">{addon.folder_name}</div>
                </td>
                <td class="py-2 px-3">
                  {#if addon.classification === "public"}
                    <span class="px-2 py-0.5 rounded bg-white/[0.05] text-[#8E95A5] text-[10.5px]">
                      Manifest (Public)
                    </span>
                  {:else}
                    <span class="px-2 py-0.5 rounded bg-[#5B8DEF]/15 text-[#5B8DEF] text-[10.5px]">
                      Full Backup (Custom)
                    </span>
                  {/if}
                </td>
                <td class="py-2 px-3 font-mono-code text-[#8E95A5]">{addon.version || "--"}</td>
                <td class="py-2 px-3 font-mono-code text-[#5A6170]">
                  {#if addon.curse_project_id}
                    CF:{addon.curse_project_id}
                  {:else if addon.wago_id}
                    Wago:{addon.wago_id}
                  {:else}
                    Local
                  {/if}
                </td>
                <td class="py-2 px-3 text-right tabular-nums text-[#8E95A5]">
                  {formatBytes(addon.total_bytes)}
                </td>
                <td class="py-2 px-3 text-right">
                  {#if svMatch}
                    <button
                      onclick={() => onOpenTreeFile(svMatch.rel_path)}
                      class="text-[11px] text-[#5B8DEF] hover:underline"
                    >
                      Inspect Lua
                    </button>
                  {:else}
                    <span class="text-[11px] text-[#5A6170]">--</span>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>
  </div>
{/if}
