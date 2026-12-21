use crate::auction::types::{
    AuctionCatalog, AuctionSearchQuery, AuctionSearchResponse, CatalogItem, ItemAuctionSummary,
    ItemMarketEntry, RegionMarketIndex, MOUNT_CATEGORY_ID,
};
use std::collections::HashSet;
use std::time::Instant;

/// Synthesizes a fallback `CatalogItem` for any live AH snapshot key not yet in Wago DB2,
/// ensuring active Blizzard Auction House listings are NEVER silently dropped.
pub fn synthesize_market_fallback_item(key: &str, entry: &ItemMarketEntry) -> CatalogItem {
    if let Some(species_str) = key.strip_prefix("pet:") {
        let species_id = species_str.parse::<u32>().unwrap_or(0);
        let name = format!("Battle Pet #{species_id}");
        return CatalogItem {
            key: key.to_string(),
            item_id: 82800,
            pet_species_id: Some(species_id),
            name_lower: name.to_lowercase(),
            name,
            class_id: 17,
            subclass_id: 0,
            inventory_type: 0,
            quality: 3,
            ilvl: 25,
            req_level: 0,
            expansion: 0,
            crafting_quality: 0,
            icon: None,
            is_commodity: false,
        };
    }
    let item_id = key
        .strip_prefix("item:")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    let name = format!("Item #{item_id}");
    CatalogItem {
        key: key.to_string(),
        item_id,
        pet_species_id: None,
        name_lower: name.to_lowercase(),
        name,
        class_id: if entry.is_commodity { 7 } else { 15 },
        subclass_id: 0,
        inventory_type: 0,
        quality: 1,
        ilvl: 0,
        req_level: 0,
        expansion: 0,
        crafting_quality: 0,
        icon: None,
        is_commodity: entry.is_commodity,
    }
}

pub fn build_item_summary(
    item: &CatalogItem,
    market: Option<&ItemMarketEntry>,
    favorites: &HashSet<String>,
) -> ItemAuctionSummary {
    let is_favorite = favorites.contains(&item.key);
    if let Some(m) = market {
        let spread_copper = m.max_realm_min_buyout.saturating_sub(m.min_buyout);
        let spread_pct = if m.min_buyout > 0 && !m.is_commodity && m.realm_count > 1 {
            ((spread_copper as f64 / m.min_buyout as f64) * 100.0) as f32
        } else {
            0.0
        };
        ItemAuctionSummary {
            key: item.key.clone(),
            item_id: item.item_id,
            pet_species_id: item.pet_species_id,
            name: item.name.clone(),
            class_id: item.class_id,
            subclass_id: item.subclass_id,
            quality: item.quality,
            ilvl: item.ilvl,
            req_level: item.req_level,
            expansion: item.expansion,
            crafting_quality: item.crafting_quality,
            icon: item.icon.clone(),
            is_commodity: m.is_commodity,
            is_favorite,
            min_price: Some(m.min_buyout),
            max_realm_price: Some(m.max_realm_min_buyout),
            median_price: Some(m.median_buyout),
            total_quantity: m.total_quantity,
            realm_count: m.realm_count,
            cheapest_realm: if m.is_commodity {
                Some("Region-Wide".into())
            } else if !m.cheapest_realm_name.is_empty() {
                Some(m.cheapest_realm_name.clone())
            } else {
                None
            },
            priciest_realm: if m.is_commodity {
                Some("Region-Wide".into())
            } else if !m.priciest_realm_name.is_empty() {
                Some(m.priciest_realm_name.clone())
            } else {
                None
            },
            spread_copper,
            spread_pct,
        }
    } else {
        ItemAuctionSummary {
            key: item.key.clone(),
            item_id: item.item_id,
            pet_species_id: item.pet_species_id,
            name: item.name.clone(),
            class_id: item.class_id,
            subclass_id: item.subclass_id,
            quality: item.quality,
            ilvl: item.ilvl,
            req_level: item.req_level,
            expansion: item.expansion,
            crafting_quality: item.crafting_quality,
            icon: item.icon.clone(),
            is_commodity: item.is_commodity,
            is_favorite,
            min_price: None,
            max_realm_price: None,
            median_price: None,
            total_quantity: 0,
            realm_count: 0,
            cheapest_realm: None,
            priciest_realm: None,
            spread_copper: 0,
            spread_pct: 0.0,
        }
    }
}

pub fn search_catalog(
    catalog: &AuctionCatalog,
    market: Option<&RegionMarketIndex>,
    favorites: &HashSet<String>,
    query: &AuctionSearchQuery,
) -> AuctionSearchResponse {
    let started = Instant::now();
    let q_trimmed = query.query.trim().to_lowercase();
    let q_terms: Vec<&str> = q_trimmed.split_whitespace().collect();
    let q_numeric_id = q_trimmed.parse::<u32>().ok();

    let min_copper = query.min_price_gold.map(|g| g.saturating_mul(10_000));
    let max_copper = query.max_price_gold.map(|g| g.saturating_mul(10_000));
    let has_market_data = market.map(|m| !m.items.is_empty()).unwrap_or(false);

    let mut matched: Vec<ItemAuctionSummary> = Vec::new();

    for item in &catalog.items {
        if query.favorites_only && !favorites.contains(&item.key) {
            continue;
        }
        if let Some(cat_id) = query.category_id {
            if cat_id == MOUNT_CATEGORY_ID {
                if !(item.class_id == 15 && item.subclass_id == 5) {
                    continue;
                }
            } else if item.class_id != cat_id {
                continue;
            }
        }
        if let Some(sub_id) = query.subclass_id {
            if item.subclass_id != sub_id {
                continue;
            }
        }
        if let Some(min_q) = query.min_quality {
            if item.quality < min_q {
                continue;
            }
        }
        if let Some(max_q) = query.max_quality {
            if item.quality > max_q {
                continue;
            }
        }
        if !q_terms.is_empty() {
            let id_match = q_numeric_id
                .map(|id| item.item_id == id || item.pet_species_id == Some(id))
                .unwrap_or(false);
            if !id_match && !q_terms.iter().all(|t| item.name_lower.contains(t)) {
                continue;
            }
        }

        let m_entry = market.and_then(|m| m.items.get(&item.key));

        if query.only_in_stock && has_market_data && m_entry.is_none() {
            continue;
        }
        if let Some(min_c) = min_copper {
            match m_entry {
                Some(m) if m.min_buyout >= min_c => {}
                _ => continue,
            }
        }
        if let Some(max_c) = max_copper {
            match m_entry {
                Some(m) if m.min_buyout <= max_c => {}
                _ => continue,
            }
        }

        matched.push(build_item_summary(item, m_entry, favorites));
    }

    // CRITICAL INVARIANT: Include any live AH snapshot item absent from the catalog
    // so newly hotfixed or edge-case items are NEVER silently dropped.
    if let Some(mkt) = market {
        for (key, m_entry) in &mkt.items {
            if catalog.by_key.contains_key(key) {
                continue;
            }
            if query.favorites_only && !favorites.contains(key) {
                continue;
            }
            let synth = synthesize_market_fallback_item(key, m_entry);
            if let Some(cat_id) = query.category_id {
                if cat_id == MOUNT_CATEGORY_ID {
                    continue;
                }
                if synth.class_id != cat_id {
                    continue;
                }
            }
            if let Some(sub_id) = query.subclass_id {
                if synth.subclass_id != sub_id {
                    continue;
                }
            }
            if let Some(min_q) = query.min_quality {
                if synth.quality < min_q {
                    continue;
                }
            }
            if let Some(max_q) = query.max_quality {
                if synth.quality > max_q {
                    continue;
                }
            }
            if !q_terms.is_empty() {
                let id_match = q_numeric_id
                    .map(|id| synth.item_id == id || synth.pet_species_id == Some(id))
                    .unwrap_or(false);
                if !id_match && !q_terms.iter().all(|t| synth.name_lower.contains(t)) {
                    continue;
                }
            }
            if let Some(min_c) = min_copper {
                if m_entry.min_buyout < min_c {
                    continue;
                }
            }
            if let Some(max_c) = max_copper {
                if m_entry.min_buyout > max_c {
                    continue;
                }
            }
            matched.push(build_item_summary(&synth, Some(m_entry), favorites));
        }
    }

    match query.sort_by.as_str() {
        "price_desc" => matched.sort_by(|a, b| {
            let pa = a.min_price.unwrap_or(0);
            let pb = b.min_price.unwrap_or(0);
            pb.cmp(&pa).then_with(|| a.name.cmp(&b.name))
        }),
        "qty_desc" => matched.sort_by(|a, b| {
            b.total_quantity
                .cmp(&a.total_quantity)
                .then_with(|| a.name.cmp(&b.name))
        }),
        "name_asc" => matched.sort_by(|a, b| a.name.cmp(&b.name)),
        "spread_desc" => matched.sort_by(|a, b| {
            b.spread_copper
                .cmp(&a.spread_copper)
                .then_with(|| a.name.cmp(&b.name))
        }),
        _ => {
            // Default: price_asc (listed items first, cheapest first; unlisted items sorted by expansion desc then name)
            matched.sort_by(|a, b| match (a.min_price, b.min_price) {
                (Some(pa), Some(pb)) => pa.cmp(&pb).then_with(|| a.name.cmp(&b.name)),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => b.expansion.cmp(&a.expansion).then_with(|| a.name.cmp(&b.name)),
            });
        }
    }

    let page_size = query.page_size.clamp(10, 250);
    let total_matched = matched.len();
    let total_pages = if total_matched == 0 {
        1
    } else {
        total_matched.div_ceil(page_size)
    };
    let page = query.page.clamp(1, total_pages);
    let start = (page - 1) * page_size;
    let end = (start + page_size).min(total_matched);
    let items = if start < end {
        matched[start..end].to_vec()
    } else {
        Vec::new()
    };

    AuctionSearchResponse {
        items,
        total_matched,
        page,
        page_size,
        total_pages,
        elapsed_ms: started.elapsed().as_millis() as u64,
        region: query.region,
        snapshot_unix: market.map(|m| m.snapshot_unix),
        has_market_data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auction::types::{default_midnight_categories, AuctionRegion, RealmPriceEntry};
    use std::collections::HashMap;

    fn sample_catalog() -> AuctionCatalog {
        let mut cat = AuctionCatalog {
            build: "12.1.7.71586".into(),
            generated_unix: 1000,
            categories: default_midnight_categories(),
            items: vec![
                CatalogItem {
                    key: "item:65891".into(),
                    item_id: 65891,
                    pet_species_id: None,
                    name: "Vial of the Sands".into(),
                    name_lower: String::new(),
                    class_id: 15,
                    subclass_id: 5,
                    inventory_type: 0,
                    quality: 4,
                    ilvl: 45,
                    req_level: 30,
                    expansion: 3,
                    crafting_quality: 0,
                    icon: Some("ability_mount_drake_bronze".into()),
                    is_commodity: false,
                },
                CatalogItem {
                    key: "item:210796".into(),
                    item_id: 210796,
                    pet_species_id: None,
                    name: "Mycobloom".into(),
                    name_lower: String::new(),
                    class_id: 7,
                    subclass_id: 9,
                    inventory_type: 0,
                    quality: 2,
                    ilvl: 1,
                    req_level: 0,
                    expansion: 10,
                    crafting_quality: 3,
                    icon: None,
                    is_commodity: true,
                },
            ],
            by_key: HashMap::new(),
        };
        cat.rebuild_indexes();
        cat
    }

    #[test]
    fn filters_by_mount_subclass_favorites_and_sorts_by_spread() {
        let cat = sample_catalog();
        let mut market_items = HashMap::new();
        market_items.insert(
            "item:65891".into(),
            ItemMarketEntry {
                is_commodity: false,
                min_buyout: 650_000_000,      // 65,000g
                max_realm_min_buyout: 980_000_000, // 98,000g
                median_buyout: 750_000_000,
                total_quantity: 14,
                realm_count: 5,
                cheapest_realm_id: 1084,
                cheapest_realm_name: "Tarren Mill".into(),
                priciest_realm_id: 3391,
                priciest_realm_name: "Silvermoon".into(),
                realms: vec![RealmPriceEntry {
                    connected_realm_id: 1084,
                    realm_name: "Tarren Mill".into(),
                    realm_names: vec!["Tarren Mill".into()],
                    min_buyout: 650_000_000,
                    quantity: 3,
                    auction_count: 3,
                    diff_vs_median_pct: -13.3,
                    last_modified_unix: 1000,
                }],
                commodity_tiers: vec![],
            },
        );
        let market = RegionMarketIndex {
            region: AuctionRegion::Eu,
            snapshot_unix: 1000,
            commodities_last_modified: None,
            realm_last_modified: HashMap::new(),
            synced_realm_count: 92,
            items: market_items,
        };

        let mut favs = HashSet::new();
        favs.insert("item:65891".into());

        let resp = search_catalog(
            &cat,
            Some(&market),
            &favs,
            &AuctionSearchQuery {
                region: AuctionRegion::Eu,
                query: "vial".into(),
                category_id: Some(15),
                subclass_id: Some(5),
                min_quality: Some(4),
                max_quality: None,
                min_price_gold: Some(50_000),
                max_price_gold: Some(100_000),
                only_in_stock: true,
                favorites_only: true,
                sort_by: "spread_desc".into(),
                page: 1,
                page_size: 50,
            },
        );

        assert_eq!(resp.total_matched, 1);
        assert_eq!(resp.items[0].name, "Vial of the Sands");
        assert!(resp.items[0].is_favorite);
        assert_eq!(resp.items[0].cheapest_realm.as_deref(), Some("Tarren Mill"));
        assert_eq!(resp.items[0].priciest_realm.as_deref(), Some("Silvermoon"));
        assert_eq!(resp.items[0].spread_copper, 330_000_000);
    }

    #[test]
    fn dedicated_mounts_category_and_live_market_fallback_never_drop_items() {
        let cat = sample_catalog();
        let mut items = HashMap::new();
        items.insert(
            "item:65891".into(),
            ItemMarketEntry {
                is_commodity: false,
                min_buyout: 329_980_000,
                max_realm_min_buyout: 550_000_000,
                median_buyout: 410_000_000,
                total_quantity: 518,
                realm_count: 92,
                cheapest_realm_id: 1618,
                cheapest_realm_name: "Das Konsortium (+7)".into(),
                priciest_realm_id: 3391,
                priciest_realm_name: "Silvermoon".into(),
                realms: vec![],
                commodity_tiers: vec![],
            },
        );
        // Brand-new hotfix item present in live AH snapshot but NOT in catalog
        items.insert(
            "item:299999".into(),
            ItemMarketEntry {
                is_commodity: false,
                min_buyout: 150_000_000,
                max_realm_min_buyout: 200_000_000,
                median_buyout: 175_000_000,
                total_quantity: 3,
                realm_count: 2,
                cheapest_realm_id: 1084,
                cheapest_realm_name: "Tarren Mill".into(),
                priciest_realm_id: 1329,
                priciest_realm_name: "Ravencrest".into(),
                realms: vec![],
                commodity_tiers: vec![],
            },
        );
        let market = RegionMarketIndex {
            region: AuctionRegion::Eu,
            snapshot_unix: 2000,
            commodities_last_modified: None,
            realm_last_modified: HashMap::new(),
            synced_realm_count: 93,
            items,
        };
        let favs = HashSet::new();

        // 1. Dedicated Mounts category (MOUNT_CATEGORY_ID = 105) finds Vial of the Sands
        let mount_res = search_catalog(
            &cat,
            Some(&market),
            &favs,
            &AuctionSearchQuery {
                region: AuctionRegion::Eu,
                query: String::new(),
                category_id: Some(MOUNT_CATEGORY_ID),
                subclass_id: None,
                min_quality: None,
                max_quality: None,
                min_price_gold: None,
                max_price_gold: None,
                only_in_stock: true,
                favorites_only: false,
                sort_by: "price_asc".into(),
                page: 1,
                page_size: 50,
            },
        );
        assert_eq!(mount_res.total_matched, 1);
        assert_eq!(mount_res.items[0].key, "item:65891");
        assert_eq!(mount_res.items[0].cheapest_realm.as_deref(), Some("Das Konsortium (+7)"));

        // 2. All Categories + only_in_stock includes the uncataloged hotfix item:299999
        let all_res = search_catalog(
            &cat,
            Some(&market),
            &favs,
            &AuctionSearchQuery {
                region: AuctionRegion::Eu,
                query: String::new(),
                category_id: None,
                subclass_id: None,
                min_quality: None,
                max_quality: None,
                min_price_gold: None,
                max_price_gold: None,
                only_in_stock: true,
                favorites_only: false,
                sort_by: "price_asc".into(),
                page: 1,
                page_size: 50,
            },
        );
        assert_eq!(all_res.total_matched, 2);
        assert!(all_res.items.iter().any(|it| it.key == "item:299999"));
    }
}
