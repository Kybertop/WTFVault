<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import type { PopoutPayload } from "../lib/types";
  import { dismissPopout, isTauriRuntime } from "../lib/api";

  let alert = $state<PopoutPayload>({
    severity: "success",
    title: "WTFVault",
    message: "Background daemon active.",
    account_id: null,
  });

  onMount(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | null = null;
    listen<PopoutPayload>("popout-alert", (ev) => {
      alert = ev.payload;
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  });

  let accentBar = $derived(
    alert.severity === "danger" || alert.severity === "error"
      ? "bg-[#E55353]"
      : alert.severity === "warning"
        ? "bg-[#E5A93B]"
        : "bg-[#34C77B]"
  );
</script>

<div class="h-screen w-screen bg-[#111318] border border-white/[0.08] flex overflow-hidden select-none">
  <div class="w-1 shrink-0 {accentBar}"></div>
  <div class="flex-1 p-3.5 flex flex-col justify-between min-w-0">
    <div class="flex items-start justify-between gap-2">
      <div class="text-[12.5px] font-semibold text-[#EDEFF5] truncate">{alert.title}</div>
      <button
        onclick={() => dismissPopout()}
        class="text-[11px] font-mono-code text-[#5A6170] hover:text-[#EDEFF5]"
      >
        x
      </button>
    </div>
    <p class="text-[11.5px] text-[#8E95A5] line-clamp-2">{alert.message}</p>
    <div class="flex items-center justify-between text-[10.5px] text-[#5A6170]">
      <span class="font-mono-code">{alert.account_id ?? "WTFVault Daemon"}</span>
      <button onclick={() => dismissPopout()} class="text-[#5B8DEF] hover:underline">Dismiss</button>
    </div>
  </div>
</div>
