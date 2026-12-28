<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { launchWow } from "../lib/api";
  import type { FlavorInfo, SyncConfirmationPayload } from "../lib/types";

  let { flavors, preferred, running, pending, blocked, close, review, launched }: {
    flavors: FlavorInfo[];
    preferred?: string;
    running: boolean;
    pending: SyncConfirmationPayload | null;
    blocked: boolean;
    close: () => void;
    review: () => void;
    launched: (message: string) => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let columns = $state(0);
  let windows = $state(0);
  let arranging = $state(false);
  let layoutInfo = $state("");
  async function arrange(action: "count"|"tile"|"restore") {
    arranging = true;
    try {
      const n = await invoke<number>("window_layout",{action,columns});
      if (action === "count") windows = n;
      layoutInfo = action === "count" ? "" : (action === "tile" ? "Arranged " : "Restored ") + n + " windows.";
    } catch (e) { if (action !== "count") layoutInfo = String(e); }
    finally { arranging = false; }
  }
  let clients = $derived(flavors.filter(f => f.executable));
  let selected = $state("");
  let client = $derived(clients.find(f => f.id === selected));
  let count = $state(1);
  let windowed = $state(true);
  let starting = $state(false);
  let error = $state("");
  let warning = $derived(!running && pending?.flavor === selected);
  type Size = [number, number];
  const sizes: Size[] = [
    [800, 600], [960, 540], [1024, 768], [1280, 720], [1280, 800], [1366, 768],
    [1440, 900], [1600, 900], [1920, 1080], [1920, 1200], [2560, 1440],
    [2560, 1600], [3440, 1440], [3840, 2160],
  ];
  const resolutionKey = "wtfvault.launchResolution";
  let choice = $state("default");
  let width = $state(1280);
  let height = $state(720);
  const valid = (w: number, h: number) => Number.isInteger(w) && Number.isInteger(h)
    && w >= 640 && w <= 7680 && h >= 480 && h <= 4320;
  let invalid = $derived(windowed && choice === "custom" && !valid(width, height));
  let resolution = $derived.by((): Size | null => {
    if (!windowed || choice === "default") return null;
    if (choice === "custom") return [width, height];
    return sizes.find(pair => pair.join("x") === choice) ?? null;
  });
  const preference = "wtfvault.windowed";
  onMount(() => {
    selected = clients.find(f => f.id === preferred)?.id ?? clients[0]?.id ?? "";
    try { windowed = localStorage.getItem(preference) !== "false"; } catch {}
    try {
      const saved = JSON.parse(localStorage.getItem(resolutionKey) ?? "null");
      if (saved && valid(saved.width, saved.height)) {
        width = saved.width;
        height = saved.height;
        if (saved.choice === "custom" || sizes.some(pair => pair.join("x") === saved.choice)) {
          choice = saved.choice;
        }
      }
    } catch {}
    dialog.showModal();
    void arrange("count");
  });

  async function start() {
    if (!client || starting || blocked || invalid) return;
    const game = client;
    starting = true;
    error = "";
    try {
      await launchWow(game.id, windowed, count, resolution);
      try {
        localStorage.setItem(preference, String(windowed));
        if (windowed) {
          const custom = valid(width, height) ? {width, height} : {width: 1280, height: 720};
          localStorage.setItem(resolutionKey, JSON.stringify({choice, ...custom}));
        }
      } catch {}
      launched(game.display_name + " · Started " + count + (count === 1 ? " client." : " clients."));
      dialog.close();
    } catch (e) {
      error = String(e);
      count = 1;
    } finally {
      starting = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={close} oncancel={(e) => {if (starting) e.preventDefault();}}
  aria-labelledby="launcher-title" class="m-auto w-[440px] max-w-[94vw] max-h-[90vh] overflow-y-auto rounded-xl border border-white/10 bg-[#11151c] text-[#EDEFF5] shadow-2xl backdrop:bg-black/65">
  <header class="flex items-center justify-between border-b border-white/10 px-5 py-4">
    <h2 class="font-semibold" id="launcher-title">Play World of Warcraft</h2>
    <button aria-label="Close" disabled={starting} onclick={() => dialog.close()} class="size-7 rounded text-xl text-slate-400 hover:bg-white/10">×</button>
  </header>
  {#if running || windows}
    <details class="mx-5 mt-4 rounded-lg border border-white/10 bg-[#181e29] p-3 text-xs">
      <summary class="cursor-pointer">Window grid · {windows} windowed clients</summary>
      <div class="mt-3 flex flex-wrap gap-3 items-center">
        <select aria-label="Grid columns" bind:value={columns} class="rounded bg-[#10141a] p-1.5">
          <option value={0}>Auto</option>
          {#each [1,2,3,4] as n}<option value={n}>{n} columns</option>{/each}
        </select>
        <button disabled={arranging} class="text-[#96bcff]" onclick={() => arrange("tile")}>Tile windows</button>
        <button disabled={arranging} onclick={() => arrange("restore")}>Undo layout</button>
      </div>
      <p class="mt-2 text-[#a3b2cc]">Uses this monitor. Double-click a game title bar to maximize or return. Undo is available until WTFVault exits.</p>
      <p class="mt-2 text-[#a3b2cc]">Companion · /wvrare test previews sightings. /wvmedia follow toggles follow alerts.</p>
      {#if layoutInfo}<p role="status" class="mt-2">{layoutInfo}</p>{/if}
    </details>
  {/if}
  {#if clients.length}
    <div class="p-5 space-y-4 text-[13px]">
      <label class="block">Game version
        <select bind:value={selected} disabled={starting} onchange={() => error=""}
          class="mt-2 w-full rounded-md border border-white/10 bg-[#0B0C0F] px-3 py-2 focus:border-[#5B8DEF]">
          {#each clients as f}<option value={f.id}>{f.display_name}</option>{/each}
        </select>
      </label>
      <label class="flex items-center justify-between">
        {running ? "Additional windows" : "Windows"}
        <select aria-label="Window count" bind:value={count} disabled={starting}
          class="rounded-md border border-white/10 bg-[#0B0C0F] px-3 py-1.5">
          {#each [1,2,3,4,5,6,7,8] as n}<option value={n}>{n}</option>{/each}
        </select>
      </label>
      <label class="flex items-center gap-2 cursor-pointer">
        <input type="checkbox" class="accent-[#5B8DEF] size-4" bind:checked={windowed} disabled={starting}/>
        Windowed mode
      </label>
      {#if windowed}
        <div class="space-y-2">
          <label class="flex items-center justify-between gap-2">
            Resolution
            <select bind:value={choice} disabled={starting} aria-label="Resolution"
              class="w-44 rounded-md border border-white/10 bg-[#0B0C0F] px-3 py-1.5 focus:border-[#5B8DEF]">
              <option value="default">Game default</option>
              {#each sizes as pair}
                <option value={pair.join("x")}>{pair.join(" × ")}</option>
              {/each}
              <option value="custom">Custom</option>
            </select>
          </label>
          {#if choice === "custom"}
            <div class="flex items-end gap-3 text-xs text-slate-400">
              <label class="min-w-0 flex-1">Width (px)
                <input type="number" min="640" max="7680" step="1" bind:value={width} disabled={starting}
                  class="mt-1 w-full rounded-md border border-white/10 bg-[#0B0C0F] p-2 text-sm text-white"/>
              </label>
              <span class="pb-3">×</span>
              <label class="min-w-0 flex-1">Height (px)
                <input type="number" min="480" max="4320" step="1" bind:value={height} disabled={starting}
                  class="mt-1 w-full rounded-md border border-white/10 bg-[#0B0C0F] p-2 text-sm text-white"/>
              </label>
            </div>
          {/if}
          {#if invalid}
            <p role="alert" class="text-xs text-amber-300">Use whole pixels. Width 640–7680, height 480–4320.</p>
          {:else if resolution}
            <p class="text-xs text-slate-400">Applies to each new game window, excluding borders.</p>
          {/if}
        </div>
      {/if}
      <div class="rounded-md border border-white/5 bg-[#0B0C0F] px-3 py-2 font-mono text-[11px] text-slate-400 break-all">
        "{client?.executable}"{#if windowed}<span class="text-[#80ABFF]">{" -windowed"}</span>{/if}
      </div>
      <p class="text-xs text-slate-400">Opens the game directly. Sign in separately in each window.</p>
      {#if warning}
        <div class="rounded-md bg-amber-400/10 p-3 text-xs text-amber-300">
          Pending sync for this version. Starting WoW locks restores.
          <button disabled={starting} class="mt-1 block underline" onclick={() => {dialog.close(); review();}}>Review changes</button>
        </div>
      {/if}
      {#if error}<p role="alert" class="break-words text-xs text-red-300">{error}</p>{/if}
      {#if blocked && !starting}<p class="text-xs text-amber-300">Wait for the current operation to finish.</p>{/if}
      <button onclick={start} disabled={!client || blocked || starting || invalid}
        class="w-full rounded-md bg-[#5B8DEF] py-2.5 font-semibold text-[#080f1c] hover:bg-[#82aaff] disabled:opacity-50 transition-colors">
        {starting ? "Starting…" : (warning ? "Start anyway" : count === 1 ? "Start WoW" : "Start " + count + " windows")}
      </button>
    </div>
  {:else}
    <p class="p-5 text-sm text-slate-300">No game executable found. Check the WoW folder in Cloud &amp; Security, then refresh.</p>
  {/if}
</dialog>
