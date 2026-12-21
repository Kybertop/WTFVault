use crate::auction::catalog::auction_cache_dir;
use crate::auction::types::{
    AuctionRegion, AuctionSyncProgress, BlizzardApiStatus, ItemMarketEntry, PriceDepthTier,
    RealmPriceEntry, RegionMarketIndex,
};
use crate::error::{Result, VaultError};
use chrono::Utc;
use reqwest::{header, Client, RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;

const KEYRING_SERVICE: &str = "wtfvault-blizzard-api";
const KEYRING_ACCOUNT: &str = "client_credentials";
const OAUTH_TOKEN_URL: &str = "https://oauth.battle.net/token";
const USER_AGENT: &str = concat!("WTFVault/", env!("CARGO_PKG_VERSION"));
const MAX_BLIZZARD_RETRIES: usize = 5;
const BACKOFF_MS: [u64; 5] = [1500, 3000, 6000, 12000, 20000];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlizzardCredentials {
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Debug, Clone)]
pub struct CachedOAuthToken {
    pub access_token: String,
    pub expires_at_unix: i64,
}

pub fn load_blizzard_credentials() -> Option<BlizzardCredentials> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT).ok()?;
    let raw = entry.get_password().ok()?;
    let creds: BlizzardCredentials = serde_json::from_str(&raw).ok()?;
    if creds.client_id.trim().is_empty() || creds.client_secret.trim().is_empty() {
        return None;
    }
    Some(creds)
}

pub fn save_blizzard_credentials(client_id: &str, client_secret: &str) -> Result<()> {
    let cid = client_id.trim();
    let csec = client_secret.trim();
    if cid.is_empty() || csec.is_empty() {
        return Err(VaultError::Auction(
            "Both Blizzard Client ID and Client Secret are required".into(),
        ));
    }
    let payload = serde_json::to_string(&BlizzardCredentials {
        client_id: cid.to_string(),
        client_secret: csec.to_string(),
    })?;
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
        .map_err(|e| VaultError::Auction(format!("Failed to access OS credential manager: {e}")))?;
    entry
        .set_password(&payload)
        .map_err(|e| VaultError::Auction(format!("Failed to store Blizzard API credentials: {e}")))?;
    Ok(())
}

pub fn clear_blizzard_credentials() -> Result<()> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
        .map_err(|e| VaultError::Auction(format!("Failed to access OS credential manager: {e}")))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(VaultError::Auction(format!(
            "Failed to clear Blizzard API credentials: {e}"
        ))),
    }
}

pub fn mask_client_id(client_id: &str) -> String {
    let chars: Vec<char> = client_id.chars().collect();
    if chars.len() <= 8 {
        return "****".into();
    }
    let head: String = chars.iter().take(4).collect();
    let tail: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{head}...{tail}")
}

pub fn get_blizzard_api_status() -> BlizzardApiStatus {
    match load_blizzard_credentials() {
        Some(c) => BlizzardApiStatus {
            configured: true,
            client_id_preview: Some(mask_client_id(&c.client_id)),
        },
        None => BlizzardApiStatus {
            configured: false,
            client_id_preview: None,
        },
    }
}

/// Computes the retry delay in milliseconds from an optional `Retry-After` header
/// (integer seconds, clamped to 1..=30s) or exponential backoff `[1.5s, 3s, 6s, 12s, 20s]`.
pub fn retry_delay_ms(retry_after_header: Option<&str>, attempt: usize) -> u64 {
    if let Some(raw) = retry_after_header {
        if let Ok(secs) = raw.trim().parse::<u64>() {
            return secs.clamp(1, 30) * 1000;
        }
    }
    BACKOFF_MS[attempt.min(BACKOFF_MS.len() - 1)]
}

fn is_retryable_status(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::TOO_MANY_REQUESTS
            | StatusCode::BAD_GATEWAY
            | StatusCode::SERVICE_UNAVAILABLE
            | StatusCode::GATEWAY_TIMEOUT
    )
}

/// Sends a Blizzard HTTP request with automatic retry + backoff on HTTP 429 / 502 / 503 / 504.
pub async fn send_with_retry<B, R>(
    mut build_req: B,
    on_retry: R,
) -> std::result::Result<Response, reqwest::Error>
where
    B: FnMut() -> RequestBuilder,
    R: Fn(u64, usize, StatusCode),
{
    let mut attempt = 0usize;
    loop {
        let resp = build_req().send().await?;
        let status = resp.status();
        if is_retryable_status(status) && attempt < MAX_BLIZZARD_RETRIES {
            let retry_after = resp
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok());
            let delay_ms = retry_delay_ms(retry_after, attempt);
            on_retry(delay_ms, attempt + 1, status);
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            attempt += 1;
            continue;
        }
        return Ok(resp);
    }
}

#[derive(Deserialize)]
struct OAuthTokenResponse {
    access_token: String,
    expires_in: i64,
}

/// Validates credentials against `https://oauth.battle.net/token` and returns an access token.
pub async fn request_oauth_token(
    client: &Client,
    client_id: &str,
    client_secret: &str,
) -> Result<CachedOAuthToken> {
    let cid = client_id.trim().to_string();
    let csec = client_secret.trim().to_string();
    let resp = send_with_retry(
        || {
            client
                .post(OAUTH_TOKEN_URL)
                .basic_auth(&cid, Some(&csec))
                .form(&[("grant_type", "client_credentials")])
                .header("User-Agent", USER_AGENT)
                .timeout(Duration::from_secs(15))
        },
        |_, _, _| {},
    )
    .await
    .map_err(|e| VaultError::Auction(format!("Battle.net OAuth request failed: {e}")))?;

    if !resp.status().is_success() {
        let code = resp.status();
        return Err(VaultError::Auction(format!(
            "Battle.net OAuth rejected credentials (HTTP {code}). Check your Client ID and Client Secret."
        )));
    }

    let parsed: OAuthTokenResponse = resp
        .json()
        .await
        .map_err(|e| VaultError::Auction(format!("Invalid Battle.net OAuth response: {e}")))?;

    let now = Utc::now().timestamp();
    Ok(CachedOAuthToken {
        access_token: parsed.access_token,
        expires_at_unix: now + parsed.expires_in.saturating_sub(120).max(60),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectedRealmDirectory {
    pub region: AuctionRegion,
    pub updated_unix: i64,
    pub realms: HashMap<u32, Vec<String>>,
}

#[derive(Deserialize)]
struct ConnectedRealmSearchResponse {
    #[serde(rename = "pageCount", default = "default_page_one")]
    page_count: u32,
    #[serde(default)]
    results: Vec<ConnectedRealmSearchResult>,
}

fn default_page_one() -> u32 {
    1
}

#[derive(Deserialize)]
struct ConnectedRealmSearchResult {
    data: ConnectedRealmDetailResponse,
}

#[derive(Deserialize)]
struct ConnectedRealmIndexResponse {
    connected_realms: Vec<HrefObj>,
}

#[derive(Deserialize)]
struct HrefObj {
    href: String,
}

#[derive(Deserialize)]
struct ConnectedRealmDetailResponse {
    id: u32,
    #[serde(default)]
    realms: Vec<RealmNameObj>,
}

#[derive(Deserialize)]
struct RealmNameObj {
    name: serde_json::Value,
}

fn extract_connected_realm_id(href: &str) -> Option<u32> {
    let before_q = href.split('?').next().unwrap_or(href);
    before_q.rsplit('/').next()?.parse::<u32>().ok()
}

fn extract_localized_name(v: &serde_json::Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        return Some(s.to_string());
    }
    if let Some(obj) = v.as_object() {
        for key in ["en_US", "en_GB"] {
            if let Some(s) = obj.get(key).and_then(|x| x.as_str()) {
                return Some(s.to_string());
            }
        }
        if let Some(s) = obj.values().find_map(|x| x.as_str()) {
            return Some(s.to_string());
        }
    }
    None
}

/// Parses one page of Blizzard's `/data/wow/search/connected-realm` response.
pub fn parse_connected_realm_search_page(json: &str) -> Result<(u32, HashMap<u32, Vec<String>>)> {
    let parsed: ConnectedRealmSearchResponse = serde_json::from_str(json)
        .map_err(|e| VaultError::Auction(format!("Invalid connected-realm search JSON: {e}")))?;
    let mut realms = HashMap::with_capacity(parsed.results.len());
    for entry in parsed.results {
        let mut names: Vec<String> = entry
            .data
            .realms
            .iter()
            .filter_map(|rm| extract_localized_name(&rm.name))
            .collect();
        names.sort();
        names.dedup();
        if names.is_empty() {
            names.push(format!("Realm #{}", entry.data.id));
        }
        realms.insert(entry.data.id, names);
    }
    Ok((parsed.page_count.max(1), realms))
}

pub fn format_connected_realm_label(names: &[String], id: u32) -> String {
    if names.is_empty() {
        return format!("Realm #{id}");
    }
    if names.len() == 1 {
        return names[0].clone();
    }
    if names.len() == 2 {
        return format!("{} / {}", names[0], names[1]);
    }
    format!("{} (+{})", names[0], names.len() - 1)
}

fn load_cached_realm_directory(data_dir: &Path, region: AuctionRegion) -> Option<ConnectedRealmDirectory> {
    let path = auction_cache_dir(data_dir).join(format!("realms_{}.json", region.as_str()));
    let raw = fs::read(&path).ok()?;
    let dir: ConnectedRealmDirectory = serde_json::from_slice(&raw).ok()?;
    let age = Utc::now().timestamp() - dir.updated_unix;
    if age < 7 * 86_400 && !dir.realms.is_empty() {
        Some(dir)
    } else {
        None
    }
}

fn save_cached_realm_directory(data_dir: &Path, dir: &ConnectedRealmDirectory) {
    let cache = auction_cache_dir(data_dir);
    if fs::create_dir_all(&cache).is_ok() {
        let path = cache.join(format!("realms_{}.json", dir.region.as_str()));
        if let Ok(bytes) = serde_json::to_vec(dir) {
            let _ = fs::write(path, bytes);
        }
    }
}

async fn discover_connected_realms_via_search<F>(
    client: &Client,
    region: AuctionRegion,
    token: &str,
    on_progress: &Arc<F>,
) -> Result<HashMap<u32, Vec<String>>>
where
    F: Fn(AuctionSyncProgress) + Send + Sync + 'static,
{
    let mut realms: HashMap<u32, Vec<String>> = HashMap::new();
    let mut page = 1u32;
    loop {
        let url = format!(
            "{}/data/wow/search/connected-realm?namespace={}&status.type=UP&_pageSize=100&_page={page}",
            region.blizzard_host(),
            region.namespace()
        );
        let prog_cb = on_progress.clone();
        let resp = send_with_retry(
            || {
                client
                    .get(&url)
                    .bearer_auth(token)
                    .header("User-Agent", USER_AGENT)
                    .timeout(Duration::from_secs(20))
            },
            move |delay_ms, attempt, status| {
                let secs = (delay_ms + 999) / 1000;
                prog_cb(AuctionSyncProgress {
                    region,
                    phase: "realms".into(),
                    done: 0,
                    total: 1,
                    percent: 12.0,
                    message: format!(
                        "Rate-limited by Blizzard ({}), retrying realm directory in {}s (attempt {}/{})...",
                        status.as_u16(),
                        secs,
                        attempt,
                        MAX_BLIZZARD_RETRIES
                    ),
                });
            },
        )
        .await
        .map_err(|e| VaultError::Auction(format!("Failed to search connected realms: {e}")))?;

        if !resp.status().is_success() {
            return Err(VaultError::Auction(format!(
                "Blizzard connected-realm search returned HTTP {}",
                resp.status()
            )));
        }

        let body = resp
            .text()
            .await
            .map_err(|e| VaultError::Auction(format!("Failed to read connected-realm search body: {e}")))?;
        let (page_count, page_realms) = parse_connected_realm_search_page(&body)?;
        realms.extend(page_realms);
        if page >= page_count || page >= 10 {
            break;
        }
        page += 1;
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    Ok(realms)
}

pub async fn ensure_connected_realms<F>(
    client: &Client,
    data_dir: &Path,
    region: AuctionRegion,
    token: &str,
    on_progress: &Arc<F>,
) -> Result<ConnectedRealmDirectory>
where
    F: Fn(AuctionSyncProgress) + Send + Sync + 'static,
{
    if let Some(cached) = load_cached_realm_directory(data_dir, region) {
        return Ok(cached);
    }

    // Primary fast path: 1-2 requests via Search API instead of ~92 individual realm calls
    if let Ok(search_realms) =
        discover_connected_realms_via_search(client, region, token, on_progress).await
    {
        if !search_realms.is_empty() {
            let dir = ConnectedRealmDirectory {
                region,
                updated_unix: Utc::now().timestamp(),
                realms: search_realms,
            };
            save_cached_realm_directory(data_dir, &dir);
            return Ok(dir);
        }
    }

    // Polite fallback if Search API returns empty: index + throttled per-realm lookup
    let index_url = format!(
        "{}/data/wow/connected-realm/index?namespace={}&locale=en_US",
        region.blizzard_host(),
        region.namespace()
    );
    let resp = send_with_retry(
        || {
            client
                .get(&index_url)
                .bearer_auth(token)
                .header("User-Agent", USER_AGENT)
                .timeout(Duration::from_secs(20))
        },
        |_, _, _| {},
    )
    .await
    .map_err(|e| VaultError::Auction(format!("Failed to list connected realms: {e}")))?;

    if !resp.status().is_success() {
        return Err(VaultError::Auction(format!(
            "Blizzard connected-realm index returned HTTP {}",
            resp.status()
        )));
    }

    let index: ConnectedRealmIndexResponse = resp
        .json()
        .await
        .map_err(|e| VaultError::Auction(format!("Invalid connected-realm index JSON: {e}")))?;

    let ids: Vec<u32> = index
        .connected_realms
        .iter()
        .filter_map(|h| extract_connected_realm_id(&h.href))
        .collect();

    let sem = Arc::new(Semaphore::new(3));
    let mut handles = Vec::with_capacity(ids.len());
    for (idx, id) in ids.into_iter().enumerate() {
        let sem_c = sem.clone();
        let client_c = client.clone();
        let token_c = token.to_string();
        let url = format!(
            "{}/data/wow/connected-realm/{id}?namespace={}&locale=en_US",
            region.blizzard_host(),
            region.namespace()
        );
        handles.push(tokio::spawn(async move {
            let _permit = sem_c.acquire().await.ok()?;
            if idx > 0 {
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
            let r = send_with_retry(
                || {
                    client_c
                        .get(&url)
                        .bearer_auth(&token_c)
                        .header("User-Agent", USER_AGENT)
                        .timeout(Duration::from_secs(15))
                },
                |_, _, _| {},
            )
            .await
            .ok()?;
            if !r.status().is_success() {
                return Some((id, vec![format!("Realm #{id}")]));
            }
            let detail: ConnectedRealmDetailResponse = r.json().await.ok()?;
            let mut names: Vec<String> = detail
                .realms
                .iter()
                .filter_map(|rm| extract_localized_name(&rm.name))
                .collect();
            names.sort();
            names.dedup();
            Some((detail.id, names))
        }));
    }

    let mut realms = HashMap::new();
    for h in handles {
        if let Ok(Some((id, names))) = h.await {
            realms.insert(id, names);
        }
    }

    let dir = ConnectedRealmDirectory {
        region,
        updated_unix: Utc::now().timestamp(),
        realms,
    };
    save_cached_realm_directory(data_dir, &dir);
    Ok(dir)
}

#[derive(Deserialize)]
pub struct BlizzardCommoditiesPayload {
    #[serde(default)]
    pub auctions: Vec<BlizzardCommodityAuction>,
}

#[derive(Deserialize)]
pub struct BlizzardCommodityAuction {
    pub item: BlizzardAuctionItemRef,
    pub quantity: u32,
    pub unit_price: u64,
}

#[derive(Deserialize)]
pub struct BlizzardRealmAuctionsPayload {
    #[serde(default)]
    pub auctions: Vec<BlizzardRealmAuction>,
}

#[derive(Deserialize)]
pub struct BlizzardRealmAuction {
    pub item: BlizzardAuctionItemRef,
    #[serde(default)]
    pub buyout: Option<u64>,
    #[serde(default)]
    pub unit_price: Option<u64>,
    #[serde(default)]
    pub bid: Option<u64>,
    #[serde(default = "default_qty_one")]
    pub quantity: u32,
}

fn default_qty_one() -> u32 {
    1
}

#[derive(Deserialize)]
pub struct BlizzardAuctionItemRef {
    pub id: u32,
    #[serde(default)]
    pub pet_species_id: Option<u32>,
}

pub fn auction_item_key(item: &BlizzardAuctionItemRef) -> String {
    if item.id == 82800 {
        if let Some(species) = item.pet_species_id {
            return format!("pet:{species}");
        }
    }
    format!("item:{}", item.id)
}

/// Aggregates a region-wide commodities payload into compact per-item entries with top-15 price depth tiers.
pub fn aggregate_commodities(payload: &BlizzardCommoditiesPayload) -> HashMap<String, ItemMarketEntry> {
    let mut by_item: HashMap<u32, BTreeMap<u64, u32>> = HashMap::new();
    for a in &payload.auctions {
        if a.unit_price == 0 || a.quantity == 0 {
            continue;
        }
        let tiers = by_item.entry(a.item.id).or_default();
        let entry = tiers.entry(a.unit_price).or_insert(0);
        *entry = entry.saturating_add(a.quantity);
    }

    let mut out = HashMap::with_capacity(by_item.len());
    for (item_id, tiers) in by_item {
        let Some((&min_buyout, _)) = tiers.iter().next() else {
            continue;
        };
        let total_quantity: u64 = tiers.values().map(|&q| q as u64).sum();
        // Weighted median unit price
        let half = total_quantity.div_ceil(2);
        let mut acc: u64 = 0;
        let mut median_buyout = min_buyout;
        for (&price, &qty) in &tiers {
            acc += qty as u64;
            if acc >= half {
                median_buyout = price;
                break;
            }
        }
        let commodity_tiers: Vec<PriceDepthTier> = tiers
            .into_iter()
            .take(15)
            .map(|(unit_price, quantity)| PriceDepthTier {
                unit_price,
                quantity,
            })
            .collect();

        out.insert(
            format!("item:{item_id}"),
            ItemMarketEntry {
                is_commodity: true,
                min_buyout,
                max_realm_min_buyout: min_buyout,
                median_buyout,
                total_quantity,
                realm_count: 1,
                cheapest_realm_id: 0,
                cheapest_realm_name: "Region-Wide".into(),
                priciest_realm_id: 0,
                priciest_realm_name: "Region-Wide".into(),
                realms: Vec::new(),
                commodity_tiers,
            },
        );
    }
    out
}

#[derive(Debug, Clone)]
pub struct SingleRealmItemAgg {
    pub min_buyout: u64,
    pub quantity: u32,
    pub auction_count: u32,
}

/// Folds a single connected realm's auctions into compact per-item aggregates.
pub fn aggregate_single_realm(
    payload: &BlizzardRealmAuctionsPayload,
) -> HashMap<String, SingleRealmItemAgg> {
    let mut map: HashMap<String, SingleRealmItemAgg> = HashMap::new();
    for a in &payload.auctions {
        let price = a
            .buyout
            .filter(|&p| p > 0)
            .or_else(|| a.unit_price.filter(|&p| p > 0))
            .or_else(|| a.bid.filter(|&p| p > 0));
        let Some(p) = price else { continue };
        let key = auction_item_key(&a.item);
        let entry = map.entry(key).or_insert(SingleRealmItemAgg {
            min_buyout: p,
            quantity: 0,
            auction_count: 0,
        });
        if p < entry.min_buyout {
            entry.min_buyout = p;
        }
        entry.quantity = entry.quantity.saturating_add(a.quantity.max(1));
        entry.auction_count = entry.auction_count.saturating_add(1);
    }
    map
}

/// Combines per-realm aggregates across all connected realms into cross-realm ItemMarketEntry records.
pub fn combine_realm_aggregates(
    realm_maps: Vec<(u32, Vec<String>, i64, HashMap<String, SingleRealmItemAgg>)>,
) -> HashMap<String, ItemMarketEntry> {
    let mut per_item_realms: HashMap<String, Vec<RealmPriceEntry>> = HashMap::new();

    for (realm_id, realm_names, modified_unix, agg_map) in realm_maps {
        let label = format_connected_realm_label(&realm_names, realm_id);
        for (key, agg) in agg_map {
            per_item_realms.entry(key).or_default().push(RealmPriceEntry {
                connected_realm_id: realm_id,
                realm_name: label.clone(),
                realm_names: realm_names.clone(),
                min_buyout: agg.min_buyout,
                quantity: agg.quantity,
                auction_count: agg.auction_count,
                diff_vs_median_pct: 0.0,
                last_modified_unix: modified_unix,
            });
        }
    }

    let mut out = HashMap::with_capacity(per_item_realms.len());
    for (key, mut realms) in per_item_realms {
        realms.sort_by(|a, b| {
            a.min_buyout
                .cmp(&b.min_buyout)
                .then_with(|| a.realm_name.cmp(&b.realm_name))
        });
        let min_buyout = realms.first().map(|r| r.min_buyout).unwrap_or(0);
        let max_realm_min_buyout = realms.last().map(|r| r.min_buyout).unwrap_or(0);
        let median_buyout = if realms.is_empty() {
            0
        } else {
            let mid = realms.len() / 2;
            if realms.len() % 2 == 1 {
                realms[mid].min_buyout
            } else {
                (realms[mid - 1].min_buyout + realms[mid].min_buyout) / 2
            }
        };

        for r in &mut realms {
            if median_buyout > 0 {
                let diff = r.min_buyout as f64 - median_buyout as f64;
                r.diff_vs_median_pct = ((diff / median_buyout as f64) * 100.0) as f32;
            }
        }

        let total_quantity: u64 = realms.iter().map(|r| r.quantity as u64).sum();
        let realm_count = realms.len() as u32;
        let (cheapest_realm_id, cheapest_realm_name) = realms
            .first()
            .map(|r| (r.connected_realm_id, r.realm_name.clone()))
            .unwrap_or((0, String::new()));
        let (priciest_realm_id, priciest_realm_name) = realms
            .last()
            .map(|r| (r.connected_realm_id, r.realm_name.clone()))
            .unwrap_or((0, String::new()));

        out.insert(
            key,
            ItemMarketEntry {
                is_commodity: false,
                min_buyout,
                max_realm_min_buyout,
                median_buyout,
                total_quantity,
                realm_count,
                cheapest_realm_id,
                cheapest_realm_name,
                priciest_realm_id,
                priciest_realm_name,
                realms,
                commodity_tiers: Vec::new(),
            },
        );
    }
    out
}

pub fn load_cached_market(data_dir: &Path, region: AuctionRegion) -> Option<RegionMarketIndex> {
    let path = auction_cache_dir(data_dir).join(format!("market_{}.json.zst", region.as_str()));
    let compressed = fs::read(&path).ok()?;
    let raw = zstd::decode_all(&compressed[..]).ok()?;
    serde_json::from_slice(&raw).ok()
}

pub fn save_cached_market(data_dir: &Path, index: &RegionMarketIndex) -> Result<()> {
    let dir = auction_cache_dir(data_dir);
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("market_{}.json.zst", index.region.as_str()));
    let json = serde_json::to_vec(index)?;
    let compressed = zstd::encode_all(&json[..], 3)
        .map_err(|e| VaultError::Auction(format!("Failed to compress market snapshot: {e}")))?;
    let tmp = dir.join(format!("market_{}.json.zst.tmp", index.region.as_str()));
    fs::write(&tmp, compressed)?;
    fs::rename(&tmp, &path)?;
    Ok(())
}

/// Performs a full polite Blizzard AH sync for a region (commodities first, then all connected realms).
pub async fn sync_region_from_blizzard<F>(
    client: &Client,
    data_dir: &Path,
    region: AuctionRegion,
    token: &str,
    previous: Option<&RegionMarketIndex>,
    force: bool,
    on_progress: Arc<F>,
) -> Result<RegionMarketIndex>
where
    F: Fn(AuctionSyncProgress) + Send + Sync + 'static,
{
    // 1. Fetch region-wide commodities FIRST (single request, before any realm scanning)
    on_progress(AuctionSyncProgress {
        region,
        phase: "commodities".into(),
        done: 0,
        total: 1,
        percent: 6.0,
        message: format!(
            "Downloading {} region-wide commodities...",
            region.as_str().to_uppercase()
        ),
    });

    let comm_url = format!(
        "{}/data/wow/auctions/commodities?namespace={}",
        region.blizzard_host(),
        region.namespace()
    );
    let prev_comm_lm = if force {
        None
    } else {
        previous.and_then(|p| p.commodities_last_modified.clone())
    };

    let mut commodities_last_modified = previous.and_then(|p| p.commodities_last_modified.clone());
    let mut merged_items: HashMap<String, ItemMarketEntry> = HashMap::new();

    let comm_prog_cb = on_progress.clone();
    let comm_resp = send_with_retry(
        || {
            let mut req = client
                .get(&comm_url)
                .bearer_auth(token)
                .header("User-Agent", USER_AGENT)
                .timeout(Duration::from_secs(60));
            if let Some(lm) = prev_comm_lm.as_deref() {
                req = req.header(header::IF_MODIFIED_SINCE, lm);
            }
            req
        },
        move |delay_ms, attempt, status| {
            let secs = (delay_ms + 999) / 1000;
            comm_prog_cb(AuctionSyncProgress {
                region,
                phase: "commodities".into(),
                done: 0,
                total: 1,
                percent: 8.0,
                message: format!(
                    "Rate-limited by Blizzard ({}), retrying commodities in {}s (attempt {}/{})...",
                    status.as_u16(),
                    secs,
                    attempt,
                    MAX_BLIZZARD_RETRIES
                ),
            });
        },
    )
    .await
    .map_err(|e| VaultError::Auction(format!("Failed to fetch commodities: {e}")))?;

    if comm_resp.status() == StatusCode::NOT_MODIFIED {
        if let Some(prev) = previous {
            for (k, v) in &prev.items {
                if v.is_commodity {
                    merged_items.insert(k.clone(), v.clone());
                }
            }
        }
    } else if comm_resp.status().is_success() {
        if let Some(lm) = comm_resp
            .headers()
            .get(header::LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
        {
            commodities_last_modified = Some(lm.to_string());
        }
        let payload: BlizzardCommoditiesPayload = comm_resp
            .json()
            .await
            .map_err(|e| VaultError::Auction(format!("Failed to parse commodities JSON: {e}")))?;
        merged_items.extend(aggregate_commodities(&payload));
    } else {
        return Err(VaultError::Auction(format!(
            "Blizzard commodities API returned HTTP {}",
            comm_resp.status()
        )));
    }

    // 2. Load connected realms directory (cached or 1-2 requests via Search API)
    on_progress(AuctionSyncProgress {
        region,
        phase: "realms".into(),
        done: 0,
        total: 1,
        percent: 12.0,
        message: format!(
            "Loading {} connected realms directory...",
            region.as_str().to_uppercase()
        ),
    });

    let realm_dir = ensure_connected_realms(client, data_dir, region, token, &on_progress).await?;
    let mut realm_ids: Vec<u32> = realm_dir.realms.keys().copied().collect();
    realm_ids.sort_unstable();
    let total_steps = (realm_ids.len() as u32).saturating_add(1);

    // 3. Fetch all connected realms with polite concurrency (4-way semaphore + 120ms pacing + retry)
    let sem = Arc::new(Semaphore::new(4));
    let completed = Arc::new(AtomicU32::new(1));
    let skipped = Arc::new(AtomicU32::new(0));
    let now_unix = Utc::now().timestamp();

    // Pre-index previous per-realm entries for 304 Not Modified reuse
    let mut prev_by_realm: HashMap<u32, HashMap<String, SingleRealmItemAgg>> = HashMap::new();
    let prev_realm_lm: HashMap<u32, String> = previous
        .map(|p| p.realm_last_modified.clone())
        .unwrap_or_default();
    if !force {
        if let Some(prev) = previous {
            for (key, entry) in &prev.items {
                if entry.is_commodity {
                    continue;
                }
                for r in &entry.realms {
                    prev_by_realm.entry(r.connected_realm_id).or_default().insert(
                        key.clone(),
                        SingleRealmItemAgg {
                            min_buyout: r.min_buyout,
                            quantity: r.quantity,
                            auction_count: r.auction_count,
                        },
                    );
                }
            }
        }
    }
    let prev_by_realm = Arc::new(prev_by_realm);
    let prev_realm_lm = Arc::new(prev_realm_lm);

    let mut handles = Vec::with_capacity(realm_ids.len());
    for (idx, rid) in realm_ids.into_iter().enumerate() {
        let sem_c = sem.clone();
        let client_c = client.clone();
        let token_c = token.to_string();
        let names = realm_dir.realms.get(&rid).cloned().unwrap_or_default();
        let prev_lm = if force {
            None
        } else {
            prev_realm_lm.get(&rid).cloned()
        };
        let prev_map = prev_by_realm.clone();
        let done_ctr = completed.clone();
        let skip_ctr = skipped.clone();
        let prog_cb = on_progress.clone();
        let url = format!(
            "{}/data/wow/connected-realm/{rid}/auctions?namespace={}",
            region.blizzard_host(),
            region.namespace()
        );

        handles.push(tokio::spawn(async move {
            let _permit = sem_c.acquire().await.ok()?;
            if idx > 0 {
                tokio::time::sleep(Duration::from_millis(120)).await;
            }

            let retry_prog_cb = prog_cb.clone();
            let done_snap = done_ctr.clone();
            let res = match send_with_retry(
                || {
                    let mut req = client_c
                        .get(&url)
                        .bearer_auth(&token_c)
                        .header("User-Agent", USER_AGENT)
                        .timeout(Duration::from_secs(45));
                    if let Some(lm) = prev_lm.as_deref() {
                        req = req.header(header::IF_MODIFIED_SINCE, lm);
                    }
                    req
                },
                move |delay_ms, attempt, status| {
                    let secs = (delay_ms + 999) / 1000;
                    let cur_d = done_snap.load(Ordering::Relaxed);
                    let pct = 14.0 + (cur_d as f32 / total_steps.max(1) as f32) * 78.0;
                    retry_prog_cb(AuctionSyncProgress {
                        region,
                        phase: "scanning".into(),
                        done: cur_d,
                        total: total_steps,
                        percent: pct.min(92.0),
                        message: format!(
                            "Rate-limited by Blizzard ({}), retrying in {}s (attempt {}/{})...",
                            status.as_u16(),
                            secs,
                            attempt,
                            MAX_BLIZZARD_RETRIES
                        ),
                    });
                },
            )
            .await
            {
                Ok(r) => {
                    if r.status() == StatusCode::NOT_MODIFIED {
                        let reused = prev_map.get(&rid).cloned().unwrap_or_default();
                        Some((rid, names, prev_lm, now_unix, reused))
                    } else if r.status().is_success() {
                        let new_lm = r
                            .headers()
                            .get(header::LAST_MODIFIED)
                            .and_then(|v| v.to_str().ok())
                            .map(|s| s.to_string())
                            .or(prev_lm);
                        match r.json::<BlizzardRealmAuctionsPayload>().await {
                            Ok(payload) => {
                                let agg = aggregate_single_realm(&payload);
                                Some((rid, names, new_lm, now_unix, agg))
                            }
                            Err(_) => {
                                skip_ctr.fetch_add(1, Ordering::Relaxed);
                                None
                            }
                        }
                    } else {
                        skip_ctr.fetch_add(1, Ordering::Relaxed);
                        None
                    }
                }
                Err(_) => {
                    skip_ctr.fetch_add(1, Ordering::Relaxed);
                    None
                }
            };

            let d = done_ctr.fetch_add(1, Ordering::Relaxed) + 1;
            let pct = 14.0 + (d as f32 / total_steps.max(1) as f32) * 78.0;
            prog_cb(AuctionSyncProgress {
                region,
                phase: "scanning".into(),
                done: d,
                total: total_steps,
                percent: pct.min(92.0),
                message: format!(
                    "Scanning {} realms ({}/{})...",
                    region.as_str().to_uppercase(),
                    d.saturating_sub(1),
                    total_steps.saturating_sub(1)
                ),
            });
            res
        }));
    }

    let mut realm_maps = Vec::new();
    let mut realm_last_modified = HashMap::new();
    for h in handles {
        if let Ok(Some((rid, names, lm, mod_unix, agg))) = h.await {
            if let Some(lm_str) = lm {
                realm_last_modified.insert(rid, lm_str);
            }
            realm_maps.push((rid, names, mod_unix, agg));
        }
    }

    let synced_realm_count = realm_maps.len() as u32;
    let skipped_count = skipped.load(Ordering::Relaxed);

    on_progress(AuctionSyncProgress {
        region,
        phase: "indexing".into(),
        done: total_steps,
        total: total_steps,
        percent: 95.0,
        message: "Indexing cross-realm prices & saving local cache...".into(),
    });

    let realm_items = combine_realm_aggregates(realm_maps);
    for (k, v) in realm_items {
        // Keep commodity entry if already present from commodities endpoint
        merged_items.entry(k).or_insert(v);
    }

    let snapshot = RegionMarketIndex {
        region,
        snapshot_unix: Utc::now().timestamp(),
        commodities_last_modified,
        realm_last_modified,
        synced_realm_count,
        items: merged_items,
    };

    let _ = save_cached_market(data_dir, &snapshot);

    let done_msg = if skipped_count > 0 {
        format!(
            "Synced {} {} realms ({} priced items, {} skipped)",
            synced_realm_count,
            region.as_str().to_uppercase(),
            snapshot.items.len(),
            skipped_count
        )
    } else {
        format!(
            "Synced {} {} realms ({} priced items)",
            synced_realm_count,
            region.as_str().to_uppercase(),
            snapshot.items.len()
        )
    };

    on_progress(AuctionSyncProgress {
        region,
        phase: "done".into(),
        done: total_steps,
        total: total_steps,
        percent: 100.0,
        message: done_msg,
    });

    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_retry_after_and_exponential_backoff() {
        assert_eq!(retry_delay_ms(Some("4"), 0), 4000);
        assert_eq!(retry_delay_ms(Some("0"), 0), 1000); // clamped min 1s
        assert_eq!(retry_delay_ms(Some("120"), 0), 30_000); // clamped max 30s
        assert_eq!(retry_delay_ms(Some("not-a-number"), 1), 3000);
        assert_eq!(retry_delay_ms(None, 0), 1500);
        assert_eq!(retry_delay_ms(None, 1), 3000);
        assert_eq!(retry_delay_ms(None, 2), 6000);
        assert_eq!(retry_delay_ms(None, 3), 12000);
        assert_eq!(retry_delay_ms(None, 4), 20000);
        assert_eq!(retry_delay_ms(None, 9), 20000);
    }

    #[test]
    fn parses_connected_realm_search_api_page() {
        let json = r#"{
            "page": 1,
            "pageSize": 100,
            "maxPageSize": 100,
            "pageCount": 2,
            "results": [
                {
                    "data": {
                        "id": 1084,
                        "realms": [
                            { "name": { "en_US": "Tarren Mill", "de_DE": "Tarren Mill" } },
                            { "name": { "en_US": "Dentarg" } }
                        ]
                    }
                },
                {
                    "data": {
                        "id": 3391,
                        "realms": [
                            { "name": { "en_GB": "Silvermoon" } }
                        ]
                    }
                }
            ]
        }"#;

        let (page_count, realms) = parse_connected_realm_search_page(json).unwrap();
        assert_eq!(page_count, 2);
        assert_eq!(realms.len(), 2);
        assert_eq!(
            realms.get(&1084).unwrap(),
            &vec!["Dentarg".to_string(), "Tarren Mill".to_string()]
        );
        assert_eq!(realms.get(&3391).unwrap(), &vec!["Silvermoon".to_string()]);
    }

    #[test]
    fn aggregates_commodities_with_depth_tiers_and_weighted_median() {
        let payload = BlizzardCommoditiesPayload {
            auctions: vec![
                BlizzardCommodityAuction {
                    item: BlizzardAuctionItemRef { id: 210796, pet_species_id: None },
                    quantity: 10,
                    unit_price: 120_000, // 12g
                },
                BlizzardCommodityAuction {
                    item: BlizzardAuctionItemRef { id: 210796, pet_species_id: None },
                    quantity: 15,
                    unit_price: 120_000, // 12g -> total 25
                },
                BlizzardCommodityAuction {
                    item: BlizzardAuctionItemRef { id: 210796, pet_species_id: None },
                    quantity: 50,
                    unit_price: 150_000, // 15g
                },
                BlizzardCommodityAuction {
                    item: BlizzardAuctionItemRef { id: 210796, pet_species_id: None },
                    quantity: 5,
                    unit_price: 200_000, // 20g
                },
            ],
        };

        let agg = aggregate_commodities(&payload);
        let herb = agg.get("item:210796").unwrap();
        assert!(herb.is_commodity);
        assert_eq!(herb.min_buyout, 120_000);
        assert_eq!(herb.total_quantity, 80);
        // Half of 80 is 40 -> 25 at 12g, next 50 at 15g -> weighted median = 15g
        assert_eq!(herb.median_buyout, 150_000);
        assert_eq!(herb.commodity_tiers.len(), 3);
        assert_eq!(herb.commodity_tiers[0].unit_price, 120_000);
        assert_eq!(herb.commodity_tiers[0].quantity, 25);
    }

    #[test]
    fn combines_multi_realm_mounts_and_battle_pets_for_cheapest_and_highest() {
        let r1 = aggregate_single_realm(&BlizzardRealmAuctionsPayload {
            auctions: vec![
                BlizzardRealmAuction {
                    item: BlizzardAuctionItemRef { id: 65891, pet_species_id: None },
                    buyout: Some(600_000_000),
                    unit_price: None,
                    bid: None,
                    quantity: 1,
                },
                BlizzardRealmAuction {
                    item: BlizzardAuctionItemRef { id: 82800, pet_species_id: Some(39) },
                    buyout: Some(25_000_000),
                    unit_price: None,
                    bid: None,
                    quantity: 1,
                },
            ],
        });
        let r2 = aggregate_single_realm(&BlizzardRealmAuctionsPayload {
            auctions: vec![BlizzardRealmAuction {
                item: BlizzardAuctionItemRef { id: 65891, pet_species_id: None },
                buyout: Some(800_000_000),
                unit_price: None,
                bid: None,
                quantity: 2,
            }],
        });
        let r3 = aggregate_single_realm(&BlizzardRealmAuctionsPayload {
            auctions: vec![BlizzardRealmAuction {
                item: BlizzardAuctionItemRef { id: 65891, pet_species_id: None },
                buyout: Some(1_000_000_000),
                unit_price: None,
                bid: None,
                quantity: 1,
            }],
        });

        let combined = combine_realm_aggregates(vec![
            (1084, vec!["Tarren Mill".into(), "Dentarg".into()], 1000, r1),
            (3391, vec!["Silvermoon".into()], 1000, r2),
            (3674, vec!["Twisting Nether".into()], 1000, r3),
        ]);

        let mount = combined.get("item:65891").unwrap();
        assert!(!mount.is_commodity);
        assert_eq!(mount.min_buyout, 600_000_000);
        assert_eq!(mount.max_realm_min_buyout, 1_000_000_000);
        assert_eq!(mount.median_buyout, 800_000_000);
        assert_eq!(mount.cheapest_realm_name, "Tarren Mill / Dentarg");
        assert_eq!(mount.priciest_realm_name, "Twisting Nether");
        assert_eq!(mount.realm_count, 3);
        assert_eq!(mount.total_quantity, 4);
        assert!((mount.realms[0].diff_vs_median_pct - (-25.0)).abs() < 0.1);
        assert!((mount.realms[2].diff_vs_median_pct - 25.0).abs() < 0.1);

        let pet = combined.get("pet:39").unwrap();
        assert_eq!(pet.min_buyout, 25_000_000);
        assert_eq!(pet.cheapest_realm_name, "Tarren Mill / Dentarg");
    }
}
