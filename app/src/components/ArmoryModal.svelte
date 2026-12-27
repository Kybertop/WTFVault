<script lang="ts">
  import type { ArmoryProfile } from "../lib/types";
  import { getArmoryProfile, openExternalUrl } from "../lib/api";
  import instanceArt from "../lib/instances.json";
  const art: {raids:Record<string,string>; dungeons:Record<string,string>; seasons:Record<string,string[]>}=instanceArt;
  import CharacterModel3D from "./CharacterModel3D.svelte";

  let {
    initialRegion = "eu",
    initialRealm = "",
    initialName = "",
    onClose,
  }: {
    initialRegion?: string;
    initialRealm: string;
    initialName: string;
    onClose: () => void;
  } = $props();

  let region = $state("eu");
  let realm = $state("");
  let name = $state("");

  let activeTab = $state<"overview" | "mythicplus" | "raids" | "collections">("overview");
  let showEmptyExpansions = $state(false);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let profile = $state<ArmoryProfile | null>(null);

  let initializedKey = "";

  $effect(() => {
    const key = initialRegion + "::" + initialRealm + "::" + initialName;
    if (key !== initializedKey) {
      initializedKey = key;
      region = (initialRegion || "eu").toLowerCase();
      realm = initialRealm || "";
      name = initialName || "";
      if (realm.trim() && name.trim()) {
        loadProfile(false);
      }
    }
  });

  async function loadProfile(forceRefresh = false) {
    if (!realm.trim() || !name.trim()) {
      error = "Enter both realm and character name to inspect.";
      return;
    }
    loading = true;
    error = null;
    try {
      profile = await getArmoryProfile(region, realm.trim(), name.trim(), forceRefresh);
    } catch (e) {
      error = String(e);
      profile = null;
    } finally {
      loading = false;
    }
  }

  function qualityColor(q: number): string {
    switch (q) {
      case 5:
        return "#FF8000";
      case 4:
        return "#A335EE";
      case 3:
        return "#0070DD";
      case 2:
        return "#1EFF00";
      default:
        return "#EDEFF5";
    }
  }

  function classColorByName(cls: string): string {
    const map: Record<string, string> = {
      "death knight": "#C41E3A",
      "demon hunter": "#A330C9",
      druid: "#FF7C0A",
      evoker: "#33937F",
      hunter: "#AAD372",
      mage: "#3FC7EB",
      monk: "#00FF98",
      paladin: "#F48CBA",
      priest: "#FFFFFF",
      rogue: "#FFF468",
      shaman: "#0070DD",
      warlock: "#8788EE",
      warrior: "#C69B6D",
    };
    return map[cls.toLowerCase()] ?? "#EDEFF5";
  }

  function formatDuration(ms: number): string {
    if (!ms || ms <= 0) return "--:--";
    const totalSec = Math.floor(ms / 1000);
    const min = Math.floor(totalSec / 60);
    const sec = totalSec % 60;
    return min + ":" + String(sec).padStart(2, "0");
  }

  function formatRarity(pct: number): string {
    if (pct < 0.01) return "<0.01%";
    if (pct < 1) return pct.toFixed(2) + "%";
    return pct.toFixed(1) + "%";
  }

  function rarityBadgeStyle(pct: number): string {
    if (pct <= 0.25) return "bg-[#FF8000]/15 text-[#FF8000] border-[#FF8000]/35";
    if (pct <= 1.0) return "bg-[#A335EE]/15 text-[#C084FC] border-[#A335EE]/35";
    if (pct <= 3.0) return "bg-[#5B8DEF]/15 text-[#5B8DEF] border-[#5B8DEF]/35";
    return "bg-white/[0.06] text-[#8E95A5] border-white/[0.1]";
  }

  function slotLabel(slot: string): string {
    const map: Record<string, string> = {
      head: "Head",
      neck: "Neck",
      shoulder: "Shoulders",
      back: "Cloak",
      chest: "Chest",
      shirt: "Shirt",
      tabard: "Tabard",
      wrist: "Wrists",
      hands: "Hands",
      waist: "Waist",
      legs: "Legs",
      feet: "Feet",
      finger1: "Ring 1",
      finger2: "Ring 2",
      trinket1: "Trinket 1",
      trinket2: "Trinket 2",
      mainhand: "Main Hand",
      offhand: "Off Hand",
    };
    return map[slot] ?? slot;
  }

  let visibleExpansions = $derived(
    (profile?.expansion_history ?? []).filter((exp) => {
      if (showEmptyExpansions) return true;
      const hasMp = exp.mp_seasons.some((s) => s.score > 0);
      const hasRaid = exp.raids.some(
        (r) => r.normal_killed > 0 || r.heroic_killed > 0 || r.mythic_killed > 0
      );
      return hasMp || hasRaid;
    })
  );
</script>

<div class="fixed inset-0 z-50 bg-black/75 backdrop-blur-sm flex items-center justify-center p-4">
  <div class="w-full max-w-[1160px] max-h-[92vh] rounded-xl bg-[#111318] border border-white/[0.1] shadow-2xl flex flex-col overflow-hidden">
    <!-- Top Lookup & Modal Bar -->
    <div class="px-5 py-3 bg-[#0B0C0F] border-b border-white/[0.08] flex flex-wrap items-center justify-between gap-3">
      <div class="flex items-center gap-2.5">
        <svg class="w-4 h-4 text-[#5B8DEF]" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
          <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" />
        </svg>
        <span class="text-[13px] font-semibold text-[#EDEFF5]">Character Armory</span>
      </div>

      <!-- Manual Lookup Form -->
      <form
        onsubmit={(e) => {
          e.preventDefault();
          loadProfile(false);
        }}
        class="flex items-center gap-1.5 flex-wrap"
      >
        <select
          bind:value={region}
          class="px-2 py-1 rounded-md bg-[#161920] border border-white/[0.08] text-[12px] text-[#EDEFF5] focus:outline-none focus:border-[#5B8DEF]"
        >
          <option value="eu">EU</option>
          <option value="us">US</option>
        </select>
        <input
          type="text"
          bind:value={realm}
          placeholder="Realm (e.g. Tarren Mill)"
          class="w-[150px] px-2.5 py-1 rounded-md bg-[#161920] border border-white/[0.08] text-[12px] text-[#EDEFF5] placeholder:text-[#5A6170] focus:outline-none focus:border-[#5B8DEF]"
        />
        <input
          type="text"
          bind:value={name}
          placeholder="Character name"
          class="w-[140px] px-2.5 py-1 rounded-md bg-[#161920] border border-white/[0.08] text-[12px] text-[#EDEFF5] placeholder:text-[#5A6170] focus:outline-none focus:border-[#5B8DEF]"
        />
        <button
          type="submit"
          disabled={loading}
          class="px-3 py-1 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[#0B0C0F] text-[12px] font-semibold disabled:opacity-50"
        >
          {loading ? "Loading..." : "Inspect"}
        </button>
      </form>

      <div class="flex items-center gap-1.5">
        {#if profile}
          <button
            onclick={() => loadProfile(true)}
            disabled={loading}
            class="px-2.5 py-1 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[11.5px] text-[#8E95A5] hover:text-[#EDEFF5] disabled:opacity-50"
            title="Force refresh live data"
          >
            Refresh
          </button>
        {/if}
        <button
          onclick={onClose}
          class="p-1.5 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[#8E95A5] hover:text-[#EDEFF5]"
          aria-label="Close Armory"
        >
          <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
            <path d="M18 6L6 18M6 6l12 12" />
          </svg>
        </button>
      </div>
    </div>

    <!-- Body -->
    <div class="flex-1 overflow-y-auto p-5 space-y-5">
      {#if loading && !profile}
        <div class="py-20 text-center space-y-2">
          <div class="text-[14px] font-medium text-[#EDEFF5]">Fetching Armory, Raider.IO, Mounts & 3D Model...</div>
          <div class="text-[12px] text-[#8E95A5]">
            Querying Raider.IO multi-expansion history, Blizzard Worldsoul Armory, and Wago DB2 appearance table.
          </div>
        </div>
      {:else if error}
        <div class="rounded-lg bg-[#E55353]/10 border border-[#E55353]/30 p-4 text-[12.5px] text-[#E55353]">
          {error}
        </div>
      {:else if profile}
        <!-- Character Summary Banner -->
        <div class="rounded-xl bg-[#161920] border border-white/[0.08] p-4 flex flex-wrap items-center justify-between gap-4">
          <div class="flex items-center gap-3.5 min-w-0">
            {#if profile.avatar_url}
              <img
                src={profile.avatar_url}
                alt={profile.name}
                class="w-14 h-14 rounded-lg border border-white/[0.12] object-cover bg-[#0B0C0F] shrink-0"
              />
            {:else}
              <div class="w-14 h-14 rounded-lg border border-white/[0.12] bg-[#0B0C0F] flex items-center justify-center text-[18px] font-semibold text-[#5A6170] shrink-0">
                {profile.name.slice(0, 1).toUpperCase()}
              </div>
            {/if}

            <div class="min-w-0">
              <div class="flex items-center gap-2 flex-wrap">
                <h2 class="text-[18px] font-semibold truncate" style="color: {classColorByName(profile.class_name)}">
                  {profile.name}
                </h2>
                {#if profile.current_title}
                  <span class="px-2 py-0.5 rounded bg-[#1D212B] border border-white/[0.08] text-[11px] text-[#EDEFF5]">
                    {profile.current_title}
                  </span>
                {/if}
                {#if profile.guild_name}
                  <span class="text-[12px] text-[#8E95A5]">&lt;{profile.guild_name}&gt;</span>
                {/if}
              </div>
              <div class="text-[12px] text-[#8E95A5] mt-0.5">
                {profile.level ? "Lv " + profile.level + " " : ""}{profile.race}
                {profile.active_spec ? " " + profile.active_spec : ""} {profile.class_name}
                | {profile.realm} ({profile.region.toUpperCase()})
                {#if profile.companion_enriched}
                  <span class="ml-1.5 px-1.5 py-0.2 rounded bg-[#3FB950]/15 border border-[#3FB950]/30 text-[10px] text-[#3FB950]">
                    Companion Enriched
                  </span>
                {/if}
              </div>
            </div>
          </div>

          <!-- Quick Stats & External Links -->
          <div class="flex items-center gap-3 flex-wrap">
            <div class="grid grid-cols-4 gap-2 text-center">
              <div class="px-3 py-1.5 rounded-lg bg-[#111318] border border-white/[0.06]">
                <div class="text-[10px] uppercase tracking-wider text-[#5A6170]">iLvl</div>
                <div class="text-[14px] font-semibold font-mono text-[#EDEFF5] tabular-nums">
                  {profile.item_level_equipped ?? "--"}
                </div>
              </div>
              <div class="px-3 py-1.5 rounded-lg bg-[#111318] border border-white/[0.06]">
                <div class="text-[10px] uppercase tracking-wider text-[#5A6170]">M+ Score</div>
                <div
                  class="text-[14px] font-semibold font-mono tabular-nums"
                  style="color: {profile.current_mp_score > 0 ? profile.current_mp_color : '#8E95A5'}"
                >
                  {profile.current_mp_score > 0 ? Math.round(profile.current_mp_score) : "--"}
                </div>
              </div>
              <div class="px-3 py-1.5 rounded-lg bg-[#111318] border border-white/[0.06]">
                <div class="text-[10px] uppercase tracking-wider text-[#5A6170]">Achieve</div>
                <div class="text-[14px] font-semibold font-mono text-[#EDEFF5] tabular-nums">
                  {profile.achievement_points != null ? profile.achievement_points.toLocaleString() : "--"}
                </div>
              </div>
              <div class="px-3 py-1.5 rounded-lg bg-[#111318] border border-white/[0.06]">
                <div class="text-[10px] uppercase tracking-wider text-[#5A6170]">Mounts</div>
                <div class="text-[14px] font-semibold font-mono text-[#EDEFF5] tabular-nums">
                  {profile.mounts_collected != null ? profile.mounts_collected.toLocaleString() : "--"}
                </div>
              </div>
            </div>

            <div class="flex items-center gap-1.5">
              <button
                onclick={() => openExternalUrl(profile!.armory_url)}
                class="px-2.5 py-1.5 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[11.5px] text-[#EDEFF5]"
              >
                Blizzard Armory
              </button>
              <button
                onclick={() => openExternalUrl(profile!.raiderio_url)}
                class="px-2.5 py-1.5 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[11.5px] text-[#EDEFF5]"
              >
                Raider.IO
              </button>
            </div>
          </div>
        </div>

        <!-- Tabs -->
        <div class="flex items-center gap-1 border-b border-white/[0.08]">
          {#each [
            { id: "overview", label: "Overview & 3D Preview" },
            { id: "mythicplus", label: "Mythic+ & History" },
            { id: "raids", label: "Raids & History" },
            { id: "collections", label: "Mounts & Titles" },
          ] as tab}
            <button
              onclick={() => (activeTab = tab.id as any)}
              class="px-4 py-2 text-[12.5px] font-medium border-b-2 transition-colors {activeTab === tab.id
                ? 'border-[#5B8DEF] text-[#EDEFF5]'
                : 'border-transparent text-[#8E95A5] hover:text-[#EDEFF5]'}"
            >
              {tab.label}
            </button>
          {/each}
        </div>

        <!-- TAB 1: Overview & 3D Preview -->
        {#if activeTab === "overview"}
          <div class="grid grid-cols-1 lg:grid-cols-12 gap-5">
            <div class="lg:col-span-7">
              {#key profile}
              <CharacterModel3D
                config={profile.model_3d}
                fallbackRenderUrl={profile.main_render_url}
                fallbackBgUrl={profile.render_bg_url}
                characterName={profile.name}
              />
              {/key}
            </div>

            <div class="lg:col-span-5 rounded-xl bg-[#161920] border border-white/[0.08] p-4 flex flex-col max-h-[500px]">
              <div class="flex items-center justify-between mb-3">
                <div class="text-[12.5px] font-semibold text-[#EDEFF5]">Equipped Gear</div>
                <div class="text-[11px] text-[#8E95A5] font-mono">
                  {profile.item_level_equipped ?? "--"} equipped / {profile.item_level_total ?? "--"} bag
                </div>
              </div>

              {#if profile.gear.length === 0}
                <div class="text-[12px] text-[#5A6170] py-8 text-center">
                  No gear details available from Raider.IO for this character.
                </div>
              {:else}
                <div class="flex-1 overflow-y-auto space-y-1.5 pr-1">
                  {#each profile.gear as item}
                    <div class="px-2.5 py-2 rounded-lg bg-[#111318] border border-white/[0.05] flex items-center justify-between gap-2">
                      <div class="min-w-0">
                        <div class="flex items-center gap-1.5">
                          <span class="text-[10px] uppercase tracking-wider text-[#5A6170] w-[62px] shrink-0">
                            {slotLabel(item.slot)}
                          </span>
                          <span
                            class="text-[12px] font-medium truncate"
                            style="color: {qualityColor(item.item_quality)}"
                            title={item.name}
                          >
                            {item.name}
                          </span>
                        </div>
                        {#if item.enchants.length > 0 || item.gems.length > 0}
                          <div class="text-[10.5px] text-[#8E95A5] pl-[68px] truncate mt-0.5">
                            {[...item.enchants, ...item.gems].join(" | ")}
                          </div>
                        {/if}
                      </div>
                      <div class="flex items-center gap-1.5 shrink-0">
                        {#if item.transmog_item_id}
                          <span class="px-1.5 py-0.2 rounded bg-[#A335EE]/15 text-[9.5px] text-[#C084FC]">
                            TMOG
                          </span>
                        {/if}
                        <span class="text-[12px] font-mono font-semibold text-[#EDEFF5] tabular-nums">
                          {item.item_level}
                        </span>
                      </div>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          </div>
        {/if}

        <!-- TAB 2: Mythic+ & History -->
        {#if activeTab === "mythicplus"}
          <div class="space-y-5">
            <!-- Ranks Row -->
            {#if profile.mp_ranks?.overall || profile.mp_ranks?.class_rank}
              <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
                {#if profile.mp_ranks.overall}
                  <div class="rounded-lg bg-[#161920] border border-white/[0.08] p-3.5 flex items-center justify-between">
                    <div class="text-[12px] font-semibold text-[#EDEFF5]">Overall M+ Ranks</div>
                    <div class="flex items-center gap-4 text-[12px] font-mono tabular-nums">
                      <span class="text-[#8E95A5]">World <strong class="text-[#EDEFF5]">#{profile.mp_ranks.overall.world.toLocaleString()}</strong></span>
                      <span class="text-[#8E95A5]">Region <strong class="text-[#EDEFF5]">#{profile.mp_ranks.overall.region.toLocaleString()}</strong></span>
                      <span class="text-[#8E95A5]">Realm <strong class="text-[#EDEFF5]">#{profile.mp_ranks.overall.realm.toLocaleString()}</strong></span>
                    </div>
                  </div>
                {/if}
                {#if profile.mp_ranks.class_rank}
                  <div class="rounded-lg bg-[#161920] border border-white/[0.08] p-3.5 flex items-center justify-between">
                    <div class="text-[12px] font-semibold text-[#EDEFF5]">{profile.class_name} Ranks</div>
                    <div class="flex items-center gap-4 text-[12px] font-mono tabular-nums">
                      <span class="text-[#8E95A5]">World <strong class="text-[#EDEFF5]">#{profile.mp_ranks.class_rank.world.toLocaleString()}</strong></span>
                      <span class="text-[#8E95A5]">Region <strong class="text-[#EDEFF5]">#{profile.mp_ranks.class_rank.region.toLocaleString()}</strong></span>
                      <span class="text-[#8E95A5]">Realm <strong class="text-[#EDEFF5]">#{profile.mp_ranks.class_rank.realm.toLocaleString()}</strong></span>
                    </div>
                  </div>
                {/if}
              </div>
            {/if}

            <!-- Best Runs Current Season -->
            <div class="space-y-2.5">
              <div class="text-[12.5px] font-semibold text-[#EDEFF5]">Current Season Best Runs</div>
              {#if profile.mp_best_runs.length === 0}
                <div class="rounded-lg bg-[#161920] border border-white/[0.06] p-4 text-[12px] text-[#8E95A5]">
                  No Mythic+ runs recorded for the current season.
                </div>
              {:else}
                <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-2.5">
                  {#each profile.mp_best_runs as run}
                    <div class="rounded-lg bg-[#161920] border border-white/[0.08] p-3 space-y-1.5">
                      {#if art.dungeons[run.dungeon] || run.icon_url}
                        <img src={art.dungeons[run.dungeon] || run.icon_url || ""} alt="" loading="lazy" class="rounded-md object-cover w-full h-20" onerror={(e)=>e.currentTarget.setAttribute("hidden","")} />
                      {/if}
                      <div class="flex items-center justify-between gap-2">
                        <span class="text-[12px] font-semibold text-[#EDEFF5] truncate" title={run.dungeon}>
                          {run.dungeon}
                        </span>
                        <span class="px-2 py-0.5 rounded bg-[#5B8DEF]/15 border border-[#5B8DEF]/30 text-[11px] font-mono font-semibold text-[#5B8DEF]">
                          +{run.mythic_level}{"+".repeat(Math.min(run.num_keystone_upgrades, 3))}
                        </span>
                      </div>

                      <div class="flex items-center justify-between text-[11px] font-mono pt-1 border-t border-white/[0.05]">
                        <span class="text-[#8E95A5]">{formatDuration(run.clear_time_ms)} / {formatDuration(run.par_time_ms)}</span>
                        <span class="text-[#EDEFF5] font-semibold">{run.score.toFixed(1)}</span>
                      </div>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>

            <!-- Season History Grouped by Expansion -->
            <div class="space-y-3">
              <div class="flex items-center justify-between">
                <div class="text-[12.5px] font-semibold text-[#EDEFF5]">Mythic+ Season History by Expansion</div>
                <label class="flex items-center gap-1.5 text-[11.5px] text-[#8E95A5] cursor-pointer">
                  <input type="checkbox" bind:checked={showEmptyExpansions} class="accent-[#5B8DEF]" />
                  <span>Show empty expansions</span>
                </label>
              </div>

              {#if visibleExpansions.length === 0}
                <div class="rounded-lg bg-[#161920] border border-white/[0.06] p-4 text-[12px] text-[#8E95A5]">
                  No historical Mythic+ scores recorded.
                </div>
              {:else}
                <div class="space-y-3">
                  {#each visibleExpansions as exp}
                    {#if exp.mp_seasons.length > 0}
                      <div class="rounded-lg bg-[#161920] border border-white/[0.08] p-3.5 space-y-2.5">
                        <div class="text-[12px] font-semibold text-[#EDEFF5]">{exp.expansion_name}</div>
                        <div class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 gap-2">
                          {#each exp.mp_seasons as s}
                            <div class="rounded-md bg-[#111318] border border-white/[0.06] p-2.5 flex flex-col justify-between">
                              {#if art.seasons[s.slug]}
                                <div class="flex gap-0.5 overflow-hidden rounded mb-2">
                                  {#each art.seasons[s.slug] as dungeon}
                                    {#if art.dungeons[dungeon]}<img src={art.dungeons[dungeon]} loading="lazy" alt="" title={dungeon} class="min-w-0 flex-1 h-12 object-cover" onerror={(e)=>e.currentTarget.setAttribute("hidden","")} />{/if}
                                  {/each}
                                </div>
                              {/if}
                              <div class="text-[11px] text-[#8E95A5]">{s.label}</div>
                              <div
                                class="text-[16px] font-mono font-semibold tabular-nums mt-1"
                                style="color: {s.score > 0 ? s.color : '#5A6170'}"
                              >
                                {s.score > 0 ? s.score.toFixed(1) : "0"}
                              </div>
                              {#if s.score > 0}
                                <div class="text-[10px] text-[#5A6170] font-mono mt-0.5">
                                  {[
                                    s.tank > 0 ? "T:" + Math.round(s.tank) : "",
                                    s.healer > 0 ? "H:" + Math.round(s.healer) : "",
                                    s.dps > 0 ? "D:" + Math.round(s.dps) : "",
                                  ]
                                    .filter(Boolean)
                                    .join(" ")}
                                </div>
                              {/if}
                            </div>
                          {/each}
                        </div>
                      </div>
                    {/if}
                  {/each}
                </div>
              {/if}
            </div>
          </div>
        {/if}

        <!-- TAB 3: Raids & History -->
        {#if activeTab === "raids"}
          <div class="space-y-4">
            <div class="flex items-center justify-between">
              <div class="text-[12.5px] font-semibold text-[#EDEFF5]">Raid Progression by Expansion</div>
              <label class="flex items-center gap-1.5 text-[11.5px] text-[#8E95A5] cursor-pointer">
                <input type="checkbox" bind:checked={showEmptyExpansions} class="accent-[#5B8DEF]" />
                <span>Show unplayed expansions</span>
              </label>
            </div>

            {#if visibleExpansions.length === 0}
              <div class="rounded-lg bg-[#161920] border border-white/[0.06] p-4 text-[12px] text-[#8E95A5]">
                No raid progression recorded on Raider.IO.
              </div>
            {:else}
              {#each visibleExpansions as exp}
                {#if exp.raids.length > 0}
                  <div class="rounded-lg bg-[#161920] border border-white/[0.08] p-4 space-y-3">
                    <div class="text-[13px] font-semibold text-[#EDEFF5]">{exp.expansion_name}</div>
                    <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
                      {#each exp.raids as raid}
                        <div class="rounded-lg bg-[#111318] border border-white/[0.06] p-3 space-y-2">
                          <div class="flex items-center justify-between gap-2">
                            {#if art.raids[raid.slug]}
                              <img class="w-10 h-10 rounded-lg shrink-0" alt="" loading="lazy" src={"https://cdn.raiderio.net/images/wow/icons/large/"+art.raids[raid.slug]+".jpg"} onerror={(e)=>e.currentTarget.setAttribute("hidden","")}/>
                            {/if}
                            <span class="flex-1 text-[12px] font-medium text-[#EDEFF5] truncate" title={raid.name}>{raid.name}</span>
                            <span class="px-2 py-0.5 rounded bg-[#1D212B] border border-white/[0.08] text-[11px] font-mono text-[#EDEFF5] shrink-0">
                              {raid.summary || "0/" + raid.total_bosses}
                            </span>
                          </div>
                          <div class="space-y-1.5 text-[10.5px] font-mono">
                            {#each [
                              { label: "N", killed: raid.normal_killed, color: "#3FB950" },
                              { label: "H", killed: raid.heroic_killed, color: "#5B8DEF" },
                              { label: "M", killed: raid.mythic_killed, color: "#A335EE" },
                            ] as diff}
                              <div class="flex items-center gap-2">
                                <span class="w-4 text-[#8E95A5]">{diff.label}</span>
                                <div class="flex-1 h-1.5 rounded-full bg-white/[0.06] overflow-hidden">
                                  <div
                                    class="h-full rounded-full"
                                    style="width: {raid.total_bosses > 0 ? Math.min(100, (diff.killed / raid.total_bosses) * 100) : 0}%; background-color: {diff.color};"
                                  ></div>
                                </div>
                                <span class="w-10 text-right text-[#8E95A5] tabular-nums">
                                  {diff.killed}/{raid.total_bosses}
                                </span>
                              </div>
                            {/each}
                          </div>
                        </div>
                      {/each}
                    </div>
                  </div>
                {/if}
              {/each}
            {/if}
          </div>
        {/if}

        <!-- TAB 4: Mounts & Titles -->
        {#if activeTab === "collections"}
          <div class="grid grid-cols-1 lg:grid-cols-2 gap-5">
            <!-- Rarest Mounts -->
            <div class="rounded-xl bg-[#161920] border border-white/[0.08] p-4 space-y-3">
              <div class="flex items-center justify-between">
                <div>
                  <div class="text-[13px] font-semibold text-[#EDEFF5]">Rarest Collected Mounts</div>
                  <div class="text-[11px] text-[#8E95A5]">
                    Sorted by lowest active playerbase ownership (MountsRarity / DataForAzeroth)
                  </div>
                </div>
                <div class="text-right">
                  <div class="text-[10px] uppercase tracking-wider text-[#5A6170]">Total Mounts</div>
                  <div class="text-[15px] font-mono font-semibold text-[#EDEFF5] tabular-nums">
                    {profile.mounts_collected != null ? profile.mounts_collected.toLocaleString() : "--"}
                  </div>
                </div>
              </div>

              {#if profile.rarest_mounts.length === 0}
                <div class="rounded-lg bg-[#111318] border border-white/[0.05] p-4 text-[12px] text-[#8E95A5]">
                  No mount collection data returned for this character.
                </div>
              {:else}
                <div class="space-y-2 max-h-[400px] overflow-y-auto pr-1">
                  {#each profile.rarest_mounts as mount}
                    <div class="p-2.5 rounded-lg bg-[#111318] border border-white/[0.06] flex items-center justify-between gap-3">
                      <div class="flex items-center gap-2.5 min-w-0">
                        {#if mount.render_url}
                          <img
                            src={mount.render_url}
                            alt={mount.name}
                            class="w-10 h-10 rounded-md object-cover bg-[#0B0C0F] border border-white/[0.08] shrink-0"
                          />
                        {:else}
                          <div class="w-10 h-10 rounded-md bg-[#0B0C0F] border border-white/[0.08] flex items-center justify-center text-[10px] font-mono text-[#5A6170] shrink-0">
                            #{mount.mount_id}
                          </div>
                        {/if}
                        <div class="min-w-0">
                          <div class="text-[12.5px] font-medium text-[#EDEFF5] truncate">{mount.name}</div>
                          <div class="text-[10.5px] text-[#5A6170] font-mono">Mount ID {mount.mount_id}</div>
                        </div>
                      </div>
                      <span class="px-2 py-0.5 rounded border text-[11px] font-mono font-semibold shrink-0 {rarityBadgeStyle(mount.rarity_percent)}">
                        {formatRarity(mount.rarity_percent)}
                      </span>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>

            <!-- Rarest Titles & Achievements -->
            <div class="rounded-xl bg-[#161920] border border-white/[0.08] p-4 space-y-3">
              <div class="flex items-center justify-between">
                <div>
                  <div class="text-[13px] font-semibold text-[#EDEFF5]">Rarest Titles</div>
                  <div class="text-[11px] text-[#8E95A5]">
                    {#if profile.titles_count != null}
                      {profile.titles_count} known titles synced from WTFVault Companion Addon
                    {:else}
                      Log in once with WTFVault Companion v0.2.3+ to sync full known titles
                    {/if}
                  </div>
                </div>
                <div class="text-right">
                  <div class="text-[10px] uppercase tracking-wider text-[#5A6170]">Achievements</div>
                  <div class="text-[15px] font-mono font-semibold text-[#EDEFF5] tabular-nums">
                    {profile.achievement_points != null ? profile.achievement_points.toLocaleString() : "--"}
                  </div>
                </div>
              </div>

              {#if profile.current_title}
                <div class="px-3 py-2 rounded-lg bg-[#111318] border border-[#5B8DEF]/25 flex items-center justify-between">
                  <span class="text-[11px] text-[#8E95A5]">Active Title</span>
                  <span class="text-[12.5px] font-semibold text-[#EDEFF5]">{profile.current_title}</span>
                </div>
              {/if}

              {#if profile.rarest_titles.length === 0}
                <div class="rounded-lg bg-[#111318] border border-white/[0.05] p-4 text-[12px] text-[#8E95A5] space-y-1.5">
                  <div>No rare prestige titles detected yet.</div>
                  <div class="text-[11px] text-[#5A6170]">
                    Blizzard's public Armory page only shows the currently equipped title. Logging into this character with the WTFVault Companion Addon (v0.2.3+) automatically records all known titles for rarity ranking.
                  </div>
                </div>
              {:else}
                <div class="space-y-2 max-h-[340px] overflow-y-auto pr-1">
                  {#each profile.rarest_titles as title}
                    <div class="p-2.5 rounded-lg bg-[#111318] border border-white/[0.06] flex items-center justify-between gap-2">
                      <div class="min-w-0">
                        <div class="text-[12.5px] font-medium text-[#EDEFF5] truncate">{title.name}</div>
                        <div class="text-[10.5px] text-[#8E95A5]">
                          {title.tier} | {title.category}
                        </div>
                      </div>
                      <span class="px-2 py-0.5 rounded border text-[11px] font-mono font-semibold shrink-0 {rarityBadgeStyle(title.rarity_percent)}">
                        ~{formatRarity(title.rarity_percent)}
                      </span>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          </div>
        {/if}
      {/if}
    </div>
  </div>
</div>
