<script lang="ts">
  import { onMount } from "svelte";
  let { id }: { id: string | number } = $props();
  let catalog = $state.raw<Record<string, string>>({});
  onMount(() => {
    import("../lib/mount-icons.json").then(data => catalog = data.default).catch(() => {});
  });
  let icon = $derived(catalog[id]);
  let failed = $state("");
</script>
<span class="inline-grid size-9 shrink-0 place-items-center overflow-hidden rounded-lg border border-white/10 bg-[#181e27]" aria-hidden="true">
  {#if icon && failed !== icon}
    <img alt="" width="36" height="36" loading="lazy" referrerpolicy="no-referrer"
      src={"https://wow.zamimg.com/images/wow/icons/medium/" + icon + ".jpg"}
      onerror={() => failed = icon} />
  {:else}
    <svg viewBox="0 0 24 24" class="size-5 text-[#80abff]" fill="none" stroke="currentColor" stroke-width="1.5">
      <path d="M4 20L9 11 4 12 2 9 10 3V1l5 4c4 3 5 9 5 15Z"/><circle cx="10" cy="7" r="1"/>
    </svg>
  {/if}
</span>
