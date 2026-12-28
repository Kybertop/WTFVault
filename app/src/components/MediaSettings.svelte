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
  <div class="flex gap-2 mt-4">
    <button class="flex-1 rounded py-2 border border-white/10" aria-pressed={!config.native} onclick={() => config.native=false}>Desktop overlay</button>
    <button class="flex-1 rounded py-2 border border-white/10" aria-pressed={config.native} onclick={() => config.native=true}>In WoW · Beta</button>
  </div>
  {#if !config.native}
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
  <p>Use <b>/wvmedia off</b> to hide the in-game bar. Combat hiding is available in WoW mode.</p>
  {:else}
    <p>Enable above, then type <b>/wvmedia on</b> in WoW. Drag the bar in Edit Mode. It hides in combat.</p>
    <p>Previous · Play/Pause · Next. Titles and cover art are available in overlay mode.</p>
    <p>While enabled, WTFVault checks five pixels near clicks in foreground WoW for the button highlight. HDR or scaling can affect recognition.</p>
    <p><b>/wvmedia hover</b> · <b>/wvmedia opacity 75</b><br/><b>/wvmedia reset</b> · <b>/wvmedia off</b></p>
    {#if root}
      <button class="mt-2" disabled={installing} onclick={repair}>{installing ? "Installing…" : "Install / repair Retail Companion"}</button>
      {#if result}<p role="status">{result}</p>{/if}
    {/if}
    <p>After an update, use <b>/reload</b> outside combat.</p>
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
  button[aria-pressed=true]{background:#263e65;color:white}
  .done{background:#80abff;padding:7px 18px;border-radius:8px;color:#0b111c}
</style>
