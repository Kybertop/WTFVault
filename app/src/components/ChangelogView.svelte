<script lang="ts">
  import { onMount } from "svelte";
  import type { ChangelogRelease } from "../lib/types";
  import { getChangelog, openExternalUrl } from "../lib/api";

  const CURRENT_VERSION = "0.10.0";

  const OFFLINE_FALLBACK: ChangelogRelease[] = [
    {
      tag_name: "v0.10.0", version: "0.10.0", name: "WTFVault v0.10.0",
      published_at: "2026-12-28T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.10.0",
      body: "Native media buttons, desktop window layouts, follow alerts and SilverDragon sightings. No corner marker.",
    },
    {
      tag_name: "v0.9.2", version: "0.9.2", name: "WTFVault v0.9.2",
      published_at: "2026-12-28T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.9.2",
      body: "Install Companion while playing. Use /reload, then /wvmedia for combat hiding.",
    },
    {
      tag_name: "v0.9.1", version: "0.9.1", name: "WTFVault v0.9.1",
      published_at: "2026-12-28T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.9.1",
      body: "Update WTFVault while playing. Only the desktop app restarts. Companion updates wait until all WoW clients exit.",
    },
    {
      tag_name: "v0.9.0", version: "0.9.0", name: "WTFVault v0.9.0",
      published_at: "2026-12-28T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.9.0",
      body: "Control Windows media over WoW. Optional album art, hover mode and combat hiding via Companion.",
    },
    {
      tag_name: "v0.8.0", version: "0.8.0", name: "WTFVault v0.8.0",
      published_at: "2026-12-28T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.8.0",
      body: "Transfer selected AddOn files and supported character profiles between local accounts. Preview, queue and undo changes.",
    },
    {
      tag_name: "v0.7.1", version: "0.7.1", name: "WTFVault v0.7.1",
      published_at: "2026-12-27T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.7.1",
      body: "Choose a resolution or a custom window size for new WoW clients.",
    },
    {
      tag_name: "v0.7.0", version: "0.7.0", name: "WTFVault v0.7.0",
      published_at: "2026-12-27T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.7.0",
      body: "Play WoW directly from the title bar. Pick a game version, window mode and number of clients.",
    },
    {
      tag_name: "v0.6.3", version: "0.6.3", name: "WTFVault v0.6.3",
      published_at: "2026-12-27T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.6.3",
      body: "Companion applies supported profiles on first login and handles late-loading addons. No automatic file overwrite on exit.",
    },
    {
      tag_name: "v0.6.2", version: "0.6.2", name: "WTFVault v0.6.2",
      published_at: "2026-12-27T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.6.2",
      body: "Name Check keeps partial results when Armory is unavailable and skips invalid realm folders.",
    },
    {
      tag_name: "v0.6.1", version: "0.6.1", name: "WTFVault v0.6.1",
      published_at: "2026-12-27T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.6.1",
      body: "Prevents update restart loops and duplicate tray processes.",
    },
    {
      tag_name: "v0.6.0", version: "0.6.0", name: "WTFVault v0.6.0",
      published_at: "2026-12-27T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.6.0",
      body: "Mounto detection, mount icons, per-character boss details and WoW Forever support.",
    },
    {
      tag_name: "v0.5.1", version: "0.5.1", name: "WTFVault v0.5.1",
      published_at: "2026-12-26T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.5.1",
      body: "First-run wizard fix, Mounto statistics, instance resets, character favorites, multi-account backups, profile copies, guarded settings edits and Armory improvements.",
    },
    {
      tag_name: "v0.4.0", version: "0.4.0", name: "WTFVault v0.4.0",
      published_at: "2026-12-27T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.4.0",
      body: "- Review cloud history and restore on a fresh PC.\n- Safer MEGA uploads, local rollbacks and WoW process checks.\n- Find add-ons on CurseForge and review inactive characters.\n- Removed Auction House.",
    },
    {
      tag_name: "v0.3.9",
      version: "0.3.9",
      name: "WTFVault v0.3.9",
      published_at: "2026-12-22T09:35:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.3.9",
      body: [
        "### Auto-Hide Inactive Characters & Interactive Character Cleanup",
        "- **Auto-hide inactive (> 1 year) by default:** Account Overview now defaults to Active characters (<= 365 days, always keeping your Main Char Template visible) with live filter pills for **Active**, **Inactive >1y**, **Stale / Deleted**, and **All**, plus a quick banner showing how many old characters are hidden.",
        "- **Interactive Clean Up Characters modal:** Click **Clean Up...** on any account to choose between **Delete Inactive** (> 1 year, > 180d, > 90d, or Unseen / Deleted) and **Keep Only Selected** (pick only the characters you play; every unchecked non-protected folder is removed).",
        "- **Full safety built in:** Your configured Main Char Template is always protected, WoW Running locks destructive deletion, empty realm folders are cleaned automatically, and a full local **Rollback History** snapshot is saved before deleting anything.",
        "- **Main Template auto-reapply:** Deleted characters are automatically cleared from template history so if you ever log into one again later, **Auto-apply to new chars** transfers settings from your Main Char Template automatically.",
        "- **Missing character data hint:** Characters with no recorded addon/login data yet (no level, ilvl, gold, or last-seen timestamp) now display a subtle `No data yet - log in to populate` hint on Account Overview cards and `No data - log in first` in the Cleanup modal.",
      ].join("\n"),
    },
    {
      tag_name: "v0.3.8",
      version: "0.3.8",
      name: "WTFVault v0.3.8",
      published_at: "2026-12-21T22:55:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.3.8",
      body: [
        "### Interactive Backup Now, Clean Cloud Mirror & Conflict Resolution",
        "- Clicking **Backup Now** now opens an interactive modal scoped strictly to the selected account, letting you choose **Settings Only (WTF & SavedVariables)** or **Settings + AddOns (Clean Mirror)**.",
        "- Built-in conflict resolution: when another PC has a newer or diverged cloud snapshot, the Backup modal shows its details with an explicit **Overwrite & Backup** confirmation checkbox (plus a 1-click **Compare & Restore** shortcut) instead of failing on a dead-end error.",
        "- Automatic post-commit cloud cleanup: superseded snapshots and old AddOn bundles/chunks are automatically deleted from MEGA/cloud after each new backup commits (true clean mirror, no cumulative storage bloat).",
        "- Old/unowned cloud account cleanup: delete stale accounts directly inside the Backup modal or from **Cloud & Security -> Accounts Stored in Cloud**, freeing their manifests and orphaned bundles automatically.",
        "- Background auto-sync now only tracks accounts already in cloud or set as Main Account, and duplicate sync error banners are fixed (single clean banner).",
      ].join("\n"),
    },
    {
      tag_name: "v0.3.7",
      version: "0.3.7",
      name: "WTFVault v0.3.7",
      published_at: "2026-12-21T10:45:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.3.7",
      body: [
        "### Complete Retail Midnight Auction Catalog & Mounts Fix",
        "- Switched Auction House catalog generation (cache v3) from Wago DB2 ItemSearchName (equipment-only) to the complete ItemSparse table — restoring ALL tradeable Mounts (Vial of the Sands, Sky Golem, Crimson Deathcharger, Poseidus, Mecha-Mogul Mk2, Crowd Pummeler 2-30, etc.), Consumables, Gems, Glyphs, Housing, Item Enhancements, Reagents, Recipes, Bags, and modern DF/TWW/Midnight BoE-variant gear (~15,200 previously hidden live EU AH items restored!).",
        "- Added a dedicated top-level Mounts category in the Auction House sidebar for 1-click browsing alongside Miscellaneous -> Mounts.",
        "- Added a live market fallback in search and item details so any active Blizzard Auction House listing is guaranteed to appear and never be silently hidden.",
      ].join("\n"),
    },
    {
      tag_name: "v0.3.6",
      version: "0.3.6",
      name: "WTFVault v0.3.6",
      published_at: "2026-12-21T00:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.3.6",
      body: [
        "### Auction House Fixes & Improvements",
        "- Fixed Blizzard API HTTP 429 Too Many Requests during initial sync: replaced 92-request realm discovery with 1-request Connected Realm Search API, added automatic Retry-After / exponential backoff on 429/5xx, fetched commodities first, paced realm scans gently, and added partial-failure resilience.",
        "- Cleaned Retail catalog (cache v2): filtered out internal/dev/monster items (e.g. 12.0 Monster - ...) and strictly Bind-on-Pickup / Quest items via ItemSparse Bonding while preserving BoE, BoU, Mounts, Housing, Battle Pets, and Commodities.",
        "- Auto-defaulted 'Only show items with active listings' when a region snapshot is synced, removed duplicate sync error banners (single clean banner with Retry + Dismiss), and replaced raw '?' icon placeholders with a clean monochrome SVG fallback.",
        "- Fixed Titlebar version badge to read dynamically from the build version (v0.3.6) so it never drifts out of sync.",
      ].join("\n"),
    },
    {
      tag_name: "v0.3.5",
      version: "0.3.5",
      name: "WTFVault v0.3.5",
      published_at: "2026-12-21T10:30:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.3.5",
      body: [
        "- Added full Retail Auction House Browser (EU & US) with all 15 Midnight 12.1.7 in-game categories including Housing, Profession Equipment, Battle Pets, Mounts, and live WoW Token.",
        "- Added direct Blizzard Battle.net Game Data AH API sync (10-way concurrent with If-Modified-Since & local zstd cache) with sub-2ms local search and cross-realm comparison (Cheapest Realm to Buy vs Highest Realm to Sell).",
        "- Added right-click Auction Favorites synced across PCs via cloud settings.json, plus region-wide Commodity Price Depth Ladder.",
      ].join("\n"),
    },
    {
      tag_name: "v0.3.4",
      version: "0.3.4",
      name: "WTFVault v0.3.4",
      published_at: "2026-12-21T10:00:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.3.4",
      body: [
        "- Added Interactive 3D Character Preview (ZamModelViewer via Tauri zam:// local disk-cached proxy, Wago.tools DB2 displayId resolver, and full Retail Midnight 12.1.7 race table including Dracthyr, Earthen, and Haranir).",
        "- Added Full Character Armory Profile modal with manual EU/US lookup, equipped gear, Raider.IO Mythic+ & Raid progression grouped by expansion (Legion through Midnight), achievement points, rarest mounts (MountsRarity), and rarest titles.",
        "- Added Character Name Availability Checker across My Realms, Popular EU/US, or all 268 EU / 246 US official Retail realms with live two-stage Raider.IO + Blizzard Armory checks and 1-click Inspect in 3D.",
        "- Upgraded Companion Addon to v0.2.3 (Midnight 12.1.7) to capture live equipped transmog, race/sex, achievement points, collected mounts, and known titles.",
      ].join("\n"),
    },
    {
      tag_name: "v0.3.3",
      version: "0.3.3",
      name: "WTFVault v0.3.3",
      published_at: "2026-12-21T09:10:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.3.3",
      body: [
        "- Added live auto-refresh (1.5s debounced watcher on WTF/Account) plus a manual Refresh button in the Titlebar and Account Overview.",
        "- Added Cloud-Synced Portable App Settings (settings.json on MEGA/Google Drive/Local) syncing Main Account, Main Character Templates, Backup Scope, AddOns mode, and Nicknames across PCs while preserving local WoW paths.",
        "- Added Unseen (Likely Deleted) character filter and automatic Main Character Template re-apply if a removed character is ever logged into again.",
        "- Updated Companion Addon to v0.2.2 with live ilvl and zone refresh events.",
      ].join("\n"),
    },
    {
      tag_name: "v0.3.2",
      version: "0.3.2",
      name: "WTFVault v0.3.2",
      published_at: "2026-12-21T08:55:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.3.2",
      body: [
        "- Fixed character metadata loading for multi-word realms (e.g. Tarren Mill vs TarrenMill normalization) so Level, ilvl, Class, Faction, and Total Account Gold populate accurately.",
        "- Added automatic fallback character enrichment from existing SavedInstances.lua and ElvUI.lua SavedVariables so alts populate immediately.",
        "- Updated WTFVault Companion Addon to v0.2.1 with pcall-guarded Midnight 12.1.7 spec capture and guaranteed auto-install/update on startup.",
        "- Restored Installed AddOns tab in the sidebar and added this in-app Changelog view.",
      ].join("\n"),
    },
    {
      tag_name: "v0.3.1",
      version: "0.3.1",
      name: "WTFVault v0.3.1",
      published_at: "2026-12-21T08:35:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.3.1",
      body: "- Fixed MEGA and Google Drive login persistence across restarts by enabling native Windows Credential Manager (windows-native) in keyring v3.",
    },
    {
      tag_name: "v0.3.0",
      version: "0.3.0",
      name: "WTFVault v0.3.0",
      published_at: "2026-12-21T08:25:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.3.0",
      body: [
        "- Added Force Restore While WoW Is Open with automatic safety rollback and locked-file reporting.",
        "- Added Full AddOns Sync (Interface/AddOns) toggle with real local folder size and storage/time warning.",
        "- Added Safe Auto-Sync with Confirmation banner so background sync never silently overwrites Cloud.",
        "- Added Automatic Self-Updater via GitHub Releases with SHA-256 verification and instant relaunch.",
      ].join("\n"),
    },
    {
      tag_name: "v0.2.1",
      version: "0.2.1",
      name: "WTFVault v0.2.1",
      published_at: "2026-12-21T08:11:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.2.1",
      body: [
        "- Redesigned Sync & Restore into clear side-by-side Cloud -> This PC and This PC -> Cloud cards with collapsed Changed AddOns.",
        "- Added full live progress reporting (downloading, verifying, rollback, applying, queued) across titlebar, modal, and bottom bar.",
      ].join("\n"),
    },
    {
      tag_name: "v0.2.0",
      version: "0.2.0",
      name: "WTFVault v0.2.0",
      published_at: "2026-12-20T16:30:00Z",
      html_url: "https://github.com/Kybertop/WTFVault/releases/tag/v0.2.0",
      body: [
        "- Added native MEGA cloud sync (20 GB free) with fast 8 MiB chunked tar.zst resumable bundles.",
        "- Added character search, sorting, realm grouping, Main Character Template cloning, and safe Ghost Character cleanup.",
      ].join("\n"),
    },
  ];

  let releases = $state<ChangelogRelease[]>(OFFLINE_FALLBACK);
  let loading = $state(false);
  let sourceNote = $state<string>("Embedded release history");

  function parseBullets(body: string): string[] {
    return body
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => l.startsWith("- ") || l.startsWith("* "))
      .map((l) => l.replace(/^[-*]\s+/, "").replaceAll("**", "").replaceAll("`", ""));
  }

  function formatDate(iso: string): string {
    if (!iso) return "";
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    return d.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
  }

  async function loadLive() {
    loading = true;
    try {
      const live = await getChangelog();
      if (live.length > 0) {
        releases = live;
        sourceNote = "Synced from GitHub Releases (Kybertop/WTFVault)";
      }
    } catch {
      sourceNote = "Offline mode - showing embedded release history";
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    loadLive();
  });
</script>

<div class="p-6 max-w-[900px] mx-auto space-y-5">
  <div class="flex items-start justify-between gap-4">
    <div>
      <h1 class="text-[20px] font-semibold tracking-tight text-[#EDEFF5]">Changelog</h1>
      <p class="mt-1 text-[12.5px] text-[#8E95A5]">
        Release history for WTFVault ({sourceNote}).
      </p>
    </div>
    <button
      disabled={loading}
      onclick={loadLive}
      class="px-3 py-1.5 rounded-md bg-[#161920] hover:bg-[#1D212B] border border-white/[0.08] text-[12px] text-[#EDEFF5] shrink-0 disabled:opacity-50"
    >
      {loading ? "Refreshing..." : "Refresh"}
    </button>
  </div>

  <div class="space-y-3.5">
    {#each releases as rel, idx}
      {const bullets = $derived(parseBullets(rel.body))}
      <article class="vault-card rounded-lg p-5 space-y-3">
        <div class="flex items-center justify-between gap-3">
          <div class="flex items-center gap-2.5 flex-wrap">
            <h2 class="text-[15px] font-semibold text-[#EDEFF5]">{rel.name}</h2>
            <span class="px-2 py-0.5 rounded bg-white/[0.05] font-mono-code text-[11px] text-[#8E95A5]">
              {rel.tag_name}
            </span>
            {#if rel.version === CURRENT_VERSION}
              <span class="px-2 py-0.5 rounded bg-[#34C77B]/15 border border-[#34C77B]/35 text-[10.5px] font-medium text-[#34C77B]">
                Current
              </span>
            {/if}
            {#if idx === 0}
              <span class="px-2 py-0.5 rounded bg-[#5B8DEF]/15 border border-[#5B8DEF]/35 text-[10.5px] font-medium text-[#5B8DEF]">
                Latest
              </span>
            {/if}
          </div>
          <div class="flex items-center gap-3 shrink-0">
            {#if rel.published_at}
              <span class="text-[11.5px] font-mono-code text-[#8E95A5]">{formatDate(rel.published_at)}</span>
            {/if}
            <button
              onclick={() => openExternalUrl(rel.html_url)}
              class="px-2.5 py-1 rounded bg-[#1D212B] hover:bg-[#252A36] border border-white/[0.08] text-[11px] text-[#EDEFF5]"
            >
              GitHub -&gt;
            </button>
          </div>
        </div>

        {#if bullets.length > 0}
          <ul class="space-y-1.5 text-[12.5px] text-[#C8CDD9] pl-4 list-disc">
            {#each bullets as item}
              <li class="leading-relaxed">{item}</li>
            {/each}
          </ul>
        {:else if rel.body}
          <p class="text-[12.5px] text-[#C8CDD9] whitespace-pre-line leading-relaxed">{rel.body}</p>
        {/if}
      </article>
    {/each}
  </div>
</div>
