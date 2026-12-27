<script lang="ts">
  import mounts from "../lib/mount-names.json";
  import type { LuaTreeNode } from "../lib/types";
  import { formatBytes } from "../lib/format";
  import LuaNodeRow from "./LuaNodeRow.svelte";

  let {
    node,
    depth = 0,
    onSelectPath,
  }: {
    node: LuaTreeNode;
    depth?: number;
    onSelectPath: (path: string[]) => void;
  } = $props();

  const classNames=["General","Warrior","Paladin","Hunter","Rogue","Priest","Death Knight","Shaman","Mage","Warlock","Monk","Druid","Demon Hunter","Evoker"];
  let label=$derived(node.path.at(-2)==="mounts" ? (mounts as Record<string,string>)[node.key] || node.key :
    node.path.length===2 && ["GSEStore","GSESequences"].includes(node.path[0]) ? classNames[Number(node.key)] || node.key : node.key);
  let manual = $state<boolean | undefined>(undefined);
  let expanded = $derived(manual ?? depth < 1);
  let isExpandable = $derived(node.kind === "table" && node.children.length > 0);

  function toggle() {
    onSelectPath(node.path);
    if (isExpandable) manual = !expanded;
  }
</script>

<div>
  <button
    onclick={toggle}
    style="padding-left: {depth * 16 + 8}px;"
    class="w-full flex items-center justify-between gap-2 py-1 pr-3 text-left rounded hover:bg-[#1D212B] text-[12px]"
  >
    <div class="flex items-center gap-1.5 min-w-0">
      <span class="w-3.5 text-[#5A6170] font-mono-code text-[10px] shrink-0">
        {isExpandable ? (expanded ? "v" : ">") : "-"}
      </span>
      <span class="font-mono-code text-[#EDEFF5] truncate" title={node.key}>{label}</span>
      <span class="text-[10.5px] text-[#5A6170] shrink-0">{node.kind}</span>
    </div>
    <div class="flex items-center gap-3 shrink-0">
      <span class="font-mono-code text-[11px] text-[#8E95A5] max-w-[240px] truncate">
        {node.preview}
      </span>
      <span class="text-[10.5px] text-[#5A6170] tabular-nums w-14 text-right">
        {formatBytes(node.approx_bytes)}
      </span>
    </div>
  </button>

  {#if expanded && isExpandable}
    <div>
      {#each node.children as child}
        <LuaNodeRow node={child} depth={depth + 1} {onSelectPath} />
      {/each}
    </div>
  {/if}
</div>
