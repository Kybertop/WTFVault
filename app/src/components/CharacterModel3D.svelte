<script lang="ts">
  import { onDestroy } from "svelte";
  import jQuery from "jquery";
  import type { Character3DConfig } from "../lib/types";

  let {
    config = null,
    fallbackRenderUrl = null,
    fallbackBgUrl = null,
    characterName = "",
  }: {
    config: Character3DConfig | null;
    fallbackRenderUrl?: string | null;
    fallbackBgUrl?: string | null;
    characterName?: string;
  } = $props();

  const ANIMATIONS = [
    { id: "Stand", label: "Stand" },
    { id: "Ready1H", label: "Ready 1H" },
    { id: "Ready2H", label: "Ready 2H" },
    { id: "SpellCastDirected", label: "Cast" },
    { id: "Attack1H", label: "Attack" },
    { id: "Dance", label: "Dance" },
    { id: "EmoteWave", label: "Wave" },
    { id: "EmoteRoar", label: "Roar" },
  ];

  let viewMode = $state<"3d" | "2d">("2d");
  let hasOutfit = $derived(Boolean(config?.items.some(([slot,id])=>[5,20,19].includes(slot)&&id>0)
    && config?.items.some(([slot,id])=>[7,20].includes(slot)&&id>0)));
  let stopWatching = () => {};
  let loading3d = $state(false);
  let error3d = $state<string | null>(null);
  let activeAnim = $state("Stand");
  let paused = $state(false);
  let sheathed = $state(false);

  let containerEl = $state<HTMLDivElement | null>(null);
  let viewerInstance: any = null;
  let resizeObserver: ResizeObserver | null = null;
  let initToken = 0;

  let effectiveRenderUrl = $derived(config?.render_main_raw_url ?? fallbackRenderUrl ?? null);
  let effectiveBgUrl = $derived(config?.render_bg_url ?? fallbackBgUrl ?? null);

  function getZamContentPath(): string {
    const isWindows =
      typeof navigator !== "undefined" &&
      (navigator.userAgent.includes("Windows") || navigator.platform.includes("Win"));
    return isWindows
      ? "http://zam.localhost/modelviewer/live/"
      : "zam://localhost/modelviewer/live/";
  }

  let scriptLoadPromise: Promise<void> | null = null;

  function ensureZamViewerLoaded(contentPath: string): Promise<void> {
    const w = window as any;
    // ZamModelViewer still uses $.isArray when attaching equipment. jQuery 4 removed it.
    Object.assign(jQuery, { isArray: Array.isArray });
    w.$ = jQuery;
    w.jQuery = jQuery;
    w.CONTENT_PATH = contentPath;
    if (!w.WH) {
      w.WH = {
        debug: () => {},
        defaultAnimation: "Stand",
        WebP: { getImageExtension: () => ".webp" },
        Wow: {
          Item: {
            INVENTORY_TYPE_HEAD: 1,
            INVENTORY_TYPE_NECK: 2,
            INVENTORY_TYPE_SHOULDERS: 3,
            INVENTORY_TYPE_SHIRT: 4,
            INVENTORY_TYPE_CHEST: 5,
            INVENTORY_TYPE_WAIST: 6,
            INVENTORY_TYPE_LEGS: 7,
            INVENTORY_TYPE_FEET: 8,
            INVENTORY_TYPE_WRISTS: 9,
            INVENTORY_TYPE_HANDS: 10,
            INVENTORY_TYPE_FINGER: 11,
            INVENTORY_TYPE_TRINKET: 12,
            INVENTORY_TYPE_ONE_HAND: 13,
            INVENTORY_TYPE_SHIELD: 14,
            INVENTORY_TYPE_RANGED: 15,
            INVENTORY_TYPE_BACK: 16,
            INVENTORY_TYPE_TWO_HAND: 17,
            INVENTORY_TYPE_TABARD: 19,
            INVENTORY_TYPE_ROBE: 20,
            INVENTORY_TYPE_MAIN_HAND: 21,
            INVENTORY_TYPE_OFF_HAND: 22,
            INVENTORY_TYPE_HELD_IN_OFF_HAND: 23,
            INVENTORY_TYPE_RANGED_RIGHT: 26,
          },
        },
      };
    }

    if (typeof w.ZamModelViewer === "function") {
      return Promise.resolve();
    }
    if (scriptLoadPromise) {
      return scriptLoadPromise;
    }

    scriptLoadPromise = new Promise<void>((resolve, reject) => {
      const script = document.createElement("script");
      script.src = contentPath + "viewer/viewer.min.js";
      script.async = true;
      const deadline = setTimeout(() => {
        script.remove();
        scriptLoadPromise = null;
        reject(new Error("3D viewer timed out"));
      }, 12000);
      script.onload = () => {
        clearTimeout(deadline);
        if (typeof (window as any).ZamModelViewer === "function") {
          resolve();
        } else {
          scriptLoadPromise = null;
          reject(new Error("ZamModelViewer failed to register"));
        }
      };
      script.onerror = () => {
        clearTimeout(deadline);
        scriptLoadPromise = null;
        reject(new Error("Could not load ZamModelViewer script via zam proxy"));
      };
      document.head.appendChild(script);
    });
    return scriptLoadPromise;
  }

  function destroyViewer() {
    stopWatching();
    if (resizeObserver) {
      resizeObserver.disconnect();
      resizeObserver = null;
    }
    if (viewerInstance) {
      try {
        viewerInstance.destroy?.();
      } catch {
        // ignore cleanup errors
      }
      viewerInstance = null;
    }
    if (containerEl) {
      const canvases = containerEl.querySelectorAll("canvas");
      canvases.forEach((canvas) => {
        try {
          const gl = canvas.getContext("webgl2") || canvas.getContext("webgl");
          gl?.getExtension("WEBGL_lose_context")?.loseContext();
        } catch {
          // ignore
        }
      });
      containerEl.innerHTML = "";
    }
  }

  async function init3DViewer(cfg: Character3DConfig) {
    const token = ++initToken;
    destroyViewer();
    if (!containerEl) return;

    loading3d = true;
    error3d = null;
    activeAnim = "Stand";
    paused = false;
    sheathed = false;

    const contentPath = getZamContentPath();
    try {
      await ensureZamViewerLoaded(contentPath);
      if (token !== initToken || !containerEl) return;

      let defaultOptions: { optionId: number; choiceId: number }[] = [];
      try {
        const custRes = await fetch(
          contentPath + "meta/charactercustomization/" + cfg.chr_model_id + ".json", { signal: AbortSignal.timeout(8000) }
        );
        if (custRes.ok) {
          const custData = await custRes.json();
          defaultOptions = (custData.Options ?? [])
            .filter((opt: any) => Array.isArray(opt.Choices) && opt.Choices.length > 0)
            .map((opt: any) => ({ optionId: opt.Id, choiceId: opt.Choices[0].Id }));
        }
      } catch {
        // Proceed even if customization metadata is missing for a race
      }

      if (token !== initToken || !containerEl) return;

      const w = Math.max(containerEl.clientWidth || 420, 260);
      const h = Math.max(containerEl.clientHeight || 480, 320);

      const pending = new Set(cfg.items.filter(([slot])=>[5,7,19,20].includes(slot)).map(([,id])=>id));
      const events = jQuery(document);
      let settle: ReturnType<typeof setTimeout>;
      const deadline = setTimeout(()=>{
        if(token===initToken) error3d="Equipment did not load";
      }, 18000);
      stopWatching = () => {
        events.off(".vaultGear");
        clearTimeout(deadline);
        clearTimeout(settle);
      };
      events.on("ajaxSuccess.vaultGear", (_event, _xhr, options) => {
        const match = options.url?.match(/\/meta\/armor\/\d+\/(\d+)\.json/);
        if (!match || !pending.delete(Number(match[1])) || pending.size) return;
        settle = setTimeout(()=>{
          if(token!==initToken) return;
          stopWatching();
          if (!containerEl?.querySelector("canvas")) error3d="Renderer unavailable";
          else loading3d=false;
        },900);
      });
      const viewer = new (window as any).ZamModelViewer({
        type: 2,
        hd: true,
        contentPath,
        container: jQuery(containerEl),
        aspect: w / h,
        models: {
          id: cfg.chr_model_id,
          type: 16,
        },
        charCustomization: {
          options: defaultOptions,
        },
        cls: cfg.class_id,
        items: cfg.items.map(([slot,id])=>[slot,id]),
      });

      viewerInstance = viewer;
      containerEl.querySelector("canvas")?.addEventListener("webglcontextlost", () => {
        if (token === initToken) error3d = "3D rendering interrupted";
      }, { once: true });

      resizeObserver = new ResizeObserver(() => {
        if (!containerEl || !viewerInstance?.renderer?.resize) return;
        const nw = containerEl.clientWidth;
        const nh = containerEl.clientHeight;
        if (nw > 40 && nh > 40) {
          try {
            viewerInstance.renderer.resize(nw, nh);
          } catch {
            // ignore resize errors
          }
        }
      });
      resizeObserver.observe(containerEl);


    } catch (err) {
      if (token === initToken) {
        loading3d = false;
        error3d = err instanceof Error ? err.message : String(err);
      }
    }
  }

  function setAnimation(name: string) {
    activeAnim = name;
    paused = false;
    try {
      if (viewerInstance?.method) {
        viewerInstance.method("setAnimation", [name]);
      } else if (viewerInstance?.renderer?.actors?.[0]?.setAnimation) {
        viewerInstance.renderer.actors[0].setAnimation(name);
      }
    } catch {
      // ignore
    }
  }

  function togglePause() {
    paused = !paused;
    try {
      viewerInstance?.renderer?.actors?.[0]?.setAnimPaused?.(paused);
    } catch {
      // ignore
    }
  }

  function toggleSheath() {
    sheathed = !sheathed;
    try {
      const val = sheathed ? 1 : 0;
      viewerInstance?.method?.("setSheath", [val, val]);
    } catch {
      // ignore
    }
  }

  function resetCamera() {
    try {
      if (viewerInstance?.renderer) {
        viewerInstance.renderer.azimuth = 1.5 * Math.PI;
        viewerInstance.renderer.zenith = Math.PI / 2;
        viewerInstance.renderer.distance = 15;
      }
      viewerInstance?.setZoom?.(0);
      viewerInstance?.setOffset?.(0, 0);
    } catch {
      // ignore
    }
  }

  function retry3D() {
    error3d = null;
    viewMode = "3d";
  }

  $effect(() => {
    const cfg = config;
    const mode = viewMode;
    const el = containerEl;
    if (mode === "3d" && cfg && el) {
      init3DViewer(cfg);
    } else {
      initToken++;
      destroyViewer();
      loading3d = false;
    }
  });

  onDestroy(() => {
    initToken++;
    destroyViewer();
  });
</script>

<div class="relative w-full h-[500px] rounded-xl overflow-hidden bg-[#0B0C0F] border border-white/[0.08] select-none flex flex-col justify-between">
  <!-- Background Armory Class Art (dimmed) -->
  {#if effectiveBgUrl}
    <img
      src={effectiveBgUrl}
      alt=""
      class="absolute inset-0 w-full h-full object-cover opacity-25 pointer-events-none"
    />
  {/if}
  <div
    class="absolute inset-0 pointer-events-none"
    style="background: radial-gradient(circle at 50% 45%, rgba(17,19,24,0.15) 0%, rgba(11,12,15,0.88) 85%);"
  ></div>

  <!-- 3D WebGL Container -->
  {#if viewMode === "3d" && config && hasOutfit && !error3d}
    <div
      bind:this={containerEl}
      class="absolute inset-0 w-full h-full cursor-grab active:cursor-grabbing z-10 {loading3d ? 'opacity-0' : 'opacity-100'} transition-opacity duration-300"
    ></div>
  {/if}

  <!-- Armory render Layer (shown in 2D mode, while 3D loads, or on error fallback) -->
  {#if viewMode === "2d" || !config || loading3d || error3d || !hasOutfit}
    <div class="absolute inset-0 flex items-center justify-center z-0 pointer-events-none p-4">
      {#if effectiveRenderUrl}
        <img
          src={effectiveRenderUrl}
          alt={characterName}
          class="max-h-full max-w-full object-contain drop-shadow-[0_12px_32px_rgba(0,0,0,0.75)] {loading3d ? 'opacity-70' : 'opacity-100'}"
        />
      {:else}
        <div class="text-[12px] text-[#5A6170]">No character render available</div>
      {/if}
    </div>
  {/if}

  <!-- Top Controls Overlay -->
  <div class="relative z-20 flex items-center justify-between p-3 pointer-events-none">
    <div class="inline-flex items-center rounded-lg bg-[#111318]/90 backdrop-blur border border-white/[0.08] p-0.5 pointer-events-auto">
      <button
        onclick={retry3D}
        title={hasOutfit ? "Rotate character" : "Incomplete outfit data. Showing the Armory render."}
        disabled={!config || !hasOutfit}
        class="px-2.5 py-1 rounded-md text-[11px] font-medium transition-colors {viewMode === '3d' && !error3d
          ? 'bg-[#5B8DEF] text-[#0B0C0F]'
          : 'text-[#8E95A5] hover:text-[#EDEFF5] disabled:opacity-40'}"
      >
        3D Interactive
      </button>
      <button
        onclick={() => (viewMode = "2d")}
        class="px-2.5 py-1 rounded-md text-[11px] font-medium transition-colors {viewMode === '2d' || error3d
          ? 'bg-[#1D212B] text-[#EDEFF5]'
          : 'text-[#8E95A5] hover:text-[#EDEFF5]'}"
      >
        2D Render
      </button>
    </div>

    <div class="flex items-center gap-1.5 pointer-events-auto">
      {#if loading3d}
        <span class="px-2.5 py-1 rounded-md bg-[#111318]/90 border border-white/[0.08] text-[11px] text-[#5B8DEF]">
          Loading 3D model...
        </span>
      {:else if error3d}
        <span class="px-2.5 py-1 rounded-md bg-[#111318]/90 border border-[#E5A03F]/30 text-[11px] text-[#E5A03F]">
          3D unavailable - showing Armory render
        </span>
        <button
          onclick={retry3D}
          class="px-2 py-1 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[11px] text-[#EDEFF5]"
        >
          Retry 3D
        </button>
      {:else if viewMode === "3d" && config}
        <span class="px-2 py-0.5 rounded bg-[#111318]/80 border border-white/[0.06] text-[10px] text-[#8E95A5]">
          {config.source === "companion_live" ? "Live In-Game Transmog" : "Armory Transmog"} | Drag to rotate, scroll to zoom
        </span>
      {/if}
    </div>
  </div>

  <!-- Bottom Interactive Toolbar (3D mode) -->
  {#if viewMode === "3d" && config && hasOutfit && !error3d}
    <div class="relative z-20 p-3 flex flex-wrap items-center justify-between gap-2 bg-gradient-to-t from-[#0B0C0F]/95 via-[#0B0C0F]/70 to-transparent">
      <div class="flex items-center gap-1.5 flex-wrap">
        <select
          value={activeAnim}
          onchange={(e) => setAnimation((e.currentTarget as HTMLSelectElement).value)}
          class="px-2 py-1 rounded-md bg-[#161920]/95 border border-white/[0.1] text-[11.5px] text-[#EDEFF5] focus:outline-none focus:border-[#5B8DEF]"
          title="Character Animation"
        >
          {#each ANIMATIONS as anim}
            <option value={anim.id}>{anim.label}</option>
          {/each}
        </select>

        <button
          onclick={togglePause}
          class="px-2.5 py-1 rounded-md bg-[#161920]/95 hover:bg-[#1D212B] border border-white/[0.1] text-[11.5px] text-[#EDEFF5]"
          title={paused ? "Resume Animation" : "Pause Animation"}
        >
          {paused ? "Play" : "Pause"}
        </button>

        <button
          onclick={toggleSheath}
          class="px-2.5 py-1 rounded-md bg-[#161920]/95 hover:bg-[#1D212B] border border-white/[0.1] text-[11.5px] {sheathed
            ? 'text-[#5B8DEF] border-[#5B8DEF]/40'
            : 'text-[#EDEFF5]'}"
          title="Toggle Sheathed Weapons"
        >
          {sheathed ? "Draw Weapons" : "Sheath Weapons"}
        </button>
      </div>

      <button
        onclick={resetCamera}
        class="px-2.5 py-1 rounded-md bg-[#161920]/95 hover:bg-[#1D212B] border border-white/[0.1] text-[11.5px] text-[#8E95A5] hover:text-[#EDEFF5]"
      >
        Reset Camera
      </button>
    </div>
  {/if}
</div>
