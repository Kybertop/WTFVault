<script lang="ts">
  import {invoke} from "@tauri-apps/api/core";
  import {onMount} from "svelte";
  import type { AccountSummary, ClearScope, LuaInspectionResult } from "../lib/types";
  import { clearAddonSettings, inspectSavedVariables } from "../lib/api";
  import { formatBytes } from "../lib/format";
  import LuaNodeRow from "./LuaNodeRow.svelte";

  let {
    account,
    initialRelPath = null,
    wowRunning = false,
    onMutated,
  }: {
    account: AccountSummary | null;
    initialRelPath: string | null;
    wowRunning: boolean;
    onMutated: () => Promise<void>;
  } = $props();

  let search = $state("");
  let selectedRelPath = $state<string | null>(null);
  let activePath = $state<string[]>([]);
  let inspection = $state<LuaInspectionResult | null>(null);
  let loading = $state(false);
  let errorMsg = $state<string | null>(null);
  let noticeMsg = $state<string | null>(null);
  let confirmClear = $state<{ label: string; scope: ClearScope } | null>(null);

  let unlocked=$state(false);
  let draft=$state("");
  let action=$state<"edit"|"remove"|null>(null);
  let request=0;
  let selected=$derived.by(()=>{
    let nodes=inspection?.roots??[];
    let current:import("../lib/types").LuaTreeNode|undefined;
    for(const key of activePath.slice(1)) {
      current=nodes.find(n=>n.key===key);
      if(!current) return;
      nodes=current.children;
    }
    return current;
  });
  function selectPath(p:string[]) {
    activePath=[selectedRelPath??"",...p];
    action=null;
    const value=selected?.preview??"";
    draft=selected?.kind==="string" ? value.slice(1,-1) : value;
  }
  async function saveNode() {
    if(!unlocked || !account || !selected || !inspection || !action || wowRunning || loading) return;
    loading=true;
    errorMsg=noticeMsg=null;
    try {
      await invoke("edit_saved_setting",{flavor:account.flavor,accountId:account.account_id,relPath:selectedRelPath,
        path:selected.path,revision:inspection.revision,replacement:action==="remove"?null:draft});
      action=null;
      unlocked=false;
      await loadFile(selectedRelPath!);
      noticeMsg="Saved. Undo is available in Rollback History.";
      await onMutated();
    } catch(e) {errorMsg=String(e)}
    finally {loading=false}
  }

  onMount(() => {
    if (initialRelPath && account) {
      loadFile(initialRelPath);
    } else if (account && account.account_saved_vars.length > 0 && !selectedRelPath) {
      loadFile(account.account_saved_vars[0].rel_path);
    }
  });

  let filteredFiles = $derived(
    [...(account?.account_saved_vars??[]),...(account?.characters??[]).flatMap(ch=>ch.character_files??[])].filter((f) =>
      f.rel_path.toLowerCase().includes(search.trim().toLowerCase())
    )
  );

  async function loadFile(relPath: string) {
    if (!account) return;
    const token=++request;
    action=null;
    unlocked=false;
    confirmClear=null;
    inspection=null;
    selectedRelPath = relPath;
    activePath = [relPath];
    loading = true;
    errorMsg = null;
    noticeMsg = null;
    try {
      const parsed = await inspectSavedVariables(account.flavor, account.account_id, relPath);
      if (token===request) inspection=parsed;
    } catch (e) {
      if(token!==request) return;
      errorMsg = String(e);
      inspection = null;
    } finally {
      if(token===request) loading = false;
    }
  }

  async function executeClear() {
    if (!account || !selectedRelPath || !confirmClear) return;
    loading = true;
    errorMsg = null;
    try {
      const res = await clearAddonSettings(
        account.flavor,
        account.account_id,
        selectedRelPath,
        confirmClear.scope
      );
      noticeMsg = res.action + " (automatic rollback saved to " + res.backup_path + ")";
      confirmClear = null;
      await onMutated();
      if (res.action.startsWith("Removed")) {
        inspection = null;
      } else {
        await loadFile(selectedRelPath);
      }
    } catch (e) {
      errorMsg = String(e);
    } finally {
      loading = false;
    }
  }
</script>

{#if !account}
  <div class="h-full flex items-center justify-center p-8 text-[#8E95A5] text-[13px]">
    Select an account first to inspect SavedVariables.
  </div>
{:else}
  <div class="h-full flex min-h-0">
    <!-- Left SavedVariables File List -->
    <div class="w-[260px] shrink-0 border-r border-white/[0.06] bg-[#0F1116] flex flex-col min-h-0">
      <div class="p-3 border-b border-white/[0.06]">
        <input
          type="text"
          bind:value={search}
          placeholder="Search SavedVariables..."
          class="w-full px-2.5 py-1.5 rounded-md bg-[#161920] border border-white/[0.08] text-[12px] text-[#EDEFF5] placeholder-[#5A6170] outline-none focus:border-[#5B8DEF]/60"
        />
      </div>
      <div class="scroll-fade-y flex-1 p-2 space-y-0.5">
        {#each filteredFiles as sv}
          <button
            disabled={loading}
            onclick={() => loadFile(sv.rel_path)}
            class="w-full px-2.5 py-1.5 rounded-md flex items-center justify-between gap-2 text-left text-[12px] {selectedRelPath === sv.rel_path
              ? 'bg-[#1D212B] text-[#EDEFF5]'
              : 'text-[#8E95A5] hover:bg-[#161920] hover:text-[#EDEFF5]'}"
          >
            <span class="truncate" title={sv.rel_path}>{sv.name.replace(/\.lua$/i,"")}
              {#if !sv.rel_path.startsWith("SavedVariables/")}<small class="block text-[#8E95A5]">{sv.rel_path.split("/").slice(0,2).reverse().join(" · ")}</small>{/if}
            </span>
            <span class="text-[10.5px] text-[#5A6170] tabular-nums shrink-0">{formatBytes(sv.bytes)}</span>
          </button>
        {/each}
      </div>
    </div>

    <!-- Right Inspector Pane -->
    <div class="flex-1 flex flex-col min-w-0 min-h-0">
      <!-- Sticky Path Bar -->
      <div class="px-4 py-2.5 border-b border-white/[0.06] bg-[#111318] flex items-center justify-between gap-3">
        <div class="flex items-center gap-1.5 font-mono-code text-[11.5px] text-[#8E95A5] truncate">
          <span class="text-[#EDEFF5]">{account.nickname || account.account_id}</span>
          {#each activePath as seg}
            <span class="text-[#5A6170]">&gt;</span>
            <span class="truncate">{seg}</span>
          {/each}
        </div>
        {#if selectedRelPath}
          <button
            disabled={wowRunning || loading}
            onclick={() => (confirmClear = { label: selectedRelPath!, scope: { mode: "whole_file" } })}
            class="px-2.5 py-1 rounded bg-[#E55353]/15 hover:bg-[#E55353]/25 border border-[#E55353]/30 text-[11.5px] text-[#E55353] shrink-0 disabled:opacity-50"
          >
            Clear Addon Settings
          </button>
        {/if}
      </div>

      {#if inspection}
        <div class="p-3 text-xs bg-[#161920] space-y-2 border-b border-white/5">
          <label><input type="checkbox" disabled={loading} bind:checked={unlocked} onchange={()=>action=null} /> Advanced · I know what I'm doing</label>
          {#if unlocked}
            {#if wowRunning}<p class="text-[#E5A93B]">Draft only. Exit all WoW clients before saving. Changed files must be reopened.</p>{/if}
            {#if selected}
              <div class="break-all text-[#B3BED3]">{selected.path.join(" → ")} · {selected.kind}</div>
              {#if action}
                <p class="text-[#E5A93B]">{action==="remove"?"Remove this entry and all its children?":"Save the new value?"} A rollback will be saved.</p>
                <button class="mr-3 text-[#E55353]" disabled={loading || wowRunning} onclick={saveNode}>Confirm {action}</button>
                <button onclick={()=>action=null}>Cancel</button>
              {:else}
                <div class="flex flex-wrap gap-3 items-center">
                  {#if selected.kind==="boolean" || selected.kind==="number" || (selected.kind==="string" && !selected.preview.endsWith('..."'))}
                    <input class="flex-1 rounded bg-[#0B0C0F] p-2 min-w-0" aria-label="New value" bind:value={draft}/>
                    <button class="text-[#80ABFF]" onclick={()=>action="edit"}>Review edit</button>
                  {/if}
                  {#if selected.path.length>1 && !/^\[\d+\]$/.test(selected.key)}
                    <button class="text-[#E57777]" onclick={()=>action="remove"}>Remove entry</button>
                  {/if}
                </div>
              {/if}
            {:else}<p>Select an entry in the tree. Encoded sequences can be removed as a whole.</p>{/if}
          {/if}
        </div>
      {/if}
      {#if noticeMsg}
        <div class="mx-4 mt-3 px-3 py-2 rounded-md bg-[#34C77B]/10 border border-[#34C77B]/25 text-[12px] text-[#34C77B]">
          {noticeMsg}
        </div>
      {/if}
      {#if errorMsg}
        <div class="mx-4 mt-3 px-3 py-2 rounded-md bg-[#E55353]/10 border border-[#E55353]/25 text-[12px] text-[#E55353]">
          {errorMsg}
        </div>
      {/if}

      {#if confirmClear}
        <div class="mx-4 mt-3 p-3 rounded-lg bg-[#161920] border border-[#E55353]/40 flex items-center justify-between gap-3">
          <div class="text-[12px] text-[#EDEFF5]">
            Clear <span class="font-mono-code text-[#E55353]">{confirmClear.label}</span>? A local rollback backup will be created automatically first.
          </div>
          <div class="flex items-center gap-2 shrink-0">
            <button
              onclick={() => (confirmClear = null)}
              class="px-2.5 py-1 rounded bg-[#1D212B] text-[11.5px] text-[#8E95A5]"
            >
              Cancel
            </button>
            <button
              onclick={executeClear}
              class="px-2.5 py-1 rounded bg-[#E55353] text-[11.5px] font-medium text-white"
            >
              Confirm Clear
            </button>
          </div>
        </div>
      {/if}

      <div class="flex-1 overflow-y-auto p-4 space-y-4">
        {#if loading}
          <div class="text-[12.5px] text-[#8E95A5]">Parsing Lua SavedVariables safely...</div>
        {:else if inspection}
          {#if inspection.profiles.length > 0}
            <div class="vault-card rounded-lg p-3.5 space-y-2.5">
              <div class="text-[11.5px] font-medium text-[#EDEFF5]">Detected AddOn Profiles</div>
              {#each inspection.profiles as prof}
                <div class="flex flex-wrap items-center gap-2 text-[11.5px]">
                  <span class="px-2 py-0.5 rounded bg-[#5B8DEF]/15 text-[#5B8DEF] font-mono-code">
                    {prof.root_var} ({prof.framework})
                  </span>
                  {#each prof.profile_names as pname}
                    <span class="inline-flex items-center gap-1.5 px-2 py-0.5 rounded bg-[#1D212B] border border-white/[0.06] text-[#EDEFF5]">
                      <span>{pname}</span>
                      <button
                        disabled={wowRunning}
                        title="Clear this profile only"
                        onclick={() =>
                          (confirmClear = {
                            label: prof.root_var + " -> profile '" + pname + "'",
                            scope: { mode: "profile", root_var: prof.root_var, profile_name: pname },
                          })}
                        class="text-[#5A6170] hover:text-[#E55353] font-mono-code text-[10px]"
                      >
                        x
                      </button>
                    </span>
                  {/each}
                </div>
              {/each}
            </div>
          {/if}

          <div class="vault-card rounded-lg p-2">
            {#each inspection.roots as root}
              <LuaNodeRow
                node={root}
                onSelectPath={selectPath}
              />
            {/each}
          </div>
        {:else}
          <div class="text-[12.5px] text-[#8E95A5]">Select a SavedVariables file on the left to inspect its Lua tree.</div>
        {/if}
      </div>
    </div>
  </div>
{/if}
