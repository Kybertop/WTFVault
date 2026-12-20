<script lang="ts">
  import type { RollbackReceipt } from "../lib/types";
  import { formatTimestamp } from "../lib/format";

  let {
    rollbacks = [],
    wowRunning = false,
    busy = false,
    onUndo,
  }: {
    rollbacks: RollbackReceipt[];
    wowRunning: boolean;
    busy: boolean;
    onUndo: (rollbackId: string) => Promise<void>;
  } = $props();
</script>

<div class="h-full overflow-y-auto p-6 space-y-5">
  <div>
    <h1 class="text-[20px] font-semibold tracking-tight text-[#EDEFF5]">Rollback History</h1>
    <p class="mt-1 text-[12.5px] text-[#8E95A5]">
      Every cloud restore automatically snapshots your previous local WTF files here so you can undo with one click.
    </p>
  </div>

  {#if rollbacks.length === 0}
    <div class="vault-card rounded-lg p-6 text-[13px] text-[#8E95A5]">
      No local pre-restore rollbacks recorded yet.
    </div>
  {:else}
    <div class="space-y-2.5">
      {#each rollbacks as rb}
        <div class="vault-card rounded-lg p-4 flex items-center justify-between gap-4">
          <div class="min-w-0">
            <div class="flex items-center gap-2">
              <span class="font-mono-code text-[12.5px] font-medium text-[#EDEFF5]">{rb.rollback_id}</span>
              <span class="px-2 py-0.5 rounded bg-white/[0.05] text-[10.5px] text-[#8E95A5]">
                {rb.flavor} / {rb.account_id}
              </span>
            </div>
            <div class="mt-1 text-[11.5px] text-[#8E95A5] tabular-nums">
              Created {formatTimestamp(rb.created_utc)} | {rb.backed_up_files.length} files backed up | {rb.restored_files.length} restored
            </div>
          </div>
          <button
            disabled={busy || wowRunning}
            onclick={() => onUndo(rb.rollback_id)}
            class="px-3.5 py-1.5 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[12px] font-medium text-[#EDEFF5] shrink-0 disabled:opacity-50"
          >
            1-Click Undo
          </button>
        </div>
      {/each}
    </div>
  {/if}
</div>
