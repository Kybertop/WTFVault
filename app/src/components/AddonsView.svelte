<script lang="ts">
  import {openExternalUrl} from "../lib/api";
  import type { AccountSummary, AddOnsScanResult } from "../lib/types";
  import { formatBytes } from "../lib/format";

  let {
    account,
    addonsScan,
    onOpenTreeFile,
  }: {
    account: AccountSummary | null;
    addonsScan: AddOnsScanResult | null;
    onOpenTreeFile: (relPath: string) => void;
  } = $props();

  let addonQuery = $state("");
  let addonFilter = $state<"all" | "public" | "custom">("all");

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
</script>

<div class="p-6 max-w-[1180px] mx-auto space-y-5">
  <div class="flex flex-wrap items-center justify-between gap-4">
    <div>
      <h1 class="text-[20px] font-semibold tracking-tight text-[#EDEFF5]">Installed AddOns</h1>
      <p class="mt-1 text-[12.5px] text-[#8E95A5]">
        {filteredAddons.length} installed · File backup depends on your sync settings.
      </p>
    </div>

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
        placeholder="Search addons..."
        class="w-56 px-3 py-1.5 rounded-md bg-[#161920] border border-white/[0.08] text-[12px] text-[#EDEFF5] placeholder-[#5A6170] outline-none focus:border-[#5B8DEF]/60"
      />
    </div>
  </div>

  <div class="vault-card rounded-lg overflow-x-auto">
    <table class="min-w-[670px] w-full text-left border-collapse text-[12.5px]">
      <thead>
        <tr class="border-b border-white/[0.06] text-[11px] uppercase tracking-wider text-[#5A6170] bg-[#13161C]">
          <th class="py-2.5 px-4 font-medium">AddOn</th>
          <th class="py-2.5 px-3 font-medium">Source</th>
          <th class="py-2.5 px-3 font-medium">Version</th>
          <th class="py-2.5 px-3 font-medium">Find</th>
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
                  Public
                </span>
              {:else}
                <span class="px-2 py-0.5 rounded bg-[#5B8DEF]/12 border border-[#5B8DEF]/25 text-[11px] text-[#5B8DEF]">
                  Local
                </span>
              {/if}
            </td>
            <td class="py-2.5 px-3 font-mono-code text-[11.5px] text-[#8E95A5]">
              {addon.version ?? "-"}
            </td>
            <td class="py-2.5 px-3 font-mono-code text-[11px] text-[#5A6170]">
              <button class="whitespace-nowrap text-[#80ABFF] hover:underline" onclick={()=>openExternalUrl("https://www.curseforge.com/wow/search?class=addons&search="+encodeURIComponent(addon.folder_name))}>CurseForge ↗</button>
            </td>
            <td class="py-2.5 px-3 text-right tabular-nums text-[#8E95A5]">
              {formatBytes(addon.total_bytes)}
            </td>
            <td class="py-2.5 px-4 text-right">
              {#if account?.account_saved_vars.find((sv) => sv.name.toLowerCase() === (addon.folder_name + ".lua").toLowerCase())}
                <button
                  onclick={() => {
                    const m = account?.account_saved_vars.find(
                      (sv) => sv.name.toLowerCase() === (addon.folder_name + ".lua").toLowerCase()
                    );
                    if (m) onOpenTreeFile(m.rel_path);
                  }}
                  class="px-2.5 py-1 rounded bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.06] text-[11px] text-[#EDEFF5]"
                >
                  Inspect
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
</div>
