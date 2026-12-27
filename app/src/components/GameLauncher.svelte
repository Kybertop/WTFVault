<script lang="ts">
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
  let clients = $derived(flavors.filter(f => f.executable));
  let selected = $state("");
  let client = $derived(clients.find(f => f.id === selected));
  let count = $state(1);
  let windowed = $state(true);
  let starting = $state(false);
  let error = $state("");
  let warning = $derived(!running && pending?.flavor === selected);
  const preference = "wtfvault.windowed";
  onMount(() => {
    selected = clients.find(f => f.id === preferred)?.id ?? clients[0]?.id ?? "";
    try { windowed = localStorage.getItem(preference) !== "false"; } catch {}
    dialog.showModal();
  });

  async function start() {
    if (!client || starting || blocked) return;
    const game = client;
    starting = true;
    error = "";
    try {
      await launchWow(game.id, windowed, count);
      try { localStorage.setItem(preference, String(windowed)); } catch {}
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
      <button onclick={start} disabled={!client || blocked || starting}
        class="w-full rounded-md bg-[#5B8DEF] py-2.5 font-semibold text-[#080f1c] hover:bg-[#82aaff] disabled:opacity-50 transition-colors">
        {starting ? "Starting…" : (warning ? "Start anyway" : count === 1 ? "Start WoW" : "Start " + count + " windows")}
      </button>
    </div>
  {:else}
    <p class="p-5 text-sm text-slate-300">No game executable found. Check the WoW folder in Cloud &amp; Security, then refresh.</p>
  {/if}
</dialog>
