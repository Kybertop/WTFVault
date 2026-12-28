<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { isTauriRuntime } from "../lib/api";

  let {
    appVersion = "0.3.7",
    runningWow = null,
    syncStatusLabel = "Ready",
    syncStatusTone = "emerald",
    cloudConnected = false,
    refreshing = false,
    onPlay,
    onMedia,
    onRefresh,
    onOpenChangelog,
  }: {
    appVersion?: string;
    runningWow: string | null;
    syncStatusLabel: string;
    syncStatusTone: "emerald" | "blue" | "amber" | "crimson" | "muted";
    cloudConnected: boolean;
    refreshing?: boolean;
    onPlay: () => void;
    onMedia: () => void;
    onRefresh?: () => void;
    onOpenChangelog?: () => void;
  } = $props();

  async function minimizeWin() {
    if (isTauriRuntime()) await getCurrentWindow().minimize();
  }
  async function toggleMaxWin() {
    if (isTauriRuntime()) await getCurrentWindow().toggleMaximize();
  }
  async function closeWin() {
    if (isTauriRuntime()) await getCurrentWindow().close();
  }

  let dotClass = $derived(
    syncStatusTone === "blue"
      ? "bg-[#5B8DEF] animate-pulse"
      : syncStatusTone === "emerald"
        ? "bg-[#34C77B]"
        : syncStatusTone === "amber"
          ? "bg-[#E5A93B] animate-pulse"
          : syncStatusTone === "crimson"
            ? "bg-[#E55353]"
            : "bg-[#5A6170]"
  );

  let textClass = $derived(
    syncStatusTone === "blue"
      ? "text-[#EDEFF5]"
      : syncStatusTone === "amber"
        ? "text-[#E5A93B]"
        : syncStatusTone === "crimson"
          ? "text-[#E55353]"
          : "text-[#8E95A5]"
  );
</script>

<header
  data-tauri-drag-region
  class="h-10 shrink-0 bg-[#111318] border-b border-white/[0.06] flex items-center justify-between px-3 select-none"
>
  <div data-tauri-drag-region class="flex items-center gap-2.5">
    <div class="w-5 h-5 rounded-[4px] bg-[#161920] border border-[#5B8DEF]/50 flex items-center justify-center">
      <svg class="w-3 h-3 text-[#5B8DEF]" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75">
        <rect x="3" y="4" width="18" height="16" rx="2" />
        <circle cx="12" cy="12" r="3" />
      </svg>
    </div>
    <span class="text-[13px] font-semibold tracking-tight text-[#EDEFF5]">WTFVault</span>
    <button
      onclick={() => onOpenChangelog?.()}
      title="View Changelog"
      class="px-1.5 py-0.5 rounded text-[11px] font-mono-code text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-[#1D212B] transition-colors"
    >v{appVersion}</button>
  </div>

  <div data-tauri-drag-region class="flex items-center gap-2">
    <button onclick={onMedia} title="Media widget" aria-label="Media widget" class="rounded-md p-1.5 text-[#94a8ca] hover:bg-[#242a36] hover:text-white">
      <svg aria-hidden="true" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M9 17V5l12-2v12M9 9l12-2"/><ellipse cx="6" cy="17" rx="3" ry="2.5"/><ellipse cx="18" cy="15" rx="3" ry="2.5"/></svg>
    </button>
    <button onclick={onPlay} class="flex items-center gap-1.5 rounded-md bg-[#5B8DEF] px-3 py-1 text-[11px] font-semibold text-[#080f1c] transition-colors hover:bg-[#82aaff]">
      <svg aria-hidden="true" class="size-3" viewBox="0 0 16 16" fill="currentColor"><path d="M3 2a1 1 0 0 1 1.5-.87l10 6a1 1 0 0 1 0 1.74l-10 6A1 1 0 0 1 3 14Z"/></svg>
      Play WoW
    </button>
    {#if runningWow}
      <div class="flex items-center gap-1.5 px-2.5 py-1 rounded-md bg-[#E5A93B]/10 border border-[#E5A93B]/25 text-[11px] text-[#E5A93B]">
        <span class="w-1.5 h-1.5 rounded-full bg-[#E5A93B]"></span>
        <span>WoW running · Restore locked</span>
      </div>
    {/if}

    {#if onRefresh}
      <button
        onclick={onRefresh}
        disabled={refreshing}
        title="Refresh local WoW data & sync cloud settings"
        class="flex items-center gap-1.5 px-2 py-1 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.06] text-[11px] text-[#8E95A5] hover:text-[#EDEFF5] transition-colors disabled:opacity-50"
      >
        <svg class="w-3 h-3 {refreshing ? 'animate-spin text-[#5B8DEF]' : ''}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75">
          <path d="M21 12a9 9 0 1 1-2.64-6.36L21 8" />
          <path d="M21 3v5h-5" />
        </svg>
        <span>{refreshing ? "Refreshing..." : "Refresh"}</span>
      </button>
    {/if}

    <div class="flex items-center gap-1.5 px-2.5 py-1 rounded-md bg-[#161920] border border-white/[0.06] text-[11px] {textClass}">
      <span class="w-1.5 h-1.5 rounded-full {dotClass}"></span>
      <span class="font-mono-code tabular-nums">{cloudConnected ? syncStatusLabel : "Cloud Offline"}</span>
    </div>
  </div>

  <div class="flex items-center gap-1">
    <button
      onclick={minimizeWin}
      title="Minimize"
      class="w-7 h-7 rounded flex items-center justify-center text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-[#1D212B]"
    >
      <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
        <line x1="5" y1="12" x2="19" y2="12" />
      </svg>
    </button>
    <button
      onclick={toggleMaxWin}
      title="Maximize"
      class="w-7 h-7 rounded flex items-center justify-center text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-[#1D212B]"
    >
      <svg class="w-3 h-3" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
        <rect x="4" y="4" width="16" height="16" rx="1.5" />
      </svg>
    </button>
    <button
      onclick={closeWin}
      title="Close to System Tray"
      class="w-7 h-7 rounded flex items-center justify-center text-[#8E95A5] hover:text-[#EDEFF5] hover:bg-[#E55353]/20 hover:text-[#E55353]"
    >
      <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
        <line x1="6" y1="6" x2="18" y2="18" />
        <line x1="18" y1="6" x2="6" y2="18" />
      </svg>
    </button>
  </div>
</header>
