<script lang="ts">
  import { onMount } from "svelte";
  import type { AccountSummary, CharacterSummary } from "../lib/types";
  import mountDrops from "../lib/mount-drops.json";
  import mountNames from "../lib/mount-names.json";
  import MountIcon from "./MountIcon.svelte";

  let { account, character, close }: {
    account: AccountSummary; character: CharacterSummary; close: () => void;
  } = $props();
  let dialog: HTMLDialogElement;
  let now = $state(Date.now());
  let tab = $state("Active");
  let filter = $state("All");
  const normalize = (s: string) => s.toLowerCase().replace(/[\s'’\-]/g, "");
  const matches = (r: {character: string; realm: string}) =>
    r.character.toLowerCase() === character.name.toLowerCase() && normalize(r.realm) === normalize(character.realm);
  const timestamp = (t: number) => t ? new Date(t * 1000).toLocaleString() : "Unknown";
  const names: Record<string, string> = mountNames;
  const drops = Object.entries(mountDrops);
  function rewards(boss: string, instance: string, world: boolean) {
    return drops.filter(([, [source, zone]]) => normalize(source) === normalize(boss) &&
      (world || !zone || zone.split(",").some(z => normalize(z) === normalize(instance))));
  }
  let active = $derived((account.instances ?? []).filter(i => matches(i) && i.reset * 1000 > now)
    .sort((a,b) => a.reset - b.reset));
  let rows = $derived(active.filter(i => filter === "All" ||
    (filter === "Visited today" ? i.last_visit && new Date(i.last_visit*1000).toDateString() === new Date(now).toDateString()
      : i.reset * 1000 <= now + 86400000)));
  let history = $derived((account.tracker_history ?? []).filter(matches).sort((a,b) => b.last_seen - a.last_seen));
  onMount(() => {
    dialog.showModal();
    const timer = setInterval(() => now = Date.now(), 30000);
    return () => clearInterval(timer);
  });
</script>

<dialog bind:this={dialog} onclose={close} aria-label="Character instances"
  class="m-auto w-[660px] max-w-[94vw] max-h-[86vh] overflow-hidden rounded-xl border border-white/10 bg-[#10141b] text-[#EDEFF5] shadow-2xl backdrop:bg-black/65">
  <div class="flex max-h-[85vh] flex-col">
    <header class="border-b border-white/10 px-5 pt-5">
      <div class="flex justify-between gap-3">
        <div>
          <div class="text-[11px] uppercase tracking-widest text-[#80abff]">Super Instance Tracker</div>
          <h2 class="mt-1 text-lg font-semibold">{character.name} <span class="text-sm font-normal text-[#a2aab9]">· {character.realm}</span></h2>
        </div>
        <button aria-label="Close" class="size-8 rounded-md text-xl hover:bg-white/10" onclick={()=>dialog.close()}>×</button>
      </div>
      <nav class="mt-4 flex gap-5 text-sm">
        {#each ["Active", "Visits", "Boss history"] as label}
          <button class="border-b-2 pb-2 {tab===label ? 'border-[#80abff] text-[#80abff]' : 'border-transparent text-[#a2aab9]'}"
            aria-pressed={tab===label} onclick={()=>tab=label}>{label}{label==="Active" ? " · "+active.length : ""}</button>
        {/each}
      </nav>
    </header>
    <div class="min-h-0 overflow-y-auto p-5 text-xs">
      {#if tab === "Active"}
        <div class="mb-4 flex flex-wrap gap-2">
          {#each ["All","Visited today","Reset within 24h"] as label}
            <button class="rounded-md px-3 py-1.5 {filter===label ? 'bg-[#26426a]' : 'bg-white/5'}"
              aria-pressed={filter===label} onclick={()=>filter=label}>{label}</button>
          {/each}
        </div>
        {#each rows as inst,index (inst)}
          <details open={index===0} class="mb-3 rounded-lg border border-white/10 bg-[#161b24] p-3">
            <summary class="cursor-pointer">
              <strong class="text-sm">{inst.name}</strong>
              <span class="ml-1 text-[#aab4c5]">{inst.difficulty || inst.kind}</span>
              {#if inst.total}<span class="ml-2 text-[#80abff]">{inst.progress} / {inst.total} defeated</span>{/if}
              <div class="mt-1 text-[#aab4c5]">Resets {timestamp(inst.reset)}{inst.last_visit ? " · Last visit "+timestamp(inst.last_visit) : ""}</div>
            </summary>
            {#each inst.encounters as boss}
              <div class="mt-2 border-t border-white/5 pt-2">
                <div class="flex items-center justify-between gap-4">
                  <span>{boss.name}</span>
                  <span class={boss.killed===true ? "text-emerald-400" : boss.killed===false ? "text-amber-300" : "text-slate-400"}>
                    {boss.killed===true ? "Defeated" : boss.killed===false ? "Alive" : "Unknown"}
                  </span>
                </div>
                {#each rewards(boss.name,inst.name,inst.kind==="World boss") as [id]}
                  {const collected = $derived(account.mount_collection?.includes(Number(id)))}
                  <div class="mt-2 flex items-center gap-3 rounded bg-black/20 p-2">
                    <MountIcon {id}/><span class="flex-1">{names[id]}</span>
                    <span class={collected ? "text-emerald-400" : "text-slate-400"}>
                      {collected === undefined ? "Collection unknown" : collected ? "Collected" : "Not collected"}
                    </span>
                  </div>
                {/each}
              </div>
            {:else}<p class="mt-3 text-slate-400">No boss details saved.</p>{/each}
          </details>
        {:else}<p class="text-slate-400">No matching lockouts. Check Visits for previous runs.</p>{/each}
        {#if rows.length}
          <p class="mt-4 text-slate-400">Mounts reflect the last saved collection. Drop availability varies by difficulty.</p>
        {/if}
      {:else}
        {#each history.filter(h => h.kind === (tab==="Visits" ? "instances" : "encounters")) as h}
          <div class="flex items-center justify-between gap-4 border-b border-white/5 py-3">
            <div><p class="font-medium">{h.name}</p><p class="mt-1 text-slate-400">Last seen · {timestamp(h.last_seen)}</p></div>
            <span class="text-right text-[#80abff]">{tab==="Visits" ? h.visits+" visits" : h.kills+" kills · "+h.wipes+" wipes"}</span>
          </div>
        {:else}<p class="text-slate-400">No history saved for this character.</p>{/each}
      {/if}
    </div>
  </div>
</dialog>
