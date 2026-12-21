use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuctionRegion {
    Eu,
    Us,
}

impl AuctionRegion {
    pub fn as_str(self) -> &'static str {
        match self {
            AuctionRegion::Eu => "eu",
            AuctionRegion::Us => "us",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        if s.eq_ignore_ascii_case("us") || s.eq_ignore_ascii_case("na") {
            AuctionRegion::Us
        } else {
            AuctionRegion::Eu
        }
    }

    pub fn blizzard_host(self) -> &'static str {
        match self {
            AuctionRegion::Eu => "https://eu.api.blizzard.com",
            AuctionRegion::Us => "https://us.api.blizzard.com",
        }
    }

    pub fn namespace(self) -> &'static str {
        match self {
            AuctionRegion::Eu => "dynamic-eu",
            AuctionRegion::Us => "dynamic-us",
        }
    }

    /// Typical Blizzard hourly publish minute past the hour (UTC).
    pub fn snapshot_minute(self) -> u32 {
        match self {
            AuctionRegion::Eu => 12,
            AuctionRegion::Us => 11,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AhSubCategory {
    pub subclass_id: u8,
    pub name: String,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AhCategory {
    pub class_id: u8,
    pub name: String,
    pub subcategories: Vec<AhSubCategory>,
}

/// Virtual top-level category ID for dedicated Mounts quick-access (maps to class 15, subclass 5).
pub const MOUNT_CATEGORY_ID: u8 = 105;

/// Retail Midnight in-game Auction House categories in display order (including dedicated Mounts).
pub fn default_midnight_categories() -> Vec<AhCategory> {
    vec![
        AhCategory {
            class_id: 2,
            name: "Weapons".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: 4,
            name: "Armor".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: 1,
            name: "Containers".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: 3,
            name: "Gems".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: 8,
            name: "Item Enhancements".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: 0,
            name: "Consumables".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: 16,
            name: "Glyphs".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: 7,
            name: "Reagents".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: 9,
            name: "Recipes".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: 19,
            name: "Profession Equipment".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: 20,
            name: "Housing".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: MOUNT_CATEGORY_ID,
            name: "Mounts".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: 17,
            name: "Battle Pets".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: 12,
            name: "Quest Items".into(),
            subcategories: vec![],
        },
        AhCategory {
            class_id: 15,
            name: "Miscellaneous".into(),
            subcategories: vec![
                AhSubCategory { subclass_id: 5, name: "Mounts".into(), sort_order: 1 },
                AhSubCategory { subclass_id: 6, name: "Mount Equipment".into(), sort_order: 2 },
                AhSubCategory { subclass_id: 2, name: "Companion Pets".into(), sort_order: 3 },
                AhSubCategory { subclass_id: 3, name: "Holiday".into(), sort_order: 4 },
                AhSubCategory { subclass_id: 4, name: "Other".into(), sort_order: 5 },
                AhSubCategory { subclass_id: 0, name: "Junk".into(), sort_order: 6 },
            ],
        },
        AhCategory {
            class_id: 18,
            name: "WoW Token".into(),
            subcategories: vec![],
        },
    ]
}

/// Normalize raw WoW ItemClass IDs into the 15 Auction House display categories.
pub fn normalize_ah_class_id(raw_class_id: u8) -> u8 {
    match raw_class_id {
        5 => 7, // Legacy Reagent -> Reagents (Tradeskill)
        other => other,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogItem {
    pub key: String,
    pub item_id: u32,
    pub pet_species_id: Option<u32>,
    pub name: String,
    #[serde(skip)]
    pub name_lower: String,
    pub class_id: u8,
    pub subclass_id: u8,
    pub inventory_type: u8,
    pub quality: u8,
    pub ilvl: u16,
    pub req_level: u8,
    pub expansion: u8,
    pub crafting_quality: u8,
    pub icon: Option<String>,
    pub is_commodity: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuctionCatalog {
    pub build: String,
    pub generated_unix: i64,
    pub categories: Vec<AhCategory>,
    pub items: Vec<CatalogItem>,
    #[serde(skip)]
    pub by_key: HashMap<String, usize>,
}

impl AuctionCatalog {
    pub fn rebuild_indexes(&mut self) {
        self.by_key.clear();
        self.by_key.reserve(self.items.len());
        for (idx, item) in self.items.iter_mut().enumerate() {
            item.name_lower = item.name.to_lowercase();
            self.by_key.insert(item.key.clone(), idx);
        }
    }

    pub fn get(&self, key: &str) -> Option<&CatalogItem> {
        self.by_key.get(key).and_then(|&i| self.items.get(i))
    }

    pub fn pet_count(&self) -> usize {
        self.items.iter().filter(|i| i.pet_species_id.is_some()).count()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceDepthTier {
    pub unit_price: u64,
    pub quantity: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealmPriceEntry {
    pub connected_realm_id: u32,
    pub realm_name: String,
    pub realm_names: Vec<String>,
    pub min_buyout: u64,
    pub quantity: u32,
    pub auction_count: u32,
    pub diff_vs_median_pct: f32,
    pub last_modified_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemMarketEntry {
    pub is_commodity: bool,
    pub min_buyout: u64,
    pub max_realm_min_buyout: u64,
    pub median_buyout: u64,
    pub total_quantity: u64,
    pub realm_count: u32,
    pub cheapest_realm_id: u32,
    pub cheapest_realm_name: String,
    pub priciest_realm_id: u32,
    pub priciest_realm_name: String,
    pub realms: Vec<RealmPriceEntry>,
    pub commodity_tiers: Vec<PriceDepthTier>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionMarketIndex {
    pub region: AuctionRegion,
    pub snapshot_unix: i64,
    pub commodities_last_modified: Option<String>,
    pub realm_last_modified: HashMap<u32, String>,
    pub synced_realm_count: u32,
    pub items: HashMap<String, ItemMarketEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemAuctionSummary {
    pub key: String,
    pub item_id: u32,
    pub pet_species_id: Option<u32>,
    pub name: String,
    pub class_id: u8,
    pub subclass_id: u8,
    pub quality: u8,
    pub ilvl: u16,
    pub req_level: u8,
    pub expansion: u8,
    pub crafting_quality: u8,
    pub icon: Option<String>,
    pub is_commodity: bool,
    pub is_favorite: bool,
    pub min_price: Option<u64>,
    pub max_realm_price: Option<u64>,
    pub median_price: Option<u64>,
    pub total_quantity: u64,
    pub realm_count: u32,
    pub cheapest_realm: Option<String>,
    pub priciest_realm: Option<String>,
    pub spread_copper: u64,
    pub spread_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemAuctionDetails {
    pub summary: ItemAuctionSummary,
    pub region: AuctionRegion,
    pub snapshot_unix: Option<i64>,
    pub realms: Vec<RealmPriceEntry>,
    pub commodity_tiers: Vec<PriceDepthTier>,
    pub wowhead_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuctionSearchQuery {
    pub region: AuctionRegion,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub category_id: Option<u8>,
    #[serde(default)]
    pub subclass_id: Option<u8>,
    #[serde(default)]
    pub min_quality: Option<u8>,
    #[serde(default)]
    pub max_quality: Option<u8>,
    #[serde(default)]
    pub min_price_gold: Option<u64>,
    #[serde(default)]
    pub max_price_gold: Option<u64>,
    #[serde(default)]
    pub only_in_stock: bool,
    #[serde(default)]
    pub favorites_only: bool,
    #[serde(default = "default_sort_by")]
    pub sort_by: String,
    #[serde(default = "default_page")]
    pub page: usize,
    #[serde(default = "default_page_size")]
    pub page_size: usize,
}

fn default_sort_by() -> String {
    "price_asc".into()
}
fn default_page() -> usize {
    1
}
fn default_page_size() -> usize {
    100
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuctionSearchResponse {
    pub items: Vec<ItemAuctionSummary>,
    pub total_matched: usize,
    pub page: usize,
    pub page_size: usize,
    pub total_pages: usize,
    pub elapsed_ms: u64,
    pub region: AuctionRegion,
    pub snapshot_unix: Option<i64>,
    pub has_market_data: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuctionSyncProgress {
    pub region: AuctionRegion,
    pub phase: String,
    pub done: u32,
    pub total: u32,
    pub percent: f32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WowTokenPrices {
    pub eu_gold: Option<u64>,
    pub eu_updated_utc: Option<String>,
    pub us_gold: Option<u64>,
    pub us_updated_utc: Option<String>,
    pub fetched_at_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlizzardApiStatus {
    pub configured: bool,
    pub client_id_preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuctionStatus {
    pub region: AuctionRegion,
    pub blizzard_api: BlizzardApiStatus,
    pub catalog_loaded: bool,
    pub catalog_build: Option<String>,
    pub catalog_item_count: usize,
    pub catalog_pet_count: usize,
    pub categories: Vec<AhCategory>,
    pub eu_snapshot_unix: Option<i64>,
    pub eu_realm_count: u32,
    pub eu_indexed_items: usize,
    pub us_snapshot_unix: Option<i64>,
    pub us_realm_count: u32,
    pub us_indexed_items: usize,
    pub syncing: bool,
    pub next_refresh_hint_minutes: u32,
    pub wow_token: Option<WowTokenPrices>,
}
