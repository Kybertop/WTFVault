<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import type { AccountSummary, NameCheckResult, RealmInfo } from "../lib/types";
  import {
    checkCharacterNameRealms,
    isTauriRuntime,
    listWowRealms,
    openExternalUrl,
  } from "../lib/api";

  let {
    accounts = [],
    onInspectCharacter,
  }: {
    accounts: AccountSummary[];
    onInspectCharacter: (region: string, realm: string, name: string) => void;
  } = $props();

  type Preset = "my_realms" | "popular" | "all";
  type ResultFilter = "all" | "available" | "taken";

  let region = $state<"eu" | "us">("eu");
  let preset = $state<Preset>("popular");
  let nameInput = $state("");
  let realmSearch = $state("");
  let allRealms = $state<RealmInfo[]>([]);
  let customSelectedSlugs = $state<Record<string, boolean>>({});
  let resultFilter = $state<ResultFilter>("all");

  let checking = $state(false);
  let totalTarget = $state(0);
  let results = $state<NameCheckResult[]>([]);
  let errorMsg = $state<string | null>(null);

  let unlisten: UnlistenFn | null = null;

  let myRealms = $derived.by(() => {
    const key = (s: string) => s.normalize("NFD").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
    const catalog = new Map<string, RealmInfo>();
    for (const r of allRealms) {
      catalog.set(key(r.name), r);
      catalog.set(key(r.slug), r);
    }
    const map = new Map<string, RealmInfo>();
    for (const acc of accounts) {
      if (acc.flavor !== "_retail_") continue;
      for (const ch of acc.characters) {
        const match = catalog.get(key(ch.realm));
        if (match) map.set(match.slug, match);
      }
    }
    return [...map.values()].sort((a, b) => a.name.localeCompare(b.name));
  });

  let popularRealms = $derived(allRealms.filter((r) => r.popular));

  let filteredAllRealms = $derived.by(() => {
    const q = realmSearch.trim().toLowerCase();
    if (!q) return allRealms;
    return allRealms.filter(
      (r) => r.name.toLowerCase().includes(q) || r.slug.includes(q)
    );
  });

  let targetRealms = $derived.by(() => {
    if (preset === "my_realms") return myRealms;
    if (preset === "popular") return popularRealms;
    const selected = allRealms.filter((r) => customSelectedSlugs[r.slug]);
    return selected.length > 0 ? selected : filteredAllRealms;
  });

  const candidate = (r: NameCheckResult) => r.status === "likely_available" || r.status === "not_indexed";
  let availableCount = $derived(
    results.filter(candidate).length
  );
  let takenCount = $derived(results.filter((r) => r.status === "taken").length);
  let errorCount = $derived(results.filter((r) => r.status === "error").length);

  let visibleResults = $derived.by(() => {
    const sorted = [...results].sort((a, b) => {
      const rank = (s: string) =>
        s === "likely_available" ? 0 : s === "not_indexed" ? 1 : s === "taken" ? 2 : 3;
      const diff = rank(a.status) - rank(b.status);
      return diff !== 0 ? diff : a.realm_name.localeCompare(b.realm_name);
    });
    if (resultFilter === "available") {
      return sorted.filter(candidate);
    }
    if (resultFilter === "taken") {
      return sorted.filter((r) => r.status === "taken");
    }
    return sorted;
  });

  async function loadRealms(r: "eu" | "us") {
    try {
      const realms = await listWowRealms(r);
      if (r !== region) return;
      allRealms = [...new Map(realms.map(x => [x.slug, x])).values()];
      customSelectedSlugs = {};
    } catch {
      if (region === r) allRealms = [];
    }
  }

  onMount(async () => {
    await loadRealms(region);
    if (myRealms.length > 0) {
      preset = "my_realms";
    }
    if (isTauriRuntime()) {
      unlisten = await listen<NameCheckResult>("name-check-result", (ev) => {
        const res = ev.payload;
        if(!checking || res.name.toLowerCase()!==nameInput.trim().toLowerCase() || res.region!==region) return;
        const idx = results.findIndex((r) => r.realm_slug === res.realm_slug);
        if (idx >= 0) {
          results[idx] = res;
        } else {
          results = [...results, res];
        }
      });
    }
  });

  onDestroy(() => {
    unlisten?.();
  });

  const accents:Record<string,string>={a:"áàâäãå",c:"çč",e:"éèêëě",i:"íìîï",n:"ñň",o:"óòôöõø",s:"š",u:"úùûüů",y:"ýÿ",z:"ž"};
  let style=$state("Moon elf");
  let suggestions=$state<string[]>([]);
  let looking=$state(false);
  let report=$state("");
  let round=0;
  function generate(seed:string) {
    const base=seed.toLowerCase().trim().normalize("NFC");
    if(validateName(base)){errorMsg=validateName(base);return []}
    errorMsg=null;
    const tails:Record<string,string[]>={"Moon elf":["thiel","ryss","aelis","lune","veth","dorei"],"Orc":["grom","zhar","mok","thrak","gar","zug"],"Mage":["arion","ethys","astra","veil","yrix","mir"],"Rogue":["vex","ryn","shade","nyx","sil","kael"]};
    const stem=base.slice(0,Math.max(2,Math.ceil(base.length*.6)));
    const choices=new Set<string>();
    const add=(s:string)=>{if(s!==base && !validateName(s)) choices.add(s[0].toUpperCase()+s.slice(1))};
    const ends=tails[style];
    for(let i=0;i<ends.length;i++){
      const end=ends[(round+i)%ends.length];
      add(stem.slice(0,12-end.length)+end);
      const idx=(round+i)%base.length;
      const variants=accents[base[idx]];
      if(variants) add(base.slice(0,idx)+variants[round%variants.length]+base.slice(idx+1));
      add(end.slice(0,2)+base.slice(-Math.min(8,base.length)));
    }
    round++;
    return [...choices];
  }
  async function alternatives(row:NameCheckResult){
    const choices=generate(row.name);
    looking=true; suggestions=[]; report="Checking "+row.realm_name+"…";
    let errors=0;
    try {
      for(const name of choices.slice(0,12)){
        const [r]=await checkCharacterNameRealms(row.region,name,[{name:row.realm_name,slug:row.realm_slug,region:row.region,popular:false}]);
        if(r && candidate(r)) suggestions.push(name);
        if(!r||r.status==="error") errors++;
        if(suggestions.length===5||errors>=2)break;
      }
      report=row.realm_name+" · "+suggestions.length+" not indexed"+(errors?" · Some lookups failed":"");
    }catch(e){report=String(e)}finally{looking=false}
  }

  function switchRegion(r: "eu" | "us") {
    if (region === r || looking || checking) return;
    report=''; suggestions=[];
    region = r;
    allRealms = [];
    results = [];
    loadRealms(r);
  }

  function validateName(raw: string): string | null {
    const trimmed = raw.trim();
    const chars = [...trimmed];
    if (chars.length < 2 || chars.length > 12) {
      return "WoW character names must be between 2 and 12 letters.";
    }
    if (!/^\p{L}+$/u.test(trimmed)) {
      return "WoW character names can only contain letters (no spaces, digits, or symbols).";
    }
    return null;
  }

  async function runCheck(overrideRealms?: RealmInfo[]) {
    if (checking || looking) return;
    const validationErr = validateName(nameInput);
    if (validationErr) {
      errorMsg = validationErr;
      return;
    }
    const list = overrideRealms ?? targetRealms;
    if (list.length === 0) {
      errorMsg = "Select at least one realm to check.";
      return;
    }
    errorMsg = null;
    checking = true;
    if (!overrideRealms) {
      results = [];
      resultFilter = "all";
      totalTarget = list.length;
    }
    try {
      const finalRes = await checkCharacterNameRealms(region, nameInput.trim(), list);
      if (overrideRealms) {
        for (const r of finalRes) {
          const idx = results.findIndex((x) => x.realm_slug === r.realm_slug);
          if (idx >= 0) results[idx] = r;
          else results = [...results, r];
        }
      } else {
        results = finalRes;
      }
    } catch (e) {
      errorMsg = String(e);
    } finally {
      checking = false;
    }
  }

  function retrySingleRealm(row: NameCheckResult) {
    runCheck([
      {
        name: row.realm_name,
        slug: row.realm_slug,
        region: row.region,
        popular: false,
      },
    ]);
  }

  function toggleCustomRealm(slug: string) {
    customSelectedSlugs = {
      ...customSelectedSlugs,
      [slug]: !customSelectedSlugs[slug],
    };
  }
</script>

<div class="p-6 max-w-[1160px] mx-auto space-y-5">
  <div class="flex flex-wrap items-start justify-between gap-4">
    <div>
      <h1 class="text-[20px] font-semibold text-[#EDEFF5] tracking-tight">Name Availability Checker</h1>
      <p class="text-[12.5px] text-[#8E95A5] mt-0.5">
        Search public character profiles on EU and US Retail realms.
      </p>
    </div>

    <div class="inline-flex items-center rounded-lg bg-[#111318] border border-white/[0.08] p-0.5">
      <button
        onclick={() => switchRegion("eu")}
        class="px-3 py-1 rounded-md text-[12px] font-medium {region === 'eu'
          ? 'bg-[#5B8DEF] text-[#0B0C0F]'
          : 'text-[#8E95A5] hover:text-[#EDEFF5]'}"
      >
        EU ({region === "eu" ? allRealms.length || 268 : 268})
      </button>
      <button
        onclick={() => switchRegion("us")}
        class="px-3 py-1 rounded-md text-[12px] font-medium {region === 'us'
          ? 'bg-[#5B8DEF] text-[#0B0C0F]'
          : 'text-[#8E95A5] hover:text-[#EDEFF5]'}"
      >
        US ({region === "us" ? allRealms.length || 246 : 246})
      </button>
    </div>
  </div>

  <details class="vault-card rounded-lg p-4 text-xs space-y-3">
    <summary class="cursor-pointer font-semibold">Name studio · Accents and custom variants</summary>
    <p>Start with a name below. Accent support varies by realm. Only WoW confirms availability.</p>
    <div class="flex flex-wrap gap-1">
      {#each [...Object.values(accents).join("")] as letter}
        <button class="px-2 py-1 bg-white/5 hover:bg-white/15 rounded" disabled={looking||checking||nameInput.length>=12} onclick={()=>{nameInput+=letter;results=[]}}>{letter}</button>
      {/each}
    </div>
    <select class="bg-[#1D212B] rounded p-2" bind:value={style}>{#each ["Moon elf","Orc","Mage","Rogue"] as kind}<option>{kind}</option>{/each}</select>
    <button disabled={looking||checking} class="ml-3 text-[#80ABFF]" onclick={()=>{report="Generated · unchecked";suggestions=generate(nameInput).slice(0,5)}}>Generate variants</button>
  </details>
  {#if report}
    <div class="flex flex-wrap items-center gap-2 text-xs"><span>{report}</span>
    {#each suggestions as name}<button class="rounded bg-[#233650] p-2" disabled={looking||checking} onclick={()=>{nameInput=name;results=[]}}>{name}</button>{/each}</div>
  {/if}
  <!-- Search & Realm Preset Card -->
  <div class="vault-card rounded-xl p-4 space-y-4">
    <form
      onsubmit={(e) => {
        e.preventDefault();
        runCheck();
      }}
      class="flex flex-wrap items-center gap-2.5"
    >
      <input
        type="text"
        bind:value={nameInput}
        disabled={checking||looking} oninput={()=>{results=[];report='';suggestions=[]}}
        maxlength={12}
        placeholder="Enter character name (2-12 letters)..."
        class="flex-1 min-w-[220px] px-3 py-2 rounded-lg bg-[#0B0C0F] border border-white/[0.1] text-[13px] text-[#EDEFF5] placeholder:text-[#5A6170] focus:outline-none focus:border-[#5B8DEF]"
      />
      <button
        type="submit"
        disabled={checking || looking || targetRealms.length === 0}
        class="px-4 py-2 rounded-lg bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[#0B0C0F] text-[12.5px] font-semibold disabled:opacity-50"
      >
        {checking
          ? "Checking (" + results.length + "/" + totalTarget + ")..."
          : "Check " + targetRealms.length + " Realm" + (targetRealms.length === 1 ? "" : "s")}
      </button>
    </form>

    <!-- Preset Pills -->
    <div class="flex flex-wrap items-center gap-2">
      <button
        onclick={() => (preset = "my_realms")}
        class="px-3 py-1.5 rounded-md text-[12px] border {preset === 'my_realms'
          ? 'bg-[#1D212B] border-[#5B8DEF]/50 text-[#EDEFF5] font-medium'
          : 'bg-[#111318] border-white/[0.08] text-[#8E95A5] hover:text-[#EDEFF5]'}"
      >
        My Realms ({myRealms.length})
      </button>
      <button
        onclick={() => (preset = "popular")}
        class="px-3 py-1.5 rounded-md text-[12px] border {preset === 'popular'
          ? 'bg-[#1D212B] border-[#5B8DEF]/50 text-[#EDEFF5] font-medium'
          : 'bg-[#111318] border-white/[0.08] text-[#8E95A5] hover:text-[#EDEFF5]'}"
      >
        Popular {region.toUpperCase()} ({popularRealms.length})
      </button>
      <button
        onclick={() => (preset = "all")}
        class="px-3 py-1.5 rounded-md text-[12px] border {preset === 'all'
          ? 'bg-[#1D212B] border-[#5B8DEF]/50 text-[#EDEFF5] font-medium'
          : 'bg-[#111318] border-white/[0.08] text-[#8E95A5] hover:text-[#EDEFF5]'}"
      >
        All {region.toUpperCase()} Realms ({allRealms.length})
      </button>
    </div>

    <!-- Custom Realm Picker when All Realms is active -->
    {#if preset === "all"}
      <div class="rounded-lg bg-[#0B0C0F] border border-white/[0.08] p-3 space-y-2.5">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <input
            type="text"
            bind:value={realmSearch}
            placeholder="Filter realms by name..."
            class="w-[240px] px-2.5 py-1 rounded-md bg-[#161920] border border-white/[0.08] text-[12px] text-[#EDEFF5] placeholder:text-[#5A6170] focus:outline-none focus:border-[#5B8DEF]"
          />
          <div class="flex items-center gap-2 text-[11.5px] text-[#8E95A5]">
            <span>
              {Object.values(customSelectedSlugs).filter(Boolean).length} custom selected (leave empty to check all {filteredAllRealms.length} shown)
            </span>
            {#if Object.values(customSelectedSlugs).some(Boolean)}
              <button
                onclick={() => (customSelectedSlugs = {})}
                class="px-2 py-0.5 rounded bg-[#161920] border border-white/[0.08] text-[#EDEFF5]"
              >
                Clear Selection
              </button>
            {/if}
          </div>
        </div>
        <div class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-5 gap-1.5 max-h-[160px] overflow-y-auto pr-1">
          {#each filteredAllRealms as realm}
            <label class="flex items-center gap-1.5 px-2 py-1 rounded bg-[#111318] hover:bg-[#161920] border border-white/[0.05] text-[11.5px] text-[#EDEFF5] cursor-pointer truncate">
              <input
                type="checkbox"
                checked={Boolean(customSelectedSlugs[realm.slug])}
                onchange={() => toggleCustomRealm(realm.slug)}
                class="accent-[#5B8DEF]"
              />
              <span class="truncate">{realm.name}</span>
            </label>
          {/each}
        </div>
      </div>
    {/if}

    {#if errorMsg}
      <div class="px-3 py-2 rounded-lg bg-[#E55353]/10 border border-[#E55353]/30 text-[12px] text-[#E55353]">
        {errorMsg}
      </div>
    {/if}

    <div class="text-[11px] text-[#5A6170]">
      “Not indexed” means one directory found no profile and the other could not confirm. Only WoW confirms availability.
    </div>
  </div>

  <!-- Results Summary & Table -->
  {#if results.length > 0 || checking}
    <div class="vault-card rounded-xl overflow-hidden">
      <div class="px-4 py-3 bg-[#111318] border-b border-white/[0.08] flex flex-wrap items-center justify-between gap-3">
        <div class="flex items-center gap-3 text-[12.5px]">
          <span class="text-[#3FB950] font-semibold tabular-nums">{availableCount} {availableCount === 1 ? "Candidate" : "Candidates"}</span>
          <span class="text-[#5A6170]">/</span>
          <span class="text-[#E5A03F] font-semibold tabular-nums">{takenCount} Taken</span>
          {#if errorCount > 0}
            <span class="text-[#5A6170]">/</span>
            <span class="text-[#8E95A5] tabular-nums">{errorCount} {errorCount === 1 ? "Error" : "Errors"}</span>
          {/if}
          {#if checking}
            <span class="text-[11px] text-[#5B8DEF] ml-2">
              Scanning {results.length} / {totalTarget}...
            </span>
          {/if}
        </div>

        <div class="inline-flex items-center rounded-md bg-[#0B0C0F] border border-white/[0.08] p-0.5 text-[11.5px]">
          <button
            onclick={() => (resultFilter = "all")}
            class="px-2.5 py-1 rounded {resultFilter === 'all' ? 'bg-[#1D212B] text-[#EDEFF5]' : 'text-[#8E95A5]'}"
          >
            All ({results.length})
          </button>
          <button
            onclick={() => (resultFilter = "available")}
            class="px-2.5 py-1 rounded {resultFilter === 'available' ? 'bg-[#1D212B] text-[#3FB950]' : 'text-[#8E95A5]'}"
          >
            Candidates ({availableCount})
          </button>
          <button
            onclick={() => (resultFilter = "taken")}
            class="px-2.5 py-1 rounded {resultFilter === 'taken' ? 'bg-[#1D212B] text-[#E5A03F]' : 'text-[#8E95A5]'}"
          >
            Taken Only ({takenCount})
          </button>
        </div>
      </div>

      <div class="divide-y divide-white/[0.05] max-h-[520px] overflow-y-auto">
        {#each visibleResults as row}
          <div class="px-4 py-2.5 flex flex-wrap items-center justify-between gap-3 hover:bg-[#161920]/70">
            <div class="flex items-center gap-3 min-w-0">
              {#if row.status === "likely_available"}
                <span class="px-2 py-0.5 rounded bg-[#3FB950]/15 border border-[#3FB950]/35 text-[11px] font-medium text-[#3FB950] w-[112px] text-center shrink-0">
                  Likely Available
                </span>
              {:else if row.status === "not_indexed"}
                <span class="px-2 py-0.5 rounded bg-[#80ABFF]/10 border border-[#80ABFF]/30 text-[11px] font-medium text-[#80ABFF] w-[112px] text-center shrink-0">
                  Not indexed
                </span>
              {:else if row.status === "taken"}
                <span class="px-2 py-0.5 rounded bg-[#E55353]/15 border border-[#E55353]/35 text-[11px] font-medium text-[#E55353] w-[112px] text-center shrink-0">
                  Taken
                </span>
              {:else}
                <span class="px-2 py-0.5 rounded bg-white/[0.06] border border-white/[0.1] text-[11px] font-medium text-[#8E95A5] w-[112px] text-center shrink-0">
                  Error
                </span>
              {/if}

              <div class="min-w-0">
                <div class="text-[13px] font-medium text-[#EDEFF5] truncate">
                  {row.realm_name}
                  <span class="text-[11px] text-[#5A6170] font-mono ml-1">({row.region.toUpperCase()})</span>
                </div>
                <div class="text-[11px] text-[#8E95A5] truncate">
                  {#if row.status === "taken"}
                    {#if row.character_class || row.character_race || row.guild}
                      {[row.character_race, row.character_class, row.guild ? "<" + row.guild + ">" : null]
                        .filter(Boolean)
                        .join(" | ")}
                    {:else}
                      Indexed on Blizzard Armory
                    {/if}
                  {:else if row.status === "likely_available"}
                    Not found on Raider.IO or Blizzard Armory
                  {:else if row.status === "not_indexed"}
                    {row.source === "raiderio" ? "No Raider.IO profile · Armory unavailable" : "No Armory profile · Raider.IO unconfirmed"}
                  {:else}
                    {row.error_message ?? "Request failed"}
                  {/if}
                </div>
              </div>
            </div>

            <div class="flex items-center gap-2 shrink-0">
              <span class="text-[10.5px] font-mono text-[#5A6170] tabular-nums">{row.latency_ms} ms</span>
              {#if row.status === "taken"}
                <button
                  disabled={checking||looking}
                  class="text-xs text-[#80ABFF]" onclick={()=>alternatives(row)}>Find alternatives</button>
                <button
                  onclick={() => onInspectCharacter(row.region, row.realm_name, row.name)}
                  class="px-2.5 py-1 rounded-md bg-[#5B8DEF]/15 hover:bg-[#5B8DEF]/25 border border-[#5B8DEF]/35 text-[11.5px] font-medium text-[#5B8DEF]"
                >
                  Inspect in 3D
                </button>
                <button
                  onclick={() => openExternalUrl(row.armory_url)}
                  class="px-2 py-1 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[11px] text-[#8E95A5] hover:text-[#EDEFF5]"
                >
                  Armory
                </button>
              {:else if row.status === "error" || row.status === "not_indexed"}
                <button
                  onclick={() => retrySingleRealm(row)}
                  disabled={checking || looking}
                  class="px-2.5 py-1 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[11px] text-[#EDEFF5]"
                >
                  Retry
                </button>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    </div>
  {/if}
</div>
