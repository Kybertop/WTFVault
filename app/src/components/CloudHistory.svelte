<script lang="ts">
  import { listCloudAccounts, runRestore, openExternalUrl } from "../lib/api";
  import type { CloudAccountSummary } from "../lib/types";

  let { disabled, retention, refresh }: {
    disabled: boolean; retention: number; refresh: () => Promise<void>;
  } = $props();
  let accounts = $state<CloudAccountSummary[]>([]);
  let open = $state(false);
  let busy = $state(false);
  let message = $state("");
  let selected = $state("");
  let addons = $state(false);
  let accepted = $state(false);

  async function toggle() {
    open = !open;
    if (!open) return;
    busy = true;
    message = selected = "";
    accounts = [];
    try {
      accounts = await listCloudAccounts();
      if (!accounts.length) message = "No backups yet. Start on your main PC.";
    } catch (e) { message = String(e); }
    finally { busy = false; }
  }

  async function restore(account: CloudAccountSummary, path: string) {
    if (busy || disabled || !accepted || selected !== path) return;
    busy = true;
    try {
      await runRestore(account.flavor, account.account_id, path, {
        restore_addons: addons, config_wtf_mode: "portable_only",
        override_blizzard_server_sync: false, rollback_retention: retention
      }, false);
      selected = "";
      await refresh();
      message = "Restored " + account.account_id + ". Undo is available in Rollbacks.";
    } catch (e) { message = String(e); }
    finally { busy = false; }
  }
</script>

<section class="vault-card mx-6 mt-5 p-4 text-xs space-y-3">
  <button class="flex w-full justify-between items-center text-[#EDEFF5] font-medium" disabled={busy} aria-expanded={open} onclick={toggle}>
    Cloud backups &amp; version history
    <span class="text-[#80ABFF]">{busy ? "Working…" : open ? "Close" : "Browse"}</span>
  </button>
  {#if open}
    {#if message}<p role="status" class="break-words">{message}</p>{/if}
    {#each accounts as account}
      <div class="space-y-2 border-t border-white/10 pt-3">
        <h3 class="font-semibold break-all">{account.nickname || account.account_id} · {account.flavor}
          {#if !account.exists_locally}<span class="text-[#80ABFF]"> · New on this PC</span>{/if}
        </h3>
        {#each account.history.length ? account.history : [{manifest_path: account.latest_manifest_path, created_utc: account.last_updated_utc, machine_name: account.source_machine_name, saved_vars_count: account.saved_vars_count}] as version}
          <button class="w-full flex flex-wrap gap-2 justify-between text-left rounded-md bg-white/5 hover:bg-white/10 p-2" disabled={busy}
            onclick={() => { selected = selected === version.manifest_path ? "" : version.manifest_path; accepted = addons = false; }}>
            <span class="break-all">{new Date(version.created_utc).toLocaleString()} · {version.machine_name} · {version.saved_vars_count} saved variables</span>
            <span class="text-[#80ABFF]">{version.manifest_path === account.latest_manifest_path ? "Latest" : "Older version"} · Review</span>
          </button>
          {#if selected === version.manifest_path}
            <div class="space-y-3 p-3">
              <label class="block"><input type="checkbox" bind:checked={addons} /> Include add-on files if backed up</label>
              <label class="block text-[#E5A93B]"><input type="checkbox" bind:checked={accepted} /> Replace matching local files with this version. Save a rollback first.</label>
              <button class="bg-[#5B8DEF] text-black rounded-md px-3 py-2 disabled:opacity-40" disabled={!accepted || disabled || busy} onclick={() => restore(account, version.manifest_path)}>Restore to this PC</button>
            </div>
          {/if}
        {/each}
        {#if account.addon_names.length}
          <details>
            <summary class="cursor-pointer">Add-ons · {account.addon_names.length} · Find on CurseForge</summary>
            <div class="flex flex-wrap gap-2 mt-2 max-h-40 overflow-auto">
              {#each account.addon_names as name}
                <button class="break-all text-[#80ABFF] hover:underline" onclick={() => openExternalUrl("https://www.curseforge.com/wow/search?class=addons&search=" + encodeURIComponent(name))}>{name}</button>
              {/each}
            </div>
          </details>
        {/if}
      </div>
    {/each}
  {/if}
</section>
