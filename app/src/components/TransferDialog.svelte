<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import type { AccountSummary, MainCharacterRef, CharacterSummary } from "../lib/types";

  let { source, accounts, mains, running, close, done }: {
    source: AccountSummary; accounts: AccountSummary[]; mains: Record<string, MainCharacterRef>;
    running: boolean; close: () => void; done: (label: string) => void;
  } = $props();

  type Mode = "account" | "profile" | "character";
  type Preview = { revision: string; actions: string[] };
  const labels = { account: "Full account file", profile: "Profile only", character: "Character file" };
  const key = (c: CharacterSummary) => c.name + " - " + c.realm;
  const label = (a: AccountSummary) => a.nickname || a.account_id;
  function main(a: AccountSummary) {
    const m = mains[a.flavor + "::" + a.account_id];
    const c = a.characters.find(c => c.name === m?.character_name && c.realm === m.realm);
    return c ? key(c) : "";
  }
  let dialog: HTMLDialogElement;
  let targets = $derived(accounts.filter(a => a.flavor === source.flavor && a.account_id !== source.account_id));
  let targetId = $state("");
  let target = $derived(targets.find(a => a.account_id === targetId));
  let from = $state(untrack(() => main(source)));
  let to = $state("");
  let sender = $derived(source.characters.find(c => key(c) === from));
  let receiver = $derived(target?.characters.find(c => key(c) === to));
  let search = $state("");
  let choices = $state<Record<string, Mode | "">>({});
  let preview = $state<Preview | null>(null);
  let busy = $state(false);
  let queued = $state(false);
  let accepted = $state(false);
  let error = $state("");
  let rows = $derived([
    ...source.account_saved_vars.map(f => ({ name: f.name, char: false, id: "a:" + f.name })),
    ...(sender?.character_files ?? []).map(f => ({ name: f.name, char: true, id: "c:" + f.name })),
  ].filter(f => f.name.toLowerCase() !== "wtfvault.lua").sort((a,b) => a.name.localeCompare(b.name)));
  let files = $derived(rows.filter(f => choices[f.id]).map(f => ({name:f.name, mode:choices[f.id] as Mode})));
  let whole = $derived(files.some(f => f.mode === "account"));
  let request = $derived({
    source: source.account_id, target: targetId, flavor: source.flavor, files,
    from: sender ? [sender.realm,sender.name] : null, to: receiver ? [receiver.realm,receiver.name] : null,
  });
  function reset() {
    choices = {};
    error = "";
    accepted = false;
  }
  async function review() {
    busy = true;
    accepted = false;
    error = "";
    try {
      preview = await invoke<Preview>("preview_transfer", {request: $state.snapshot(request)});
    } catch (e) { error = String(e); }
    finally { busy = false; }
  }
  async function apply() {
    if (!preview || !target || busy || running) return;
    busy = true;
    queued = false;
    try {
      await invoke("apply_transfer", {request: $state.snapshot(request), revision:preview.revision});
      done(label(target));
    } catch (e) {
      preview = null;
      error = String(e);
    } finally { busy = false; }
  }
  $effect(() => {
    if (queued && !running && target) untrack(() => void apply());
  });
  onMount(() => dialog.showModal());
</script>

<dialog bind:this={dialog} aria-label="Transfer AddOns" oncancel={e => {
  if (busy || queued) e.preventDefault();
}} onclose={close}>
  <header>
    <h2>Transfer AddOns</h2>
    <p>{label(source)} → {target ? label(target) : "Choose destination"} · {source.flavor.replaceAll("_","")}</p>
  </header>
  {#if !preview}
    <fieldset disabled={busy}>
      <label>Destination account
        <select bind:value={targetId} onchange={e => {
          const a = targets.find(a => a.account_id === e.currentTarget.value);
          to = a ? main(a) : "";
          reset();
        }}>
          <option value="">Select account</option>
          {#each targets as a}
            <option value={a.account_id}>{label(a)}{targets.some(b => b !== a && label(b) === label(a)) ? " · " + a.account_id : ""}</option>
          {/each}
        </select>
      </label>
      <div class="pair">
        <label>From character
          <select bind:value={from} onchange={reset}>
            <option value="">Account only</option>
            {#each source.characters as c}<option value={key(c)}>{key(c)}</option>{/each}
          </select>
        </label>
        <label>To character
          <select bind:value={to} disabled={!target} onchange={reset}>
            <option value="">Account only</option>
            {#each target?.characters ?? [] as c}<option value={key(c)}>{key(c)}</option>{/each}
          </select>
        </label>
      </div>
      <p>Choose both characters for character files and supported AceDB profiles. Changing accounts or characters resets selections.</p>
      <input type="search" aria-label="Find AddOn" placeholder="Find AddOn…" bind:value={search}/>
      <div class="list">
        {#each rows.filter(f => f.name.toLowerCase().includes(search.trim().toLowerCase())) as row (row.id)}
          <div class="row">
            <div>{row.name.slice(0,-4)} <small>{row.char ? "Character" : "Account"}</small></div>
            <select aria-label={row.id} disabled={row.char && !receiver} value={choices[row.id] || ""}
              onchange={e => { choices[row.id] = e.currentTarget.value as Mode; error = ""; }}>
              <option value="">Skip</option>
              {#if row.char}
                <option value="character">Character file</option>
              {:else}
                <option value="profile" disabled={!sender || !receiver}>Profile only</option>
                <option value="account">Full account file</option>
              {/if}
            </select>
          </div>
        {:else}<p>No matching settings.</p>{/each}
      </div>
    </fieldset>
  {:else}
    {#if files.some(f => f.mode !== "account")}<p>{from} → {to}</p>{/if}
    <div class="list">
      {#each files as file, i}
        <div class="row"><div>{file.name} <small>{labels[file.mode]}</small></div><strong>{preview.actions[i]}</strong></div>
      {/each}
    </div>
    <p>Local copy with rollback. Profiles get a new name. Source files stay unchanged.</p>
    {#if whole}<p class="warn">Full account files may replace profiles, history and statistics for every character on {target && label(target)}.</p>{/if}
    {#if running}
      <p class="warn">Keep this dialog open. Copy starts after all WoW windows exit. /reload can overwrite files. Changes since review stop the transfer.</p>
    {/if}
    {#if (whole || running) && !queued}
      <label><input type="checkbox" bind:checked={accepted}/> I understand and approve these changes{running ? " after WoW exits" : ""}.</label>
    {/if}
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
  <footer>
    <span>{queued ? "Waiting for WoW to exit…" : busy ? "Working…" : files.length + " selected"}</span>
    <button disabled={busy} onclick={close}>{queued ? "Cancel transfer" : "Cancel"}</button>
    {#if preview}
      {#if !queued}
        <button disabled={busy} onclick={() => preview = null}>Back</button>
        <button class="primary" disabled={busy || !target || ((running || whole) && !accepted) || preview.actions.every(a => a === "Unchanged")}
          onclick={() => running ? queued = true : apply()}>{running ? "Queue after exit" : "Copy settings"}</button>
      {/if}
    {:else}
      <button class="primary" disabled={busy || !target || !files.length} onclick={review}>Review transfer</button>
    {/if}
  </footer>
</dialog>

<style>
  dialog{margin:auto;width:min(580px,94vw);max-height:92vh;overflow:auto;background:#11141a;color:#edeff5;border:1px solid #303747;border-radius:14px;padding:20px;font-size:13px;overflow-wrap:anywhere;color-scheme:dark;box-shadow:0 24px 70px #0009}
  dialog::backdrop{background:#03060bcc}
  h2{font-size:18px;font-weight:600}
  p,small,span{color:#a6b1c6}
  p{margin:6px 0 12px}
  fieldset,label{min-width:0;display:block}
  input[type=search],select,button{background:#1b202b;border:1px solid #343d50;border-radius:7px;padding:7px 10px}
  input[type=search],label select{display:block;width:100%;margin-top:5px}
  .pair{display:grid;grid-template-columns:repeat(auto-fit,minmax(185px,1fr));gap:10px;margin:10px 0}
  .list{max-height:31vh;overflow:auto;margin:10px 0}
  .row,footer{display:flex;align-items:center;gap:8px;justify-content:space-between;padding:6px 0;border-bottom:1px solid #242935}
  .row select{width:158px;flex-shrink:0}
  small{display:block}
  strong{color:#83acff}
  footer{flex-wrap:wrap;justify-content:flex-end;margin-top:12px;border:0}
  span{margin-right:auto}
  .primary{background:#6799ff;color:#090c12;font-weight:600}
  button:enabled:hover{filter:brightness(1.2)}
  :disabled:not(fieldset){opacity:.5}
  .warn{color:#efb25c}
  [role=alert]{color:#ff8585}
</style>
