<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { settings, save, defaults, mediaKey, type Track } from "../lib/media";
  import MediaBar from "./MediaBar.svelte";

  import { installCompanionAddon } from "../lib/api";
  let { close, root }: {close: () => void; root: string | null} = $props();
  let installing = $state(false);
  let result = $state("");
  async function repair() {
    if (!root || installing) return;
    installing = true;
    try {
      await installCompanionAddon(root, "_retail_");
      result = "Companion installed. Use /reload after combat, then /wvmedia.";
    } catch (e) { result = String(e); }
    finally { installing = false; }
  }
  let dialog: HTMLDialogElement;
  let config = $state(settings());
  let track = $state<Track|null>(null);
  const preview = { app:"", title:"Midnight skies", artist:"Widget preview", playing:true,
    previous:true, next:true, toggle:true, cover:null };
  onMount(() => {
    dialog.showModal();
    const update = (e:StorageEvent) => { if (e.key === mediaKey) config = settings(); };
    window.addEventListener("storage", update);
    return () => window.removeEventListener("storage",update);
  });
  $effect(() => { save(config); });
  $effect(() => {
    if (!config.enabled) { track = null; return; }
    let live = true;
    const poll = async () => {
      const current = await invoke<Track|null>("media_track",{ previous:null }).catch(() => null);
      if (live) track = current;
    };
    void poll();
    const timer = setInterval(poll, 3500);
    return () => { live = false; clearInterval(timer); };
  });
  async function control(action:string) {
    if (!track) return;
    await invoke("media_control",{appId:track.app,action});
    track = await invoke("media_track",{previous:null});
  }
</script>

<dialog bind:this={dialog} onclose={close} aria-label="Media widget">
  <header><h2>Media widget</h2><label><input type="checkbox" bind:checked={config.enabled}/> Enable</label></header>
  <div class="preview"><MediaBar {config} track={track || preview} control={track ? control : undefined} /></div>
  <p>{track ? "Controlling the current Windows player." : "Preview · Appears over WoW when a supported player is active."}</p>
  <div class="options">
    <label><input type="checkbox" bind:checked={config.artwork}/> Album art</label>
    <label><input type="checkbox" bind:checked={config.classic}/> Classic style</label>
    <label><input type="checkbox" bind:checked={config.hover}/> Hover only</label>
    <label><input type="checkbox" bind:checked={config.locked}/> Lock position</label>
  </div>
  <label>Opacity <input type="range" min="15" max="100" bind:value={config.opacity}/>{config.opacity}%</label>
  <p>Starts near the top right. Unlock and drag the song title in WoW to move it. Hover mode resumes when locked.</p>
  <label><input type="checkbox" bind:checked={config.companion}/> Hide in combat · WoW Edit Mode</label>
  {#if config.companion}
    {#if root}
      <button class="mt-2" disabled={installing} onclick={repair}>{installing ? "Installing…" : "Install / repair Retail Companion"}</button>
      {#if result}<p role="status">{result}</p>{/if}
    {/if}
    <p>After an update, use <b>/reload</b> in WoW. Enable the marker with <b>/wvmedia</b> and check it with <b>/wvmedia status</b>. WTFVault checks three pixels in the top left of the game for combat and Edit Mode. Drag the title in Edit Mode even when locked.</p>
  {/if}
  <footer>
    <button onclick={() => { config.x = defaults.x; config.y = defaults.y; }}>Reset position</button>
    <button class="done" onclick={close}>Done</button>
  </footer>
</dialog>

<style>
  dialog{width:min(410px,95vw);max-height:92vh;overflow:auto;margin:auto;padding:21px;border-radius:16px;background:#131821;color:#e3eaf7;border:1px solid #354055;font-size:13px}
  dialog::backdrop{background:#04060bc9}
  header,footer,label{display:flex;align-items:center;gap:8px}
  header,footer{justify-content:space-between}
  h2{font-size:17px;font-weight:600}
  .preview{max-width:334px;margin:20px auto 10px}
  p{font-size:12px;color:#a6b2c9;margin:9px 0 16px}
  .options{display:grid;grid-template-columns:1fr 1fr;gap:14px;margin:16px 0}
  input{accent-color:#7da9ff}
  input[type=range]{flex:1}
  footer{margin-top:20px}
  button{font-weight:500;color:#a8c6ff}
  .done{background:#80abff;padding:7px 18px;border-radius:8px;color:#0b111c}
</style>
