<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { settings, save, mediaKey, type Track } from "../lib/media";
  import MediaBar from "./MediaBar.svelte";

  type View = {active:boolean;editing:boolean;width:number;height:number};
  let view = $state<View>({active:false, editing:false, width:0, height:0});
  let config = $state(settings());
  let track = $state<Track|null>(null);
  let pending = $state(false);
  let polling = false;
  let alive = true;
  let last = 0;
  let dragging = $state(false);

  async function refresh() {
    if (polling || pending || !view.active || !config.enabled) return;
    polling = true;
    last = Date.now();
    const before = track;
    const previous = before?.cover ? [before.app,before.title,before.artist] : null;
    try {
      const next = await invoke<Track|null>("media_track",{previous});
      if (!alive || !config.enabled || !view.active) return;
      if (before && previous && next && next.app === before.app && next.title === before.title &&
          next.artist === before.artist) next.cover = before.cover;
      track = next;
    } catch { track = null; }
    finally { polling = false; }
  }
  async function control(action: string) {
    if (pending || !track) return;
    pending = true;
    try { await invoke("media_control",{appId:track.app,action}); }
    finally { pending = false; last = 0; }
  }

  let inLayout = false;
  async function layout() {
    if (inLayout || !alive) return;
    inLayout = true;
    try {
      view = await invoke<View>("media_layout", {layout:{
        ...config, enabled:config.enabled && !config.native, available:!!track || !config.locked
      }});
      if (!view.active) { track = null; last = 0; }
      else if (Date.now() - last >= 1500) void refresh();
    } finally { inLayout = false; }
  }
  function drag(e:PointerEvent) {
    if (e.button !== 0 || dragging) return;
    const handle = e.currentTarget as HTMLElement;
    const {x,y} = config;
    const dx = devicePixelRatio / Math.max(1,view.width);
    const dy = devicePixelRatio / Math.max(1,view.height);
    handle.setPointerCapture(e.pointerId);
    dragging = true;
    handle.onpointermove = event => {
      config.x = Math.min(1,Math.max(0,x + (event.screenX - e.screenX)*dx));
      config.y = Math.min(1,Math.max(0,y + (event.screenY - e.screenY)*dy));
      void layout();
    };
    handle.onlostpointercapture = () => {
      handle.onpointermove = null;
      dragging = false;
      save(config);
    };
  }
  $effect(() => {
    void invoke("native_media",{ enabled:config.enabled && config.native }).catch(() => {});
  });
  onMount(() => {
    let timer: ReturnType<typeof setTimeout>;
    const tick = () => {
      if ((config.enabled && !config.native) || view.active) void layout();
      timer = setTimeout(tick,view.active ? 200 : 550);
    };
    const update = (e:StorageEvent) => {
      if (e.key !== mediaKey) return;
      config = settings();
      void layout();
    };
    tick();
    window.addEventListener("storage",update);
    return () => { alive=false; clearTimeout(timer); window.removeEventListener("storage",update); };
  });
</script>

<MediaBar {track} {config} {control} {pending} {drag} editing={dragging || view.editing || !config.locked}/>
<style>
  :global(html.media-overlay), :global(.media-overlay body), :global(.media-overlay #app){background:transparent}
</style>
