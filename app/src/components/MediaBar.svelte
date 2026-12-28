<script lang="ts">
  import type {Settings, Track} from "../lib/media";
  let { config, track, control, editing = false, drag, pending = false }: {
    config: Settings; track: Track|null; editing?: boolean; pending?: boolean;
    control?: (action: string) => void; drag?: (event: PointerEvent) => void;
  } = $props();
</script>

<div class={["bar", {classic:config.classic}]}  style:opacity={editing ? 1 : config.opacity / 100}>
  <button class="info" disabled={!editing} onpointerdown={drag} title={editing ? "Drag to move" : undefined}>
    {#if editing}
      <svg width="16" height="24" viewBox="0 0 16 24" fill="currentColor" aria-hidden="true">
        {#each [6,12,18] as cy}<circle cx="5" {cy} r="1.5"/><circle cx="11" {cy} r="1.5"/>{/each}
      </svg>
    {/if}
    {#if config.artwork && track?.cover && !editing}
      <img alt="" src={track.cover} onerror={e => (e.currentTarget as HTMLImageElement).hidden = true} onload={e => (e.currentTarget as HTMLImageElement).hidden = false}/>
    {/if}
    <span>
      <b dir="auto">{track?.title || "Now playing"}</b>
      {#if editing || track?.artist}<small dir="auto">{editing ? "Drag to move" : track?.artist}</small>{/if}
    </span>
  </button>
  <button aria-label="Previous" disabled={!control || pending || !track?.previous} onclick={() => control?.("previous")}>
    <svg viewBox="0 0 20 20"><path d="M4 4h2v12H4zm12 0L7 10l9 6z"/></svg>
  </button>
  <button class="play" aria-label={track?.playing ? "Pause" : "Play"} disabled={!control || pending || !track?.toggle} onclick={() => control?.("toggle")}>
    <svg viewBox="0 0 20 20"><path d={track?.playing ? "M5 4h4v12H5zm6 0h4v12h-4z" : "M6 3l11 7-11 7z"}/></svg>
  </button>
  <button aria-label="Next" disabled={!control || pending || !track?.next} onclick={() => control?.("next")}>
    <svg viewBox="0 0 20 20"><path d="M14 4h2v12h-2zM4 4l9 6-9 6z"/></svg>
  </button>
</div>

<style>
  .bar{--accent:#94baff;display:flex;align-items:center;background:linear-gradient(120deg,#1d2739,#10141d 72%);height:58px;padding:8px 10px;gap:3px;border:1px solid #495a78;border-radius:15px;user-select:none;transition:opacity .15s}
  .classic{--accent:#f4cd76;border:2px ridge #be984d;border-radius:6px;background:linear-gradient(#352c21,#15100e);font-family:Georgia,serif;color:#ffdc91}
  .bar:hover{opacity:1!important}
  button{display:flex;align-items:center;justify-content:center;height:32px;width:30px;border-radius:50%;transition:background .12s}
  button:not(.info):disabled{opacity:.42}
  button:enabled:hover:not(.info){background:#ffffff24}
  button.play{width:32px;background:var(--accent);color:#101829}
  button.play:enabled:hover{background:#fff}
  svg{width:19px;fill:currentColor;flex:none}
  .info{flex:1;min-width:0;gap:9px;text-align:left;justify-content:flex-start;border-radius:5px;touch-action:none;cursor:default;opacity:1}
  .info:enabled{cursor:grab}
  img{width:39px;height:39px;object-fit:cover;border-radius:7px;flex:none}
  span{min-width:0}
  b,small{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  b{font-size:13px;font-weight:600}
  small{font-size:11px;color:var(--accent)}
</style>
