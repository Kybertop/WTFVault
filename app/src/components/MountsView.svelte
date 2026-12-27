<script lang="ts">
  import type { AccountSummary } from "../lib/types";
  import MountIcon from "./MountIcon.svelte";
  import catalog from "../lib/mount-names.json";
  let {account, inspect}: {account:AccountSummary|null; inspect:(path:string)=>void}=$props();
  let query=$state("");
  let sort=$state<"km"|"summons"|"seconds">("km");
  const names:Record<string,string>=catalog;
  let all=$derived((account?.mounts??[]).map(m=>({...m,name:names[m.id]??("Mount #"+m.id)})));
  let totals=$derived(all.reduce((s,m)=>({km:s.km+m.km,seconds:s.seconds+m.seconds,summons:s.summons+m.summons}),{km:0,seconds:0,summons:0}));
  let rows=$derived(all.filter(m=>m.name.toLowerCase().includes(query.trim().toLowerCase())).sort((a,b)=>b[sort]-a[sort]));
  const distance=(n:number)=>n.toLocaleString(undefined,{maximumFractionDigits:2})+" km";
  const duration=(n:number)=>Math.floor(n/3600)+"h "+Math.floor(n/60%60)+"m";
</script>
<section class="p-6 space-y-5">
  <div class="flex justify-between gap-3 items-center">
    <div><h1 class="text-xl font-semibold">Mounts</h1><p class="text-xs text-[#8E95A5]">Mounto · {account?.nickname || account?.account_id || "Select an account"}</p></div>
    {#if account?.account_saved_vars.some(f=>f.name==="Mounto.lua")}
      <button class="text-xs text-[#80ABFF]" onclick={()=>inspect("SavedVariables/Mounto.lua")}>Mounto settings →</button>
    {/if}
  </div>
  <div class="grid grid-cols-3 gap-3">
    {#each [["Distance",distance(totals.km)],["Time mounted",duration(totals.seconds)],["Summons",totals.summons.toLocaleString()]] as card}
      <div class="vault-card rounded-lg p-4"><div class="text-xs text-[#8E95A5]">{card[0]}</div><div class="mt-1 text-lg font-semibold tabular-nums">{card[1]}</div></div>
    {/each}
  </div>
  <div class="flex flex-wrap gap-2 text-xs">
    <input class="vault-card px-3 py-2 rounded-md flex-1" placeholder="Find a mount" bind:value={query}/>
    <select class="bg-[#161920] px-3 rounded-md" bind:value={sort}><option value="km">Distance</option><option value="seconds">Time mounted</option><option value="summons">Summons</option></select>
  </div>
  <div class="vault-card rounded-lg overflow-auto">
    <table class="w-full text-xs text-right tabular-nums">
      <thead class="text-[#8E95A5]"><tr><th class="p-3 text-left">Mount · {rows.length}</th><th>Distance</th><th>Time</th><th class="p-3">Summons</th></tr></thead>
      <tbody>{#each rows as row}
        <tr class="border-t border-white/5 hover:bg-white/5"><td class="text-left p-3 w-1/2"><div class="flex items-center gap-3"><MountIcon id={row.id}/><div class="flex-1">{row.name}
          <div class="mt-2 h-1 rounded bg-white/5"><div class="bg-[#5B8DEF] h-full rounded" style:width={100*row[sort]/Math.max(rows[0][sort],0.001)+"%"}></div></div>
        </div></div></td><td>{distance(row.km)}</td><td>{duration(row.seconds)}</td><td class="p-3">{row.summons}</td></tr>
      {:else}<tr><td class="text-center p-8 text-[#8E95A5]" colspan="4">{all.length ? "No matching mounts." : "No Mounto stats saved for this account."}</td></tr>{/each}</tbody>
    </table>
  </div>
</section>
