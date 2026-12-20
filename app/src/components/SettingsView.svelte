<script lang="ts">
  import type { AppBootstrapState } from "../lib/types";
  import {
    googleDriveLogin,
    googleDriveLogout,
    setE2eePassphrase,
    triggerPopout,
    updateSettings,
  } from "../lib/api";

  let {
    bootstrap,
    onRefresh,
    onOpenWizard,
  }: {
    bootstrap: AppBootstrapState;
    onRefresh: () => Promise<void>;
    onOpenWizard?: () => void;
  } = $props();

  let wowRoot = $state("");
  let clientId = $state("");
  let clientSecret = $state("");
  let useAppData = $state(false);
  let addonsMode = $state<"hybrid" | "full_mirror">("hybrid");
  let autoSync = $state(true);
  let intervalMins = $state(15);
  let autoStart = $state(true);
  let quietPopouts = $state(true);
  let e2eeEnabled = $state(false);
  let passphrase = $state("");
  let statusMsg = $state<string | null>(null);
  let errorMsg = $state<string | null>(null);
  let busy = $state(false);

  $effect(() => {
    wowRoot = bootstrap.config.wow_root ?? "";
    clientId = bootstrap.config.google_drive.client_id ?? "";
    clientSecret = bootstrap.config.google_drive.client_secret ?? "";
    useAppData = bootstrap.config.google_drive.use_app_data_folder;
    addonsMode = bootstrap.config.addons_sync_mode;
    autoSync = bootstrap.config.auto_sync_enabled;
    intervalMins = bootstrap.config.sync_interval_minutes;
    autoStart = bootstrap.config.auto_start_enabled;
    quietPopouts = bootstrap.config.quiet_popouts;
    e2eeEnabled = bootstrap.config.e2ee_enabled;
  });

  async function saveAll() {
    busy = true;
    statusMsg = null;
    errorMsg = null;
    try {
      await updateSettings({
        wow_root: wowRoot.trim() || null,
        addons_sync_mode: addonsMode,
        auto_sync_enabled: autoSync,
        sync_interval_minutes: Number(intervalMins) || 15,
        auto_start_enabled: autoStart,
        quiet_popouts: quietPopouts,
        e2ee_enabled: e2eeEnabled,
        google_drive: {
          client_id: clientId.trim(),
          client_secret: clientSecret.trim() || null,
          use_app_data_folder: useAppData,
        },
      });
      if (e2eeEnabled && passphrase.trim()) {
        await setE2eePassphrase(passphrase.trim());
      }
      await onRefresh();
      statusMsg = "Settings saved.";
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function connectGoogle() {
    busy = true;
    errorMsg = null;
    statusMsg = null;
    try {
      await saveAll();
      const auth = await googleDriveLogin();
      await onRefresh();
      statusMsg = "Connected to Google Drive as " + (auth.account_email ?? "Google Account");
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  async function disconnectGoogle() {
    busy = true;
    try {
      await googleDriveLogout();
      await onRefresh();
      statusMsg = "Disconnected Google Drive.";
    } catch (e) {
      errorMsg = String(e);
    } finally {
      busy = false;
    }
  }

  const phase2Providers = [
    { name: "Dropbox", tier: "2 GB Free", note: "OAuth 2.0 PKCE App Folder" },
    { name: "OneDrive", tier: "5 GB Free", note: "Microsoft Graph AppFolder" },
    { name: "Cloudflare R2", tier: "10 GB Free", note: "S3-Compatible, 0 egress" },
    { name: "WebDAV", tier: "Nextcloud / Koofr / NAS", note: "Self-hosted & EU clouds" },
    { name: "MEGA", tier: "20 GB Free", note: "Experimental custom E2EE" },
  ];
</script>

<div class="h-full overflow-y-auto p-6 space-y-6 max-w-[860px]">
  <div class="flex items-start justify-between gap-4">
    <div>
      <h1 class="text-[20px] font-semibold tracking-tight text-[#EDEFF5]">Cloud &amp; Security</h1>
      <p class="mt-1 text-[12.5px] text-[#8E95A5]">
        Configure your World of Warcraft directory, Google Drive OAuth 2.0 PKCE connection, optional client-side encryption, and background daemon behavior.
      </p>
    </div>
    {#if onOpenWizard}
      <button
        onclick={onOpenWizard}
        class="px-3 py-1.5 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[12px] text-[#EDEFF5] shrink-0"
      >
        Re-run Setup &amp; Tutorial
      </button>
    {/if}
  </div>

  {#if statusMsg}
    <div class="px-3.5 py-2 rounded-md bg-[#34C77B]/10 border border-[#34C77B]/25 text-[12px] text-[#34C77B]">
      {statusMsg}
    </div>
  {/if}
  {#if errorMsg}
    <div class="px-3.5 py-2 rounded-md bg-[#E55353]/10 border border-[#E55353]/25 text-[12px] text-[#E55353]">
      {errorMsg}
    </div>
  {/if}

  <!-- WoW Path -->
  <section class="vault-card rounded-lg p-4 space-y-3">
    <h2 class="text-[13px] font-semibold text-[#EDEFF5]">World of Warcraft Installation</h2>
    <div>
      <label class="block text-[11.5px] text-[#8E95A5] mb-1" for="wow-root">Install Root Path</label>
      <input
        id="wow-root"
        type="text"
        bind:value={wowRoot}
        placeholder="C:\Program Files (x86)\World of Warcraft"
        class="w-full px-3 py-2 rounded-md bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[12px] text-[#EDEFF5] outline-none focus:border-[#5B8DEF]/60"
      />
    </div>
    <div class="flex items-center gap-4 text-[12px]">
      <label class="flex items-center gap-2 cursor-pointer">
        <input type="radio" name="addonsMode" value="hybrid" bind:group={addonsMode} class="accent-[#5B8DEF]" />
        <span>Hybrid AddOns (Manifest + Custom AddOns &amp; Media)</span>
      </label>
      <label class="flex items-center gap-2 cursor-pointer">
        <input type="radio" name="addonsMode" value="full_mirror" bind:group={addonsMode} class="accent-[#5B8DEF]" />
        <span>Full Binary Mirror (Interface\AddOns)</span>
      </label>
    </div>
  </section>

  <!-- Google Drive v1 -->
  <section class="vault-card rounded-lg p-4 space-y-3">
    <div class="flex items-center justify-between">
      <div>
        <h2 class="text-[13px] font-semibold text-[#EDEFF5]">Google Drive (OAuth 2.0 PKCE Loopback)</h2>
        <p class="text-[11.5px] text-[#8E95A5]">
          Tokens are stored exclusively in Windows Credential Manager (never in plaintext files).
        </p>
      </div>
      {#if bootstrap.cloud_auth.connected}
        <button
          disabled={busy}
          onclick={disconnectGoogle}
          class="px-3 py-1.5 rounded-md bg-[#E55353]/15 hover:bg-[#E55353]/25 border border-[#E55353]/30 text-[12px] text-[#E55353]"
        >
          Disconnect
        </button>
      {:else}
        <button
          disabled={busy || !clientId.trim()}
          onclick={connectGoogle}
          class="px-3.5 py-1.5 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12px] font-medium text-[#0B0C0F] disabled:opacity-50"
        >
          Sign in with Google
        </button>
      {/if}
    </div>

    <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
      <div>
        <label class="block text-[11.5px] text-[#8E95A5] mb-1" for="gd-cid">Google OAuth Desktop Client ID</label>
        <input
          id="gd-cid"
          type="text"
          bind:value={clientId}
          placeholder="xxxx.apps.googleusercontent.com"
          class="w-full px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[12px] text-[#EDEFF5] outline-none focus:border-[#5B8DEF]/60"
        />
      </div>
      <div>
        <label class="block text-[11.5px] text-[#8E95A5] mb-1" for="gd-sec">Client Secret (Optional for Desktop App)</label>
        <input
          id="gd-sec"
          type="password"
          bind:value={clientSecret}
          placeholder="Optional"
          class="w-full px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[12px] text-[#EDEFF5] outline-none focus:border-[#5B8DEF]/60"
        />
      </div>
    </div>

    <label class="flex items-center gap-2 text-[12px] text-[#8E95A5] cursor-pointer">
      <input type="checkbox" bind:checked={useAppData} class="accent-[#5B8DEF]" />
      <span>Use hidden Google Drive appDataFolder (drive.appdata) instead of visible WTFVault folder (drive.file)</span>
    </label>

    <!-- Phase 2 Provider Slots -->
    <div class="pt-3 border-t border-white/[0.06]">
      <div class="text-[11px] uppercase tracking-wider text-[#5A6170] mb-2">
        Additional Cloud Providers (Phase 2 - Pluggable CloudProvider Trait)
      </div>
      <div class="grid grid-cols-2 md:grid-cols-3 gap-2">
        {#each phase2Providers as p}
          <div class="px-3 py-2 rounded-md bg-[#111318] border border-white/[0.05] opacity-75">
            <div class="flex items-center justify-between text-[12px] font-medium text-[#EDEFF5]">
              <span>{p.name}</span>
              <span class="text-[10px] text-[#5A6170]">Phase 2</span>
            </div>
            <div class="text-[10.5px] text-[#8E95A5]">{p.tier}</div>
          </div>
        {/each}
      </div>
    </div>
  </section>

  <!-- E2EE & Background Daemon -->
  <section class="vault-card rounded-lg p-4 space-y-3">
    <h2 class="text-[13px] font-semibold text-[#EDEFF5]">Encryption &amp; Background Daemon</h2>

    <label class="flex items-center gap-2.5 text-[12px] text-[#EDEFF5] cursor-pointer">
      <input type="checkbox" bind:checked={e2eeEnabled} class="accent-[#5B8DEF]" />
      <span>Enable Client-Side E2EE (Argon2id + XChaCha20-Poly1305 per blob)</span>
    </label>

    {#if e2eeEnabled}
      <div>
        <label class="block text-[11.5px] text-[#8E95A5] mb-1" for="e2ee-pass">
          Vault Passphrase (kept in RAM only, never saved to disk)
        </label>
        <input
          id="e2ee-pass"
          type="password"
          bind:value={passphrase}
          placeholder="Enter encryption passphrase..."
          class="w-full px-3 py-1.5 rounded-md bg-[#0B0C0F] border border-white/[0.08] text-[12px] text-[#EDEFF5] outline-none focus:border-[#5B8DEF]/60"
        />
      </div>
    {/if}

    <div class="grid grid-cols-1 md:grid-cols-2 gap-3 pt-1">
      <label class="flex items-center gap-2 text-[12px] text-[#EDEFF5] cursor-pointer">
        <input type="checkbox" bind:checked={autoStart} class="accent-[#5B8DEF]" />
        <span>Launch minimized in System Tray on Windows startup</span>
      </label>
      <label class="flex items-center gap-2 text-[12px] text-[#EDEFF5] cursor-pointer">
        <input type="checkbox" bind:checked={autoSync} class="accent-[#5B8DEF]" />
        <span>Automatic background sync after WoW closes</span>
      </label>
      <label class="flex items-center gap-2 text-[12px] text-[#EDEFF5] cursor-pointer">
        <input type="checkbox" bind:checked={quietPopouts} class="accent-[#5B8DEF]" />
        <span>Quiet mode (show pop-outs only on guards/conflicts)</span>
      </label>
      <div class="flex items-center gap-2 text-[12px] text-[#8E95A5]">
        <span>Sync interval (minutes):</span>
        <input
          type="number"
          min="5"
          max="240"
          bind:value={intervalMins}
          class="w-20 px-2 py-1 rounded bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[#EDEFF5]"
        />
      </div>
    </div>

    <div class="pt-2 flex items-center justify-between">
      <button
        onclick={() =>
          triggerPopout({
            severity: "warning",
            title: "WTFVault Pop-Out Preview",
            message: "Custom frameless tray alert ready. Quiet by default.",
            account_id: null,
          })}
        class="px-3 py-1.5 rounded-md bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[12px] text-[#8E95A5]"
      >
        Test Tray Pop-Out
      </button>

      <button
        disabled={busy}
        onclick={saveAll}
        class="px-4 py-2 rounded-md bg-[#5B8DEF] hover:bg-[#4C7EE0] text-[12.5px] font-medium text-[#0B0C0F] disabled:opacity-50"
      >
        {busy ? "Saving..." : "Save Configuration"}
      </button>
    </div>
  </section>
</div>
