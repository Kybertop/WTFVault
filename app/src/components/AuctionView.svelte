<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import type {
    AuctionRegion,
    AuctionStatus,
    AuctionSearchResponse,
    AuctionSyncProgress,
    ItemAuctionSummary,
    ItemAuctionDetails,
  } from "../lib/types";
  import {
    getAuctionStatus,
    saveBlizzardApiCredentials,
    clearBlizzardApiCredentials,
    syncAuctionRegion,
    searchAuctionItems,
    getAuctionItemDetails,
    toggleAuctionFavorite,
    openExternalUrl,
  } from "../lib/api";

  let region = $state<AuctionRegion>("eu");
  let status = $state<AuctionStatus | null>(null);
  let searchResp = $state<AuctionSearchResponse | null>(null);
  let loadingStatus = $state(true);
  let loadingSearch = $state(false);
  let syncing = $state(false);
  let syncProgress = $state<AuctionSyncProgress | null>(null);
  let errorMsg = $state<string | null>(null);

  // Search & filter state
  let queryText = $state("");
  let selectedCategoryId = $state<number | null>(null);
  let selectedSubclassId = $state<number | null>(null);
  let favoritesOnly = $state(false);
  let onlyInStock = $state(false);
  let userTouchedInStock = $state(false);
  let failedIcons = $state<Record<string, boolean>>({});
  let minQuality = $state<number | null>(null);
  let minPriceGold = $state<string>("");
  let maxPriceGold = $state<string>("");
  let sortBy = $state<"price_asc" | "price_desc" | "qty_desc" | "name_asc" | "spread_desc">("price_asc");
  let page = $state(1);
  const pageSize = 100;
  let showFilters = $state(false);

  // Cross-realm detail panel
  let selectedDetails = $state<ItemAuctionDetails | null>(null);
  let loadingDetails = $state(false);
  let detailMode = $state<"buy" | "sell">("buy");
  let detailRealmFilter = $state("");

  // Blizzard API credentials modal
  let showApiModal = $state(false);
  let clientIdInput = $state("");
  let clientSecretInput = $state("");
  let savingCreds = $state(false);
  let credsError = $state<string | null>(null);

  let unlistenProgress: UnlistenFn | null = null;
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;
  let hourlyTimer: ReturnType<typeof setInterval> | null = null;
  let newSnapshotHint = $state(false);

  let activeCategory = $derived(
    status?.categories.find((c) => c.class_id === selectedCategoryId) ?? null
  );

  let isWowTokenView = $derived(selectedCategoryId === 18);

  let filteredDetailRealms = $derived.by(() => {
    if (!selectedDetails) return [];
    const q = detailRealmFilter.trim().toLowerCase();
    let list = [...selectedDetails.realms];
    if (q) {
      list = list.filter(
        (r) =>
          r.realm_name.toLowerCase().includes(q) ||
          r.realm_names.some((n) => n.toLowerCase().includes(q))
      );
    }
    if (detailMode === "sell") {
      list.sort((a, b) => b.min_buyout - a.min_buyout);
    } else {
      list.sort((a, b) => a.min_buyout - b.min_buyout);
    }
    return list;
  });

  let activeSnapshotUnix = $derived(
    region === "eu" ? status?.eu_snapshot_unix ?? null : status?.us_snapshot_unix ?? null
  );
  let activeRealmCount = $derived(
    region === "eu" ? status?.eu_realm_count ?? 0 : status?.us_realm_count ?? 0
  );

  function qualityColor(q: number): string {
    switch (q) {
      case 0:
        return "#9D9D9D";
      case 1:
        return "#EDEFF5";
      case 2:
        return "#1EFF00";
      case 3:
        return "#3B9EFF";
      case 4:
        return "#B56BFF";
      case 5:
        return "#FF8C1A";
      default:
        return "#EDEFF5";
    }
  }

  function formatGoldParts(copper: number | null): { g: string; s: string; c: string } | null {
    if (copper === null || copper === undefined) return null;
    const total = Math.max(0, Math.floor(copper));
    const g = Math.floor(total / 10000);
    const s = Math.floor((total % 10000) / 100);
    const c = total % 100;
    return {
      g: g.toLocaleString("en-US"),
      s: s.toString().padStart(2, "0"),
      c: c.toString().padStart(2, "0"),
    };
  }

  function formatRelativeAge(unixSec: number | null): string {
    if (!unixSec) return "Not synced";
    const diff = Math.max(0, Math.floor(Date.now() / 1000) - unixSec);
    if (diff < 60) return "Just now";
    if (diff < 3600) return Math.floor(diff / 60) + "m ago";
    if (diff < 86400) return Math.floor(diff / 3600) + "h ago";
    return Math.floor(diff / 86400) + "d ago";
  }

  function formatTokenTime(iso: string | null): string {
    if (!iso) return "";
    try {
      const d = new Date(iso);
      return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    } catch {
      return iso;
    }
  }

  function iconUrl(icon: string | null): string | null {
    if (!icon) return null;
    return "https://wow.zamimg.com/images/wow/icons/medium/" + icon + ".jpg";
  }

  function syncDefaultInStockForStatus(st: AuctionStatus | null) {
    if (userTouchedInStock || !st) return;
    const snap = region === "eu" ? st.eu_snapshot_unix : st.us_snapshot_unix;
    const realms = region === "eu" ? st.eu_realm_count : st.us_realm_count;
    onlyInStock = Boolean(snap || realms > 0);
  }

  async function refreshStatus() {
    try {
      status = await getAuctionStatus(region);
      syncing = status.syncing;
      syncDefaultInStockForStatus(status);
    } catch (e) {
      errorMsg = String(e);
    } finally {
      loadingStatus = false;
    }
  }

  async function runSearch(resetPage = false) {
    if (isWowTokenView) return;
    if (resetPage) page = 1;
    loadingSearch = true;
    errorMsg = null;
    try {
      const minG = minPriceGold.trim() ? parseInt(minPriceGold.trim(), 10) : null;
      const maxG = maxPriceGold.trim() ? parseInt(maxPriceGold.trim(), 10) : null;
      searchResp = await searchAuctionItems({
        region,
        query: queryText,
        category_id: selectedCategoryId,
        subclass_id: selectedSubclassId,
        min_quality: minQuality,
        max_quality: null,
        min_price_gold: Number.isFinite(minG) ? minG : null,
        max_price_gold: Number.isFinite(maxG) ? maxG : null,
        only_in_stock: onlyInStock,
        favorites_only: favoritesOnly,
        sort_by: sortBy,
        page,
        page_size: pageSize,
      });
    } catch (e) {
      errorMsg = String(e);
    } finally {
      loadingSearch = false;
    }
  }

  function scheduleSearch() {
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      runSearch(true);
    }, 150);
  }

  async function handleRegionSwitch(next: AuctionRegion) {
    if (region === next) return;
    region = next;
    selectedDetails = null;
    newSnapshotHint = false;
    await refreshStatus();
    if (!isWowTokenView) {
      await runSearch(true);
    }
  }

  async function handleSelectCategory(classId: number | null) {
    selectedCategoryId = classId;
    selectedSubclassId = null;
    favoritesOnly = false;
    selectedDetails = null;
    if (classId === 18) {
      await refreshStatus();
    } else {
      await runSearch(true);
    }
  }

  async function handleSelectSubclass(subId: number | null) {
    selectedSubclassId = subId;
    await runSearch(true);
  }

  async function handleToggleFavoritesFilter() {
    favoritesOnly = !favoritesOnly;
    if (favoritesOnly && selectedCategoryId === 18) {
      selectedCategoryId = null;
    }
    await runSearch(true);
  }

  async function handleSync(force = false) {
    if (syncing) return;
    syncing = true;
    errorMsg = null;
    newSnapshotHint = false;
    try {
      status = await syncAuctionRegion(region, force);
      syncDefaultInStockForStatus(status);
      if (!isWowTokenView) {
        await runSearch(false);
      }
      if (selectedDetails) {
        await openItemDetails(selectedDetails.summary);
      }
    } catch (e) {
      errorMsg = String(e);
    } finally {
      syncing = false;
    }
  }

  async function openItemDetails(item: ItemAuctionSummary) {
    loadingDetails = true;
    detailRealmFilter = "";
    try {
      selectedDetails = await getAuctionItemDetails(region, item.key);
    } catch (e) {
      errorMsg = String(e);
    } finally {
      loadingDetails = false;
    }
  }

  async function handleToggleFavoriteItem(key: string, ev?: MouseEvent) {
    if (ev) {
      ev.preventDefault();
      ev.stopPropagation();
    }
    try {
      const updatedFavs = await toggleAuctionFavorite(key);
      const isFav = updatedFavs.includes(key);
      if (searchResp) {
        searchResp = {
          ...searchResp,
          items: searchResp.items.map((it) =>
            it.key === key ? { ...it, is_favorite: isFav } : it
          ),
        };
      }
      if (selectedDetails && selectedDetails.summary.key === key) {
        selectedDetails = {
          ...selectedDetails,
          summary: { ...selectedDetails.summary, is_favorite: isFav },
        };
      }
      if (favoritesOnly && !isFav) {
        await runSearch(false);
      }
    } catch (e) {
      errorMsg = String(e);
    }
  }

  async function handleSaveCredentials() {
    credsError = null;
    savingCreds = true;
    try {
      await saveBlizzardApiCredentials(clientIdInput, clientSecretInput);
      clientIdInput = "";
      clientSecretInput = "";
      showApiModal = false;
      await refreshStatus();
      // Immediately start syncing the active region once credentials are verified
      await handleSync(false);
    } catch (e) {
      credsError = String(e);
    } finally {
      savingCreds = false;
    }
  }

  async function handleClearCredentials() {
    credsError = null;
    try {
      await clearBlizzardApiCredentials();
      await refreshStatus();
    } catch (e) {
      credsError = String(e);
    }
  }

  onMount(async () => {
    try {
      unlistenProgress = await listen<AuctionSyncProgress>("auction-sync-progress", (ev) => {
        if (ev.payload.phase === "error") {
          syncProgress = null;
          return;
        }
        syncProgress = ev.payload;
        if (ev.payload.phase === "done") {
          setTimeout(() => {
            if (syncProgress && syncProgress.phase === "done") {
              syncProgress = null;
            }
          }, 3500);
        }
      });
    } catch {
      // Ignore outside Tauri runtime
    }

    await refreshStatus();
    if (status && !status.catalog_loaded) {
      await handleSync(false);
    } else {
      await runSearch(true);
    }

    // Check every 60s whether a new Blizzard hourly snapshot window (:12 EU / :11 US) has passed
    hourlyTimer = setInterval(() => {
      if (!status?.blizzard_api.configured || syncing) return;
      const snap = region === "eu" ? status.eu_snapshot_unix : status.us_snapshot_unix;
      if (!snap) return;
      const ageSecs = Math.floor(Date.now() / 1000) - snap;
      const targetMin = region === "eu" ? 13 : 12;
      const nowMin = new Date().getUTCMinutes();
      if (ageSecs > 3300 && nowMin >= targetMin) {
        newSnapshotHint = true;
      }
    }, 60_000);
  });

  onDestroy(() => {
    if (unlistenProgress) unlistenProgress();
    if (debounceTimer) clearTimeout(debounceTimer);
    if (hourlyTimer) clearInterval(hourlyTimer);
  });
</script>

<div class="h-full flex flex-col bg-[#0B0C0F] text-[#EDEFF5] overflow-hidden select-none">
  <!-- Top Browse Bar (Clean In-Game AH Layout) -->
  <div class="shrink-0 px-4 py-2.5 bg-[#111318] border-b border-white/[0.06] flex flex-wrap items-center gap-2.5">
    <!-- Region Toggle -->
    <div class="inline-flex rounded-md bg-[#0B0C0F] p-0.5 border border-white/[0.07]">
      <button
        onclick={() => handleRegionSwitch("eu")}
        class="px-2.5 py-1 text-[11px] font-mono-code rounded transition-colors {region === 'eu'
          ? 'bg-[#232836] text-[#EDEFF5] font-semibold'
          : 'text-[#7C8496] hover:text-[#EDEFF5]'}"
      >
        EU
      </button>
      <button
        onclick={() => handleRegionSwitch("us")}
        class="px-2.5 py-1 text-[11px] font-mono-code rounded transition-colors {region === 'us'
          ? 'bg-[#232836] text-[#EDEFF5] font-semibold'
          : 'text-[#7C8496] hover:text-[#EDEFF5]'}"
      >
        US
      </button>
    </div>

    <!-- Favorites Star Toggle -->
    <button
      onclick={handleToggleFavoritesFilter}
      title="Show Favorite Items"
      class="h-[30px] w-[30px] flex items-center justify-center rounded-md border transition-colors {favoritesOnly
        ? 'bg-[#2A2414] border-[#E5A93B]/60 text-[#E5A93B]'
        : 'bg-[#161920] border-white/[0.08] text-[#8E95A5] hover:text-[#E5A93B]'}"
    >
      <svg class="w-4 h-4" viewBox="0 0 24 24" fill={favoritesOnly ? "currentColor" : "none"} stroke="currentColor" stroke-width="1.5">
        <polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2" />
      </svg>
    </button>

    <!-- Search Input -->
    <div class="relative flex-1 min-w-[200px] max-w-[420px]">
      <svg class="w-3.5 h-3.5 text-[#646C7E] absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
        <circle cx="11" cy="11" r="8" />
        <path d="m21 21-4.3-4.3" />
      </svg>
      <input
        type="text"
        bind:value={queryText}
        oninput={scheduleSearch}
        onkeydown={(e) => {
          if (e.key === "Enter") runSearch(true);
        }}
        placeholder="Search items, mounts, pets or item ID..."
        class="w-full h-[30px] pl-8 pr-7 rounded-md bg-[#0B0C0F] border border-white/[0.08] text-[12px] text-[#EDEFF5] placeholder-[#5A6170] focus:outline-none focus:border-[#5B8DEF]"
      />
      {#if queryText}
        <button
          onclick={() => {
            queryText = "";
            runSearch(true);
          }}
          class="absolute right-2 top-1/2 -translate-y-1/2 text-[#646C7E] hover:text-[#EDEFF5]"
          aria-label="Clear search"
        >
          <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
            <path d="M18 6 6 18M6 6l12 12" />
          </svg>
        </button>
      {/if}
    </div>

    <!-- Filter Popover Toggle -->
    <div class="relative">
      <button
        onclick={() => (showFilters = !showFilters)}
        class="h-[30px] px-2.5 rounded-md border text-[12px] flex items-center gap-1.5 transition-colors {showFilters || minQuality !== null || onlyInStock || minPriceGold || maxPriceGold || sortBy !== 'price_asc'
          ? 'bg-[#1D2434] border-[#5B8DEF]/50 text-[#EDEFF5]'
          : 'bg-[#161920] border-white/[0.08] text-[#B4BAC8] hover:text-[#EDEFF5]'}"
      >
        <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
          <polygon points="22 3 2 3 10 12.46 10 19 14 21 14 12.46 22 3" />
        </svg>
        <span>Filter</span>
      </button>

      {#if showFilters}
        <div class="absolute right-0 mt-1.5 w-[280px] rounded-lg bg-[#161920] border border-white/[0.1] shadow-2xl p-3.5 z-30 space-y-3 text-[12px]">
          <div class="flex items-center justify-between">
            <span class="font-medium text-[#EDEFF5]">Filters &amp; Sort</span>
            <button
              onclick={() => {
                minQuality = null;
                onlyInStock = false;
                minPriceGold = "";
                maxPriceGold = "";
                sortBy = "price_asc";
                runSearch(true);
              }}
              class="text-[11px] text-[#5B8DEF] hover:underline"
            >
              Reset
            </button>
          </div>

          <div class="space-y-1">
            <label for="ah-sort-select" class="text-[11px] text-[#8E95A5]">Sort by</label>
            <select
              id="ah-sort-select"
              bind:value={sortBy}
              onchange={() => runSearch(true)}
              class="w-full h-[30px] px-2 rounded bg-[#0B0C0F] border border-white/[0.08] text-[12px] text-[#EDEFF5]"
            >
              <option value="price_asc">Lowest Price First</option>
              <option value="price_desc">Highest Price First</option>
              <option value="spread_desc">Biggest Realm Spread (Buy/Sell)</option>
              <option value="qty_desc">Most Available</option>
              <option value="name_asc">Name (A-Z)</option>
            </select>
          </div>

          <div class="space-y-1">
            <label for="ah-quality-select" class="text-[11px] text-[#8E95A5]">Minimum Quality</label>
            <select
              id="ah-quality-select"
              bind:value={minQuality}
              onchange={() => runSearch(true)}
              class="w-full h-[30px] px-2 rounded bg-[#0B0C0F] border border-white/[0.08] text-[12px] text-[#EDEFF5]"
            >
              <option value={null}>All Qualities</option>
              <option value={1}>Common+</option>
              <option value={2}>Uncommon+</option>
              <option value={3}>Rare+</option>
              <option value={4}>Epic+</option>
              <option value={5}>Legendary</option>
            </select>
          </div>

          <div class="grid grid-cols-2 gap-2">
            <div class="space-y-1">
              <label for="ah-min-gold" class="text-[11px] text-[#8E95A5]">Min Gold</label>
              <input
                id="ah-min-gold"
                type="number"
                min="0"
                bind:value={minPriceGold}
                oninput={scheduleSearch}
                placeholder="0"
                class="w-full h-[28px] px-2 rounded bg-[#0B0C0F] border border-white/[0.08] text-[12px] font-mono-code text-[#EDEFF5]"
              />
            </div>
            <div class="space-y-1">
              <label for="ah-max-gold" class="text-[11px] text-[#8E95A5]">Max Gold</label>
              <input
                id="ah-max-gold"
                type="number"
                min="0"
                bind:value={maxPriceGold}
                oninput={scheduleSearch}
                placeholder="Any"
                class="w-full h-[28px] px-2 rounded bg-[#0B0C0F] border border-white/[0.08] text-[12px] font-mono-code text-[#EDEFF5]"
              />
            </div>
          </div>

          <label class="flex items-center gap-2 cursor-pointer pt-1">
            <input
              type="checkbox"
              bind:checked={onlyInStock}
              onchange={() => {
                userTouchedInStock = true;
                runSearch(true);
              }}
              class="rounded border-white/20 bg-[#0B0C0F]"
            />
            <span class="text-[#C5CBD8]">Only show items with active listings</span>
          </label>
        </div>
      {/if}
    </div>

    <!-- Search / Refresh Sync Button -->
    <button
      onclick={() => handleSync(false)}
      disabled={syncing}
      class="h-[30px] px-3 rounded-md text-[12px] font-medium flex items-center gap-1.5 transition-colors {newSnapshotHint
        ? 'bg-[#34C77B] text-[#0B0C0F] hover:bg-[#2EB56E]'
        : 'bg-[#5B8DEF] text-white hover:bg-[#4A7CE0]'} disabled:opacity-50"
    >
      <svg class="w-3.5 h-3.5 {syncing ? 'animate-spin' : ''}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
        <path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8" />
        <path d="M21 3v5h-5" />
      </svg>
      <span>{syncing ? "Syncing..." : newSnapshotHint ? "New Snapshot" : "Sync Prices"}</span>
    </button>

    <!-- Right-side Snapshot Status & Blizzard API Button -->
    <div class="ml-auto flex items-center gap-2">
      {#if status}
        <div class="hidden xl:flex items-center gap-2 px-2.5 py-1 rounded-md bg-[#0B0C0F] border border-white/[0.06] text-[11px] font-mono-code text-[#8E95A5]">
          {#if activeSnapshotUnix}
            <span class="w-1.5 h-1.5 rounded-full bg-[#34C77B]"></span>
            <span>Updated {formatRelativeAge(activeSnapshotUnix)}</span>
            <span class="text-[#454C5C]">|</span>
            <span>{activeRealmCount} {region.toUpperCase()} realms</span>
          {:else if status.catalog_loaded}
            <span class="w-1.5 h-1.5 rounded-full bg-[#E5A93B]"></span>
            <span>Catalog {status.catalog_item_count.toLocaleString()} items</span>
          {:else}
            <span>Loading catalog...</span>
          {/if}
        </div>
      {/if}

      <button
        onclick={() => {
          credsError = null;
          showApiModal = true;
        }}
        class="h-[30px] px-2.5 rounded-md border text-[11px] font-mono-code flex items-center gap-1.5 transition-colors {status?.blizzard_api.configured
          ? 'bg-[#161920] border-[#34C77B]/35 text-[#34C77B] hover:bg-[#1C222B]'
          : 'bg-[#261F12] border-[#E5A93B]/50 text-[#E5A93B] hover:bg-[#312817]'}"
      >
        <svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
          <path d="M21 2l-2 2m-7.61 7.61a5.5 5.5 0 1 1-7.778 7.778 5.5 5.5 0 0 1 7.777-7.777zm0 0L15.5 7.5m0 0 3 3L22 7l-3-3m-3.5 3.5L19 4" />
        </svg>
        <span>{status?.blizzard_api.configured ? "Blizzard API" : "Connect Blizzard API"}</span>
      </button>
    </div>
  </div>

  <!-- Live Sync Progress Bar (hidden when an error banner is shown so errors never duplicate) -->
  {#if syncProgress && !errorMsg && (syncing || syncProgress.phase === "done")}
    <div class="shrink-0 px-4 py-1.5 bg-[#131722] border-b border-white/[0.06] flex items-center gap-3 text-[11px]">
      <span class="text-[#C5CBD8] truncate flex-1">{syncProgress.message}</span>
      <div class="w-40 h-1.5 rounded-full bg-white/[0.08] overflow-hidden shrink-0">
        <div
          class="h-full rounded-full transition-all duration-150 {syncProgress.phase === 'done'
            ? 'bg-[#34C77B]'
            : 'bg-[#5B8DEF]'}"
          style="width: {Math.min(100, Math.max(2, syncProgress.percent))}%"
        ></div>
      </div>
      <span class="font-mono-code text-[#8E95A5] w-10 text-right tabular-nums">
        {Math.round(syncProgress.percent)}%
      </span>
    </div>
  {/if}

  <!-- Error Banner -->
  {#if errorMsg}
    <div class="shrink-0 px-4 py-2 bg-[#2B1518] border-b border-[#E55353]/30 flex items-center justify-between gap-3 text-[12px] text-[#F28B8B]">
      <span class="truncate">{errorMsg}</span>
      <div class="flex items-center gap-2 shrink-0">
        <button
          onclick={() => handleSync(false)}
          disabled={syncing}
          class="px-2 py-0.5 rounded bg-[#E55353]/20 border border-[#E55353]/40 text-[11px] font-mono-code text-[#FFD1D1] hover:bg-[#E55353]/30 disabled:opacity-50"
        >
          Retry
        </button>
        <button onclick={() => (errorMsg = null)} class="text-[11px] font-mono-code hover:text-white">
          Dismiss
        </button>
      </div>
    </div>
  {/if}

  <!-- Setup Banner when Blizzard API is not yet configured -->
  {#if status && !status.blizzard_api.configured && !isWowTokenView}
    <div class="shrink-0 px-4 py-2 bg-[#171A24] border-b border-[#E5A93B]/25 flex items-center justify-between gap-3 text-[12px]">
      <div class="text-[#C5CBD8] truncate">
        <span class="text-[#E5A93B] font-medium">Catalog Mode:</span>
        Browsing all {status.catalog_item_count.toLocaleString()} Retail Midnight items &amp; live WoW Token. Connect a free Battle.net API key to sync live EU/US realm prices.
      </div>
      <button
        onclick={() => (showApiModal = true)}
        class="shrink-0 px-2.5 py-1 rounded bg-[#E5A93B]/15 border border-[#E5A93B]/40 text-[#E5A93B] text-[11px] font-medium hover:bg-[#E5A93B]/25"
      >
        Setup Free Key (1 min)
      </button>
    </div>
  {/if}

  <!-- Main Workspace: Left Category Rail + Center Table + Right Detail Drawer -->
  <div class="flex-1 min-h-0 flex overflow-hidden">
    <!-- Left Category Rail (15 Retail Midnight In-Game Categories) -->
    <div class="w-[186px] shrink-0 bg-[#111318] border-r border-white/[0.06] overflow-y-auto py-2 px-2 space-y-0.5">
      <button
        onclick={() => handleSelectCategory(null)}
        class="w-full px-2.5 py-1.5 rounded text-left text-[12px] transition-colors {selectedCategoryId === null && !favoritesOnly
          ? 'bg-[#1D2434] text-[#EDEFF5] font-medium border border-[#5B8DEF]/35'
          : 'text-[#9AA2B2] hover:text-[#EDEFF5] hover:bg-[#161920] border border-transparent'}"
      >
        All Categories
      </button>

      {#if status}
        {#each status.categories as cat (cat.class_id)}
          <button
            onclick={() => handleSelectCategory(cat.class_id)}
            class="w-full px-2.5 py-1.5 rounded text-left text-[12px] flex items-center justify-between transition-colors {selectedCategoryId === cat.class_id
              ? 'bg-[#1D2434] text-[#EDEFF5] font-medium border border-[#5B8DEF]/35'
              : 'text-[#9AA2B2] hover:text-[#EDEFF5] hover:bg-[#161920] border border-transparent'}"
          >
            <span class="truncate">{cat.name}</span>
            {#if cat.class_id === 18 && status.wow_token}
              <span class="w-1.5 h-1.5 rounded-full bg-[#34C77B] shrink-0"></span>
            {/if}
          </button>
        {/each}
      {/if}
    </div>

    <!-- Center Content Area -->
    <div class="flex-1 min-w-0 flex flex-col overflow-hidden">
      {#if isWowTokenView}
        <!-- Dedicated Live WoW Token View -->
        <div class="flex-1 overflow-y-auto p-6">
          <div class="max-w-2xl space-y-5">
            <div class="flex items-center justify-between">
              <div>
                <h2 class="text-[18px] font-semibold text-[#EDEFF5]">WoW Token — Live Retail Prices</h2>
                <p class="text-[12px] text-[#8E95A5] mt-0.5">
                  Updated every 5 minutes via public Retail Token feed (no Blizzard API key required).
                </p>
              </div>
              <button
                onclick={() => refreshStatus()}
                class="px-3 py-1.5 rounded-md bg-[#161920] border border-white/[0.08] text-[12px] text-[#EDEFF5] hover:bg-[#1E222D]"
              >
                Refresh Token
              </button>
            </div>

            <div class="grid grid-cols-1 md:grid-cols-2 gap-4">
              <div class="rounded-lg bg-[#111318] border border-white/[0.07] p-5 space-y-2">
                <div class="flex items-center justify-between">
                  <span class="text-[11px] font-mono-code uppercase tracking-wider text-[#8E95A5]">Europe (EU)</span>
                  {#if status?.wow_token?.eu_updated_utc}
                    <span class="text-[11px] font-mono-code text-[#5A6170]">
                      Updated {formatTokenTime(status.wow_token.eu_updated_utc)}
                    </span>
                  {/if}
                </div>
                <div class="text-[28px] font-mono-code font-semibold text-[#E5C158] tabular-nums">
                  {#if status?.wow_token?.eu_gold}
                    {status.wow_token.eu_gold.toLocaleString("en-US")} <span class="text-[14px] text-[#B8983E]">g</span>
                  {:else}
                    --
                  {/if}
                </div>
                <div class="text-[11px] text-[#6E7687]">30 days of game time or Battle.net Balance</div>
              </div>

              <div class="rounded-lg bg-[#111318] border border-white/[0.07] p-5 space-y-2">
                <div class="flex items-center justify-between">
                  <span class="text-[11px] font-mono-code uppercase tracking-wider text-[#8E95A5]">Americas (US)</span>
                  {#if status?.wow_token?.us_updated_utc}
                    <span class="text-[11px] font-mono-code text-[#5A6170]">
                      Updated {formatTokenTime(status.wow_token.us_updated_utc)}
                    </span>
                  {/if}
                </div>
                <div class="text-[28px] font-mono-code font-semibold text-[#E5C158] tabular-nums">
                  {#if status?.wow_token?.us_gold}
                    {status.wow_token.us_gold.toLocaleString("en-US")} <span class="text-[14px] text-[#B8983E]">g</span>
                  {:else}
                    --
                  {/if}
                </div>
                <div class="text-[11px] text-[#6E7687]">30 days of game time or Battle.net Balance</div>
              </div>
            </div>
          </div>
        </div>
      {:else}
        <!-- Subcategory Pill Strip (e.g. Mounts under Miscellaneous) -->
        {#if activeCategory && activeCategory.subcategories.length > 0}
          <div class="shrink-0 px-3 py-2 bg-[#0E1015] border-b border-white/[0.06] flex items-center gap-1.5 overflow-x-auto">
            <button
              onclick={() => handleSelectSubclass(null)}
              class="px-2.5 py-1 rounded text-[11px] shrink-0 transition-colors {selectedSubclassId === null
                ? 'bg-[#232836] text-[#EDEFF5] font-medium'
                : 'bg-[#161920] text-[#8E95A5] hover:text-[#EDEFF5]'}"
            >
              All {activeCategory.name}
            </button>
            {#each activeCategory.subcategories as sub (sub.subclass_id)}
              <button
                onclick={() => handleSelectSubclass(sub.subclass_id)}
                class="px-2.5 py-1 rounded text-[11px] shrink-0 transition-colors {selectedSubclassId === sub.subclass_id
                  ? 'bg-[#5B8DEF]/25 text-[#9BB9F8] border border-[#5B8DEF]/40 font-medium'
                  : 'bg-[#161920] text-[#8E95A5] hover:text-[#EDEFF5] border border-transparent'}"
              >
                {sub.name}
              </button>
            {/each}
          </div>
        {/if}

        <!-- Results Table Header -->
        <div class="shrink-0 grid grid-cols-[130px_1fr_145px_145px_84px] gap-2 px-4 py-2 bg-[#111318] border-b border-white/[0.06] text-[11px] font-medium uppercase tracking-wider text-[#6E7687]">
          <button
            onclick={() => {
              sortBy = sortBy === "price_asc" ? "price_desc" : "price_asc";
              runSearch(true);
            }}
            class="text-left hover:text-[#EDEFF5] flex items-center gap-1"
          >
            <span>Price</span>
            {#if sortBy === "price_asc"}<span>^</span>{:else if sortBy === "price_desc"}<span>v</span>{/if}
          </button>
          <button
            onclick={() => {
              sortBy = "name_asc";
              runSearch(true);
            }}
            class="text-left hover:text-[#EDEFF5]"
          >
            Name
          </button>
          <div class="text-left">Cheapest Realm</div>
          <div class="text-left">Highest Realm</div>
          <button
            onclick={() => {
              sortBy = "qty_desc";
              runSearch(true);
            }}
            class="text-right hover:text-[#EDEFF5]"
          >
            Available
          </button>
        </div>

        <!-- Results Table Body -->
        <div class="flex-1 min-h-0 overflow-y-auto divide-y divide-white/[0.04]">
          {#if loadingStatus || (loadingSearch && !searchResp)}
            <div class="h-full flex items-center justify-center text-[13px] text-[#7C8496]">
              Loading Midnight Retail Auction catalog...
            </div>
          {:else if searchResp && searchResp.items.length === 0}
            <div class="h-full flex flex-col items-center justify-center text-center px-6 py-12 space-y-2">
              {#if favoritesOnly}
                <p class="text-[13px] text-[#B4BAC8]">No favorite items yet.</p>
                <p class="text-[12px] text-[#6E7687] max-w-md">
                  Tip: Right-click items to favorite them. Favorite items appear immediately when you open the Auction House.
                </p>
              {:else}
                <p class="text-[13px] text-[#B4BAC8]">No items matched your search or filters.</p>
                <p class="text-[12px] text-[#6E7687]">Try clearing a filter or searching by item name or item ID.</p>
              {/if}
            </div>
          {:else if searchResp}
            {#each searchResp.items as item (item.key)}
              {@const parts = formatGoldParts(item.min_price)}
              {@const isSelected = selectedDetails?.summary.key === item.key}
              <div
                role="button"
                tabindex="0"
                onclick={() => openItemDetails(item)}
                onkeydown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    openItemDetails(item);
                  }
                }}
                oncontextmenu={(e) => handleToggleFavoriteItem(item.key, e)}
                class="grid grid-cols-[130px_1fr_145px_145px_84px] gap-2 px-4 py-1.5 items-center text-[12px] cursor-pointer transition-colors {isSelected
                  ? 'bg-[#1D2434]'
                  : 'hover:bg-[#151821]'}"
              >
                <!-- Price -->
                <div class="font-mono-code tabular-nums truncate">
                  {#if parts}
                    <span class="text-[#E5C158] font-medium">{parts.g}</span><span class="text-[#8E7835] text-[10px] mr-1">g</span>
                    {#if item.min_price !== null && item.min_price < 1000000}
                      <span class="text-[#C0C7D6]">{parts.s}</span><span class="text-[#6E7687] text-[10px]">s</span>
                    {/if}
                  {:else}
                    <span class="text-[#555C6D]">--</span>
                  {/if}
                </div>

                <!-- Icon + Name + Favorite Star -->
                <div class="flex items-center gap-2 min-w-0">
                  <div class="w-6 h-6 rounded bg-[#161920] border border-white/[0.08] overflow-hidden shrink-0 flex items-center justify-center">
                    {#if iconUrl(item.icon) && !failedIcons[item.key]}
                      <img
                        src={iconUrl(item.icon)}
                        alt=""
                        loading="lazy"
                        onerror={() => (failedIcons = { ...failedIcons, [item.key]: true })}
                        class="w-full h-full object-cover"
                      />
                    {:else}
                      <svg class="w-3.5 h-3.5 text-[#555C6D]" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
                        <path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z" />
                        <polyline points="3.27 6.96 12 12.01 20.73 6.96" />
                        <line x1="12" y1="22.08" x2="12" y2="12" />
                      </svg>
                    {/if}
                  </div>
                  <span class="truncate font-medium" style="color: {qualityColor(item.quality)}">
                    {item.name}
                  </span>
                  {#if item.crafting_quality > 0}
                    <span class="text-[10px] font-mono-code px-1 rounded bg-white/[0.06] text-[#9AA2B2] shrink-0">
                      Q{item.crafting_quality}
                    </span>
                  {/if}
                  {#if item.is_favorite}
                    <svg class="w-3.5 h-3.5 text-[#E5A93B] shrink-0" viewBox="0 0 24 24" fill="currentColor">
                      <polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2" />
                    </svg>
                  {/if}
                </div>

                <!-- Cheapest Realm -->
                <div class="truncate text-[11px]">
                  {#if item.cheapest_realm}
                    <span class="{item.is_commodity ? 'text-[#7C8496]' : 'text-[#34C77B]'}">
                      {item.cheapest_realm}
                    </span>
                  {:else}
                    <span class="text-[#4A5060]">--</span>
                  {/if}
                </div>

                <!-- Highest Realm -->
                <div class="truncate text-[11px]">
                  {#if item.priciest_realm && !item.is_commodity}
                    <span class="text-[#E5A93B]">{item.priciest_realm}</span>
                  {:else if item.is_commodity && item.min_price !== null}
                    <span class="text-[#6E7687]">Commodity</span>
                  {:else}
                    <span class="text-[#4A5060]">--</span>
                  {/if}
                </div>

                <!-- Available Qty -->
                <div class="text-right font-mono-code tabular-nums text-[11px] text-[#B4BAC8]">
                  {item.total_quantity > 0 ? item.total_quantity.toLocaleString("en-US") : "--"}
                </div>
              </div>
            {/each}
          {/if}
        </div>

        <!-- Pagination Footer -->
        {#if searchResp}
          <div class="shrink-0 px-4 py-2 bg-[#111318] border-t border-white/[0.06] flex items-center justify-between text-[11px] text-[#8E95A5]">
            <div class="font-mono-code">
              {searchResp.total_matched.toLocaleString("en-US")} items
              <span class="text-[#4A5060] mx-1.5">|</span>
              {searchResp.elapsed_ms} ms
              <span class="text-[#4A5060] mx-1.5">|</span>
              Right-click any row to favorite
            </div>
            <div class="flex items-center gap-2">
              <button
                onclick={() => {
                  if (page > 1) {
                    page -= 1;
                    runSearch(false);
                  }
                }}
                disabled={page <= 1}
                class="px-2 py-0.5 rounded bg-[#161920] border border-white/[0.08] text-[#EDEFF5] disabled:opacity-40 hover:bg-[#1E222D]"
              >
                Prev
              </button>
              <span class="font-mono-code tabular-nums">
                Page {searchResp.page} / {searchResp.total_pages}
              </span>
              <button
                onclick={() => {
                  if (searchResp && page < searchResp.total_pages) {
                    page += 1;
                    runSearch(false);
                  }
                }}
                disabled={!searchResp || page >= searchResp.total_pages}
                class="px-2 py-0.5 rounded bg-[#161920] border border-white/[0.08] text-[#EDEFF5] disabled:opacity-40 hover:bg-[#1E222D]"
              >
                Next
              </button>
            </div>
          </div>
        {/if}
      {/if}
    </div>

    <!-- Right Cross-Realm Comparison Drawer -->
    {#if selectedDetails && !isWowTokenView}
      {@const s = selectedDetails.summary}
      {@const minParts = formatGoldParts(s.min_price)}
      {@const maxParts = formatGoldParts(s.max_realm_price)}
      {@const medParts = formatGoldParts(s.median_price)}
      <aside class="w-[410px] shrink-0 bg-[#111318] border-l border-white/[0.08] flex flex-col overflow-hidden">
        <!-- Drawer Header -->
        <div class="p-4 border-b border-white/[0.06] flex items-start gap-3">
          <div class="w-10 h-10 rounded-md bg-[#161920] border border-white/[0.1] overflow-hidden shrink-0">
            {#if iconUrl(s.icon)}
              <img src={iconUrl(s.icon)} alt="" class="w-full h-full object-cover" />
            {/if}
          </div>
          <div class="flex-1 min-w-0">
            <div class="font-semibold text-[14px] leading-snug truncate" style="color: {qualityColor(s.quality)}">
              {s.name}
            </div>
            <div class="text-[11px] font-mono-code text-[#7C8496] mt-0.5 flex items-center gap-2">
              <span>{s.pet_species_id ? "Pet #" + s.pet_species_id : "Item #" + s.item_id}</span>
              {#if s.ilvl > 1}
                <span>| iLvl {s.ilvl}</span>
              {/if}
              <button
                onclick={() => openExternalUrl(selectedDetails!.wowhead_url)}
                class="text-[#5B8DEF] hover:underline"
              >
                Wowhead
              </button>
            </div>
          </div>
          <button
            onclick={() => handleToggleFavoriteItem(s.key)}
            title="Toggle Favorite"
            class="p-1.5 rounded hover:bg-white/[0.06] {s.is_favorite ? 'text-[#E5A93B]' : 'text-[#7C8496]'}"
          >
            <svg class="w-4 h-4" viewBox="0 0 24 24" fill={s.is_favorite ? "currentColor" : "none"} stroke="currentColor" stroke-width="1.5">
              <polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2" />
            </svg>
          </button>
          <button
            onclick={() => (selectedDetails = null)}
            aria-label="Close comparison drawer"
            class="p-1.5 rounded text-[#7C8496] hover:text-[#EDEFF5] hover:bg-white/[0.06]"
          >
            <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
              <path d="M18 6 6 18M6 6l12 12" />
            </svg>
          </button>
        </div>

        <!-- Summary Cards -->
        <div class="p-3.5 grid grid-cols-2 gap-2 border-b border-white/[0.06] bg-[#0E1015]">
          <div class="p-2.5 rounded-md bg-[#161920] border border-white/[0.06]">
            <div class="text-[10px] uppercase tracking-wider text-[#34C77B]">Cheapest (Buy)</div>
            <div class="text-[14px] font-mono-code font-semibold text-[#E5C158] mt-0.5 tabular-nums">
              {minParts ? minParts.g + "g" : "--"}
            </div>
            <div class="text-[11px] text-[#9AA2B2] truncate">{s.cheapest_realm ?? "No listings"}</div>
          </div>

          <div class="p-2.5 rounded-md bg-[#161920] border border-white/[0.06]">
            <div class="text-[10px] uppercase tracking-wider text-[#E5A93B]">Highest (Sell)</div>
            <div class="text-[14px] font-mono-code font-semibold text-[#E5C158] mt-0.5 tabular-nums">
              {maxParts ? maxParts.g + "g" : "--"}
            </div>
            <div class="text-[11px] text-[#9AA2B2] truncate">{s.priciest_realm ?? "No listings"}</div>
          </div>

          <div class="p-2.5 rounded-md bg-[#161920] border border-white/[0.06]">
            <div class="text-[10px] uppercase tracking-wider text-[#7C8496]">Region Median</div>
            <div class="text-[13px] font-mono-code text-[#EDEFF5] mt-0.5 tabular-nums">
              {medParts ? medParts.g + "g" : "--"}
            </div>
          </div>

          <div class="p-2.5 rounded-md bg-[#161920] border border-white/[0.06]">
            <div class="text-[10px] uppercase tracking-wider text-[#7C8496]">Total Available</div>
            <div class="text-[13px] font-mono-code text-[#EDEFF5] mt-0.5 tabular-nums">
              {s.total_quantity.toLocaleString("en-US")}
              {#if !s.is_commodity && s.realm_count > 0}
                <span class="text-[11px] text-[#7C8496]">({s.realm_count} realms)</span>
              {/if}
            </div>
          </div>
        </div>

        {#if loadingDetails}
          <div class="flex-1 flex items-center justify-center text-[12px] text-[#7C8496]">
            Loading realm prices...
          </div>
        {:else if s.is_commodity}
          <!-- Region-Wide Commodity Price Depth Ladder -->
          <div class="p-3.5 border-b border-white/[0.06] flex items-center justify-between">
            <span class="text-[11px] font-medium text-[#C5CBD8]">
              Region-Wide Commodity ({selectedDetails.region.toUpperCase()})
            </span>
            <span class="text-[10px] font-mono-code text-[#7C8496]">
              Top {selectedDetails.commodity_tiers.length} price tiers
            </span>
          </div>
          <div class="flex-1 overflow-y-auto divide-y divide-white/[0.04]">
            {#if selectedDetails.commodity_tiers.length === 0}
              <div class="p-6 text-center text-[12px] text-[#7C8496]">
                No active listings found in the latest snapshot.
              </div>
            {:else}
              {#each selectedDetails.commodity_tiers as tier (tier.unit_price)}
                {@const tp = formatGoldParts(tier.unit_price)}
                <div class="px-4 py-2 flex items-center justify-between text-[12px] font-mono-code">
                  <div>
                    <span class="text-[#E5C158]">{tp?.g}</span><span class="text-[#8E7835] text-[10px] mr-1">g</span>
                    <span class="text-[#C0C7D6]">{tp?.s}</span><span class="text-[#6E7687] text-[10px]">s</span>
                  </div>
                  <div class="text-[#B4BAC8] tabular-nums">
                    {tier.quantity.toLocaleString("en-US")} avail
                  </div>
                </div>
              {/each}
            {/if}
          </div>
        {:else}
          <!-- Cross-Realm Comparison Controls (Buy vs Sell) -->
          <div class="p-3 border-b border-white/[0.06] space-y-2">
            <div class="grid grid-cols-2 gap-1.5 bg-[#0B0C0F] p-0.5 rounded-md border border-white/[0.07]">
              <button
                onclick={() => (detailMode = "buy")}
                class="py-1 text-[11px] font-medium rounded transition-colors {detailMode === 'buy'
                  ? 'bg-[#173025] text-[#34C77B]'
                  : 'text-[#8E95A5] hover:text-[#EDEFF5]'}"
              >
                Buy (Cheapest First)
              </button>
              <button
                onclick={() => (detailMode = "sell")}
                class="py-1 text-[11px] font-medium rounded transition-colors {detailMode === 'sell'
                  ? 'bg-[#302514] text-[#E5A93B]'
                  : 'text-[#8E95A5] hover:text-[#EDEFF5]'}"
              >
                Sell (Highest First)
              </button>
            </div>

            <input
              type="text"
              bind:value={detailRealmFilter}
              placeholder="Filter realms..."
              class="w-full h-[28px] px-2.5 rounded bg-[#0B0C0F] border border-white/[0.08] text-[12px] text-[#EDEFF5] placeholder-[#5A6170] focus:outline-none focus:border-[#5B8DEF]"
            />
          </div>

          <!-- Realm Table -->
          <div class="grid grid-cols-[1fr_92px_68px_46px] gap-1.5 px-3.5 py-1.5 bg-[#0E1015] border-b border-white/[0.06] text-[10px] uppercase tracking-wider text-[#6E7687]">
            <div>Realm</div>
            <div class="text-right">Price</div>
            <div class="text-right">vs Med</div>
            <div class="text-right">Qty</div>
          </div>

          <div class="flex-1 overflow-y-auto divide-y divide-white/[0.04]">
            {#if filteredDetailRealms.length === 0}
              <div class="p-6 text-center text-[12px] text-[#7C8496]">
                {selectedDetails.realms.length === 0
                  ? "No active realm listings in current snapshot."
                  : "No realms match that filter."}
              </div>
            {:else}
              {#each filteredDetailRealms as rm (rm.connected_realm_id)}
                {@const rp = formatGoldParts(rm.min_buyout)}
                {@const pct = Math.round(rm.diff_vs_median_pct)}
                <div
                  title={rm.realm_names.join(", ")}
                  class="grid grid-cols-[1fr_92px_68px_46px] gap-1.5 px-3.5 py-1.5 items-center text-[12px] hover:bg-[#161920]"
                >
                  <div class="truncate text-[#EDEFF5]">{rm.realm_name}</div>
                  <div class="text-right font-mono-code tabular-nums text-[#E5C158]">
                    {rp?.g}<span class="text-[#8E7835] text-[10px]">g</span>
                  </div>
                  <div
                    class="text-right font-mono-code tabular-nums text-[11px] {pct <= -5
                      ? 'text-[#34C77B]'
                      : pct >= 10
                        ? 'text-[#E5A93B]'
                        : 'text-[#8E95A5]'}"
                  >
                    {pct > 0 ? "+" + pct + "%" : pct + "%"}
                  </div>
                  <div class="text-right font-mono-code tabular-nums text-[11px] text-[#9AA2B2]">
                    {rm.quantity}
                  </div>
                </div>
              {/each}
            {/if}
          </div>
        {/if}
      </aside>
    {/if}
  </div>
</div>

<!-- Blizzard Battle.net API Setup Modal -->
{#if showApiModal}
  <div class="fixed inset-0 z-50 bg-black/70 backdrop-blur-xs flex items-center justify-center p-4">
    <div class="w-full max-w-[460px] rounded-xl bg-[#111318] border border-white/[0.1] shadow-2xl overflow-hidden">
      <div class="px-5 py-3.5 border-b border-white/[0.06] flex items-center justify-between">
        <h3 class="text-[14px] font-semibold text-[#EDEFF5]">Blizzard Battle.net Game Data API</h3>
        <button
          onclick={() => (showApiModal = false)}
          aria-label="Close modal"
          class="text-[#7C8496] hover:text-[#EDEFF5]"
        >
          <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
            <path d="M18 6 6 18M6 6l12 12" />
          </svg>
        </button>
      </div>

      <div class="p-5 space-y-4 text-[12px]">
        <div class="rounded-lg bg-[#0B0C0F] border border-white/[0.06] p-3.5 space-y-1.5 text-[#B4BAC8]">
          <div class="text-[#EDEFF5] font-medium">Free 1-Minute Setup (Direct Official Blizzard Data):</div>
          <ol class="list-decimal list-inside space-y-1 text-[11px] text-[#8E95A5]">
            <li>
              Open
              <button
                onclick={() => openExternalUrl("https://develop.battle.net/access/clients")}
                class="text-[#5B8DEF] hover:underline font-medium"
              >
                develop.battle.net/access/clients
              </button>
              and sign in with Battle.net.
            </li>
            <li>Click <span class="text-[#EDEFF5]">Create Client</span> (any name like "WTFVault", redirect URL <span class="font-mono-code">http://localhost</span>).</li>
            <li>Copy your <span class="text-[#EDEFF5]">Client ID</span> and <span class="text-[#EDEFF5]">Client Secret</span> below. Stored only in your local OS Credential Manager — never uploaded to cloud.</li>
          </ol>
        </div>

        {#if status?.blizzard_api.configured}
          <div class="flex items-center justify-between px-3 py-2 rounded-md bg-[#12261E] border border-[#34C77B]/30 text-[#34C77B]">
            <span class="font-mono-code text-[11px]">
              Connected ({status.blizzard_api.client_id_preview})
            </span>
            <button
              onclick={handleClearCredentials}
              class="text-[11px] text-[#F28B8B] hover:underline"
            >
              Disconnect
            </button>
          </div>
        {/if}

        <div class="space-y-2.5">
          <div class="space-y-1">
            <label for="blizz-client-id" class="text-[11px] text-[#8E95A5]">Client ID</label>
            <input
              id="blizz-client-id"
              type="text"
              bind:value={clientIdInput}
              placeholder="Paste Battle.net Client ID"
              class="w-full h-[34px] px-3 rounded-md bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[12px] text-[#EDEFF5] focus:outline-none focus:border-[#5B8DEF]"
            />
          </div>
          <div class="space-y-1">
            <label for="blizz-client-secret" class="text-[11px] text-[#8E95A5]">Client Secret</label>
            <input
              id="blizz-client-secret"
              type="password"
              bind:value={clientSecretInput}
              placeholder="Paste Battle.net Client Secret"
              class="w-full h-[34px] px-3 rounded-md bg-[#0B0C0F] border border-white/[0.08] font-mono-code text-[12px] text-[#EDEFF5] focus:outline-none focus:border-[#5B8DEF]"
            />
          </div>
        </div>

        {#if credsError}
          <div class="text-[11px] text-[#F28B8B] bg-[#2B1518] border border-[#E55353]/30 rounded px-3 py-2">
            {credsError}
          </div>
        {/if}

        <div class="flex items-center justify-end gap-2 pt-1">
          <button
            onclick={() => (showApiModal = false)}
            class="px-3 py-1.5 rounded-md bg-[#161920] border border-white/[0.08] text-[#B4BAC8] hover:text-[#EDEFF5]"
          >
            Cancel
          </button>
          <button
            onclick={handleSaveCredentials}
            disabled={savingCreds || !clientIdInput.trim() || !clientSecretInput.trim()}
            class="px-3.5 py-1.5 rounded-md bg-[#5B8DEF] text-white font-medium hover:bg-[#4A7CE0] disabled:opacity-40"
          >
            {savingCreds ? "Validating..." : "Verify & Save"}
          </button>
        </div>
      </div>
    </div>
  </div>
{/if}
