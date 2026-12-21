pub mod blizzard;
pub mod catalog;
pub mod search;
pub mod token;
pub mod types;

use crate::auction::blizzard::{
    clear_blizzard_credentials, get_blizzard_api_status, load_blizzard_credentials,
    load_cached_market, request_oauth_token, save_blizzard_credentials, sync_region_from_blizzard,
    CachedOAuthToken,
};
use crate::auction::catalog::{ensure_catalog, load_cached_catalog};
use crate::auction::search::{build_item_summary, search_catalog, synthesize_market_fallback_item};
use crate::auction::token::fetch_live_wow_token;
use crate::auction::types::{
    default_midnight_categories, AuctionCatalog, AuctionRegion, AuctionSearchQuery,
    AuctionSearchResponse, AuctionStatus, AuctionSyncProgress, BlizzardApiStatus,
    ItemAuctionDetails, RegionMarketIndex, WowTokenPrices,
};
use crate::error::{Result, VaultError};
use chrono::{Timelike, Utc};
use reqwest::Client;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};

pub struct AuctionEngine {
    data_dir: PathBuf,
    client: Client,
    catalog: RwLock<Option<AuctionCatalog>>,
    eu_market: RwLock<Option<RegionMarketIndex>>,
    us_market: RwLock<Option<RegionMarketIndex>>,
    token_cache: RwLock<Option<WowTokenPrices>>,
    oauth_cache: Mutex<Option<CachedOAuthToken>>,
    syncing: AtomicBool,
}

impl AuctionEngine {
    pub fn new(data_dir: PathBuf) -> Self {
        let client = Client::builder()
            .gzip(true)
            .user_agent(concat!("WTFVault/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_else(|_| Client::new());

        // Eagerly load lightweight disk caches if present (non-blocking, fast zstd decode)
        let cached_catalog = load_cached_catalog(&data_dir);
        let cached_eu = load_cached_market(&data_dir, AuctionRegion::Eu);
        let cached_us = load_cached_market(&data_dir, AuctionRegion::Us);

        Self {
            data_dir,
            client,
            catalog: RwLock::new(cached_catalog),
            eu_market: RwLock::new(cached_eu),
            us_market: RwLock::new(cached_us),
            token_cache: RwLock::new(None),
            oauth_cache: Mutex::new(None),
            syncing: AtomicBool::new(false),
        }
    }

    pub fn next_refresh_hint_minutes(region: AuctionRegion) -> u32 {
        let target_min = region.snapshot_minute();
        let now_min = Utc::now().minute();
        if now_min < target_min {
            target_min - now_min
        } else {
            60 - now_min + target_min
        }
    }

    pub async fn get_live_wow_token(&self, force: bool) -> Option<WowTokenPrices> {
        let now = Utc::now().timestamp();
        if !force {
            if let Some(cached) = self.token_cache.read().await.as_ref() {
                if now - cached.fetched_at_unix < 300 {
                    return Some(cached.clone());
                }
            }
        }
        match fetch_live_wow_token(&self.client).await {
            Ok(prices) => {
                *self.token_cache.write().await = Some(prices.clone());
                Some(prices)
            }
            Err(_) => self.token_cache.read().await.clone(),
        }
    }

    pub async fn ensure_catalog_loaded(&self, force: bool) -> Result<()> {
        if !force && self.catalog.read().await.is_some() {
            return Ok(());
        }
        let cat = ensure_catalog(&self.client, &self.data_dir, force).await?;
        *self.catalog.write().await = Some(cat);
        Ok(())
    }

    pub async fn get_status(&self, region: AuctionRegion) -> AuctionStatus {
        let wow_token = self.get_live_wow_token(false).await;
        let cat_guard = self.catalog.read().await;
        let eu_guard = self.eu_market.read().await;
        let us_guard = self.us_market.read().await;

        let (catalog_loaded, catalog_build, catalog_item_count, catalog_pet_count, categories) =
            if let Some(c) = cat_guard.as_ref() {
                (
                    true,
                    Some(c.build.clone()),
                    c.items.len(),
                    c.pet_count(),
                    c.categories.clone(),
                )
            } else {
                (false, None, 0, 0, default_midnight_categories())
            };

        AuctionStatus {
            region,
            blizzard_api: get_blizzard_api_status(),
            catalog_loaded,
            catalog_build,
            catalog_item_count,
            catalog_pet_count,
            categories,
            eu_snapshot_unix: eu_guard.as_ref().map(|m| m.snapshot_unix),
            eu_realm_count: eu_guard.as_ref().map(|m| m.synced_realm_count).unwrap_or(0),
            eu_indexed_items: eu_guard.as_ref().map(|m| m.items.len()).unwrap_or(0),
            us_snapshot_unix: us_guard.as_ref().map(|m| m.snapshot_unix),
            us_realm_count: us_guard.as_ref().map(|m| m.synced_realm_count).unwrap_or(0),
            us_indexed_items: us_guard.as_ref().map(|m| m.items.len()).unwrap_or(0),
            syncing: self.syncing.load(Ordering::Relaxed),
            next_refresh_hint_minutes: Self::next_refresh_hint_minutes(region),
            wow_token,
        }
    }

    pub async fn save_credentials(
        &self,
        client_id: &str,
        client_secret: &str,
    ) -> Result<BlizzardApiStatus> {
        let token = request_oauth_token(&self.client, client_id, client_secret).await?;
        save_blizzard_credentials(client_id, client_secret)?;
        *self.oauth_cache.lock().await = Some(token);
        Ok(get_blizzard_api_status())
    }

    pub async fn clear_credentials(&self) -> Result<BlizzardApiStatus> {
        clear_blizzard_credentials()?;
        *self.oauth_cache.lock().await = None;
        Ok(get_blizzard_api_status())
    }

    async fn get_valid_oauth_token(&self) -> Result<String> {
        let now = Utc::now().timestamp();
        {
            let guard = self.oauth_cache.lock().await;
            if let Some(tok) = guard.as_ref() {
                if tok.expires_at_unix > now {
                    return Ok(tok.access_token.clone());
                }
            }
        }
        let creds = load_blizzard_credentials().ok_or_else(|| {
            VaultError::Auction(
                "Blizzard API credentials are not configured. Enter your free Battle.net Client ID and Client Secret first.".into(),
            )
        })?;
        let tok = request_oauth_token(&self.client, &creds.client_id, &creds.client_secret).await?;
        let access = tok.access_token.clone();
        *self.oauth_cache.lock().await = Some(tok);
        Ok(access)
    }

    pub async fn sync_region<F>(
        &self,
        region: AuctionRegion,
        force: bool,
        on_progress: Arc<F>,
    ) -> Result<AuctionStatus>
    where
        F: Fn(AuctionSyncProgress) + Send + Sync + 'static,
    {
        if self
            .syncing
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(VaultError::Auction(
                "An Auction House sync is already in progress.".into(),
            ));
        }

        let result = self.sync_region_inner(region, force, on_progress.clone()).await;
        self.syncing.store(false, Ordering::SeqCst);

        if let Err(ref e) = result {
            on_progress(AuctionSyncProgress {
                region,
                phase: "error".into(),
                done: 0,
                total: 1,
                percent: 0.0,
                message: e.to_string(),
            });
        }

        result
    }

    async fn sync_region_inner<F>(
        &self,
        region: AuctionRegion,
        force: bool,
        on_progress: Arc<F>,
    ) -> Result<AuctionStatus>
    where
        F: Fn(AuctionSyncProgress) + Send + Sync + 'static,
    {
        // Always refresh WoW Token in background
        let _ = self.get_live_wow_token(true).await;

        // 1. Ensure Midnight catalog is loaded
        if self.catalog.read().await.is_none() || force {
            on_progress(AuctionSyncProgress {
                region,
                phase: "catalog".into(),
                done: 0,
                total: 1,
                percent: 2.0,
                message: "Downloading Midnight item & Battle Pet catalog from Wago DB2...".into(),
            });
            self.ensure_catalog_loaded(false).await?;
        }

        // 2. If Blizzard API credentials are configured, sync full region market
        if load_blizzard_credentials().is_some() {
            on_progress(AuctionSyncProgress {
                region,
                phase: "auth".into(),
                done: 0,
                total: 1,
                percent: 4.0,
                message: "Authenticating with Blizzard Battle.net Game Data API...".into(),
            });
            let access_token = self.get_valid_oauth_token().await?;

            let prev_snapshot = match region {
                AuctionRegion::Eu => self.eu_market.read().await.clone(),
                AuctionRegion::Us => self.us_market.read().await.clone(),
            };

            let updated = sync_region_from_blizzard(
                &self.client,
                &self.data_dir,
                region,
                &access_token,
                prev_snapshot.as_ref(),
                force,
                on_progress,
            )
            .await?;

            match region {
                AuctionRegion::Eu => *self.eu_market.write().await = Some(updated),
                AuctionRegion::Us => *self.us_market.write().await = Some(updated),
            }
        } else {
            on_progress(AuctionSyncProgress {
                region,
                phase: "done".into(),
                done: 1,
                total: 1,
                percent: 100.0,
                message: "Midnight item catalog & WoW Token loaded. Add free Blizzard API keys to sync live realm prices.".into(),
            });
        }

        Ok(self.get_status(region).await)
    }

    pub async fn search(
        &self,
        query: &AuctionSearchQuery,
        favorites: &HashSet<String>,
    ) -> Result<AuctionSearchResponse> {
        if self.catalog.read().await.is_none() {
            self.ensure_catalog_loaded(false).await?;
        }
        let cat_guard = self.catalog.read().await;
        let catalog = cat_guard
            .as_ref()
            .ok_or_else(|| VaultError::Auction("Auction catalog is not loaded yet.".into()))?;

        let market_guard = match query.region {
            AuctionRegion::Eu => self.eu_market.read().await,
            AuctionRegion::Us => self.us_market.read().await,
        };

        Ok(search_catalog(
            catalog,
            market_guard.as_ref(),
            favorites,
            query,
        ))
    }

    pub async fn get_item_details(
        &self,
        region: AuctionRegion,
        key: &str,
        favorites: &HashSet<String>,
    ) -> Result<ItemAuctionDetails> {
        if self.catalog.read().await.is_none() {
            self.ensure_catalog_loaded(false).await?;
        }
        let cat_guard = self.catalog.read().await;
        let catalog = cat_guard
            .as_ref()
            .ok_or_else(|| VaultError::Auction("Auction catalog is not loaded yet.".into()))?;
        let market_guard = match region {
            AuctionRegion::Eu => self.eu_market.read().await,
            AuctionRegion::Us => self.us_market.read().await,
        };
        let market_entry = market_guard.as_ref().and_then(|m| m.items.get(key));
        let fallback_item;
        let item = if let Some(found) = catalog.get(key) {
            found
        } else if let Some(m) = market_entry {
            fallback_item = synthesize_market_fallback_item(key, m);
            &fallback_item
        } else {
            return Err(VaultError::Auction(format!("Item {key} not found in catalog")));
        };
        let summary = build_item_summary(item, market_entry, favorites);

        let (realms, commodity_tiers) = match market_entry {
            Some(m) => (m.realms.clone(), m.commodity_tiers.clone()),
            None => (Vec::new(), Vec::new()),
        };

        let wowhead_url = if let Some(species) = item.pet_species_id {
            format!("https://www.wowhead.com/battle-pet/{species}")
        } else {
            format!("https://www.wowhead.com/item={}", item.item_id)
        };

        Ok(ItemAuctionDetails {
            summary,
            region,
            snapshot_unix: market_guard.as_ref().map(|m| m.snapshot_unix),
            realms,
            commodity_tiers,
            wowhead_url,
        })
    }
}
