use crate::auction::types::{
    default_midnight_categories, normalize_ah_class_id, AhSubCategory, AuctionCatalog,
    CatalogItem,
};
use crate::error::{Result, VaultError};
use chrono::Utc;
use reqwest::Client;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const FALLBACK_BUILD: &str = "12.1.7.71586";
const WAGO_LATEST_URL: &str = "https://wago.tools/api/builds/wow/latest";
const USER_AGENT: &str = concat!("WTFVault/", env!("CARGO_PKG_VERSION"));
const CATALOG_CACHE_PREFIX: &str = "catalog_v2_";

pub fn auction_cache_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("cache").join("auction")
}

/// Fast RFC-4180 CSV line parser supporting quoted fields with commas and `""` escapes.
pub fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' && cur.is_empty() {
            in_quotes = true;
        } else if c == ',' {
            fields.push(std::mem::take(&mut cur));
        } else if c == '\r' {
            continue;
        } else {
            cur.push(c);
        }
    }
    fields.push(cur);
    fields
}

fn header_index_map(header_line: &str) -> HashMap<String, usize> {
    parse_csv_line(header_line)
        .into_iter()
        .enumerate()
        .map(|(i, name)| (name.trim().to_string(), i))
        .collect()
}

/// Returns true if an item display name clearly belongs to an internal/dev/NPC/monster entry
/// that can never be listed on the Retail Auction House.
pub fn is_non_auctionable_item_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();

    // Patch-prefixed internal items (e.g. "12.0 Monster - Arator", "11.0 Boss Weapon")
    const PATCH_PREFIXES: &[&str] = &[
        "6.0 ", "7.0 ", "8.0 ", "9.0 ", "10.0 ", "11.0 ", "11.1 ", "11.2 ", "12.0 ", "12.1 ",
    ];
    if PATCH_PREFIXES.iter().any(|p| lower.starts_with(p)) {
        return true;
    }

    const DEV_PREFIXES: &[&str] = &[
        "monster -",
        "monster_",
        "monster ",
        "ph ",
        "ph_",
        "[ph]",
        "(ph)",
        "test ",
        "test_",
        "[test]",
        "zzold",
        "old ",
        "npc ",
        "[npc]",
        "qa ",
        "[qa]",
        "dnt ",
        "[dnt]",
        "deprecated",
        "unused",
        "reuse",
    ];
    if DEV_PREFIXES.iter().any(|p| lower.starts_with(p)) {
        return true;
    }

    const DEV_MARKERS: &[&str] = &[
        "monster -",
        "[ph]",
        "(ph)",
        "[dnt]",
        "(dnt)",
        " dnt",
        "(old)",
        "[old]",
        "(test)",
        "[test]",
        "(obsolete)",
        "zzold",
        "unused",
        "deprecated",
    ];
    if DEV_MARKERS.iter().any(|m| lower.contains(m)) {
        return true;
    }

    false
}

/// Parses `ItemSparse.csv` and collects item IDs whose `Bonding` column marks them
/// as strictly non-auctionable:
/// - `1` = Bind on Pickup (BoP)
/// - `4` / `5` = Quest items
/// Keeps `0` (None / Commodities), `2` (Bind on Equip), `3` (Bind on Use / Mounts / Recipes / Housing).
pub fn parse_non_auctionable_bonding_ids(item_sparse_csv: &str) -> HashSet<u32> {
    let mut blocked = HashSet::new();
    let mut lines = item_sparse_csv.lines();
    let Some(hdr) = lines.next() else {
        return blocked;
    };
    let cols = header_index_map(hdr);
    let (Some(&id_i), Some(&bond_i)) = (cols.get("ID"), cols.get("Bonding")) else {
        return blocked;
    };
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let row = parse_csv_line(line);
        let Some(bond) = row.get(bond_i).and_then(|s| s.trim().parse::<u8>().ok()) else {
            continue;
        };
        if bond == 1 || bond == 4 || bond == 5 {
            if let Some(id) = row.get(id_i).and_then(|s| s.trim().parse::<u32>().ok()) {
                blocked.insert(id);
            }
        }
    }
    blocked
}

/// Heuristic for whether an item class is typically a region-wide commodity on Retail AH.
/// Overridden by live Blizzard API data once a region snapshot is synced.
fn guess_is_commodity(class_id: u8, subclass_id: u8) -> bool {
    match class_id {
        0 | 3 | 7 | 8 | 16 => true,
        15 => subclass_id == 0 || subclass_id == 1,
        _ => false,
    }
}

/// Builds an `AuctionCatalog` from raw Wago DB2 CSV strings (without `ItemSparse` bonding data).
pub fn build_catalog_from_csvs(
    build: &str,
    item_subclass_csv: &str,
    item_search_name_csv: &str,
    item_csv: &str,
    battle_pet_species_csv: &str,
    spell_name_csv: &str,
    manifest_interface_csv: &str,
) -> AuctionCatalog {
    build_catalog_from_csvs_with_sparse(
        build,
        item_subclass_csv,
        item_search_name_csv,
        item_csv,
        battle_pet_species_csv,
        spell_name_csv,
        manifest_interface_csv,
        "",
    )
}

/// Builds an `AuctionCatalog` from raw Wago DB2 CSV strings, including optional `ItemSparse.csv`
/// bonding data to filter out Bind-on-Pickup and Quest items.
#[allow(clippy::too_many_arguments)]
pub fn build_catalog_from_csvs_with_sparse(
    build: &str,
    item_subclass_csv: &str,
    item_search_name_csv: &str,
    item_csv: &str,
    battle_pet_species_csv: &str,
    spell_name_csv: &str,
    manifest_interface_csv: &str,
    item_sparse_csv: &str,
) -> AuctionCatalog {
    // 0. Parse non-auctionable item IDs (BoP / Quest) from ItemSparse if provided
    let blocked_bonding_ids = if item_sparse_csv.is_empty() {
        HashSet::new()
    } else {
        parse_non_auctionable_bonding_ids(item_sparse_csv)
    };

    // 1. Parse icon FileDataID -> lowercase icon name (only Interface\ICONS\*.blp)
    let mut icon_by_fdid: HashMap<u32, String> = HashMap::new();
    {
        let mut lines = manifest_interface_csv.lines();
        if let Some(hdr) = lines.next() {
            let cols = header_index_map(hdr);
            if let (Some(&id_i), Some(&path_i), Some(&name_i)) =
                (cols.get("ID"), cols.get("FilePath"), cols.get("FileName"))
            {
                for line in lines {
                    if line.is_empty() {
                        continue;
                    }
                    // Fast pre-filter before full CSV parse
                    if !line.contains("ICONS") && !line.contains("icons") && !line.contains("Icons") {
                        continue;
                    }
                    let row = parse_csv_line(line);
                    let Some(fp) = row.get(path_i) else { continue };
                    let fp_norm = fp.replace('/', "\\").to_ascii_lowercase();
                    if !fp_norm.contains("icons") {
                        continue;
                    }
                    let Some(id) = row.get(id_i).and_then(|s| s.trim().parse::<u32>().ok()) else {
                        continue;
                    };
                    let Some(fname) = row.get(name_i) else { continue };
                    let fname_lower = fname.trim().to_ascii_lowercase();
                    let stem = fname_lower.strip_suffix(".blp").unwrap_or(&fname_lower);
                    if !stem.is_empty() {
                        icon_by_fdid.insert(id, stem.to_string());
                    }
                }
            }
        }
    }

    // 2. Parse ItemSubClass into our 15 Midnight categories
    let mut categories = default_midnight_categories();
    let valid_classes: HashSet<u8> = categories.iter().map(|c| c.class_id).collect();
    let mut subs_by_class: HashMap<u8, Vec<AhSubCategory>> = HashMap::new();
    {
        let mut lines = item_subclass_csv.lines();
        if let Some(hdr) = lines.next() {
            let cols = header_index_map(hdr);
            if let (Some(&disp_i), Some(&verb_i), Some(&cid_i), Some(&sid_i), Some(&ord_i)) = (
                cols.get("DisplayName_lang"),
                cols.get("VerboseName_lang"),
                cols.get("ClassID"),
                cols.get("SubClassID"),
                cols.get("AuctionHouseSortOrder"),
            ) {
                for line in lines {
                    if line.is_empty() {
                        continue;
                    }
                    let row = parse_csv_line(line);
                    let Some(raw_cid) = row.get(cid_i).and_then(|s| s.parse::<u8>().ok()) else {
                        continue;
                    };
                    let cid = normalize_ah_class_id(raw_cid);
                    if !valid_classes.contains(&cid) {
                        continue;
                    }
                    let Some(sid) = row.get(sid_i).and_then(|s| s.parse::<u8>().ok()) else {
                        continue;
                    };
                    let verb = row.get(verb_i).map(|s| s.trim()).unwrap_or("");
                    let disp = row.get(disp_i).map(|s| s.trim()).unwrap_or("");
                    let name = if !verb.is_empty() { verb } else { disp };
                    if name.is_empty() || name.contains("(OBSOLETE)") || name.contains("(OLD)") {
                        continue;
                    }
                    let sort_order = row
                        .get(ord_i)
                        .and_then(|s| s.parse::<i32>().ok())
                        .unwrap_or(99);
                    let entry = subs_by_class.entry(cid).or_default();
                    if !entry.iter().any(|s| s.subclass_id == sid) {
                        entry.push(AhSubCategory {
                            subclass_id: sid,
                            name: name.to_string(),
                            sort_order,
                        });
                    }
                }
            }
        }
    }
    for cat in &mut categories {
        if let Some(mut subs) = subs_by_class.remove(&cat.class_id) {
            subs.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then_with(|| a.name.cmp(&b.name)));
            if !subs.is_empty() {
                // Keep Mounts first under Miscellaneous for quick access
                if cat.class_id == 15 {
                    subs.sort_by(|a, b| {
                        let am = if a.subclass_id == 5 { 0 } else { 1 };
                        let bm = if b.subclass_id == 5 { 0 } else { 1 };
                        am.cmp(&bm)
                            .then_with(|| a.sort_order.cmp(&b.sort_order))
                            .then_with(|| a.name.cmp(&b.name))
                    });
                }
                cat.subcategories = subs;
            }
        }
    }

    // 3. Parse Item.csv: ID -> (class_id, subclass_id, inventory_type, icon_fdid, crafting_quality)
    struct ItemMeta {
        class_id: u8,
        subclass_id: u8,
        inventory_type: u8,
        icon_fdid: u32,
        crafting_quality: u8,
    }
    let mut item_meta: HashMap<u32, ItemMeta> = HashMap::new();
    {
        let mut lines = item_csv.lines();
        if let Some(hdr) = lines.next() {
            let cols = header_index_map(hdr);
            if let (Some(&id_i), Some(&cid_i), Some(&sid_i), Some(&inv_i), Some(&ico_i)) = (
                cols.get("ID"),
                cols.get("ClassID"),
                cols.get("SubclassID"),
                cols.get("InventoryType"),
                cols.get("IconFileDataID"),
            ) {
                let cq_i = cols.get("CraftingQualityID").copied();
                for line in lines {
                    if line.is_empty() {
                        continue;
                    }
                    let row = parse_csv_line(line);
                    let Some(id) = row.get(id_i).and_then(|s| s.parse::<u32>().ok()) else {
                        continue;
                    };
                    if blocked_bonding_ids.contains(&id) {
                        continue;
                    }
                    let raw_cid = row
                        .get(cid_i)
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(15);
                    let cid = normalize_ah_class_id(raw_cid);
                    if !valid_classes.contains(&cid) {
                        continue;
                    }
                    let sid = row
                        .get(sid_i)
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0);
                    let inv = row
                        .get(inv_i)
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0);
                    let ico = row
                        .get(ico_i)
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(0);
                    let cq = cq_i
                        .and_then(|i| row.get(i))
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0);
                    item_meta.insert(
                        id,
                        ItemMeta {
                            class_id: cid,
                            subclass_id: sid,
                            inventory_type: inv,
                            icon_fdid: ico,
                            crafting_quality: cq,
                        },
                    );
                }
            }
        }
    }

    // 4. Parse ItemSearchName.csv and join with ItemMeta
    let mut items: Vec<CatalogItem> = Vec::with_capacity(item_meta.len().min(60_000));
    {
        let mut lines = item_search_name_csv.lines();
        if let Some(hdr) = lines.next() {
            let cols = header_index_map(hdr);
            if let (Some(&id_i), Some(&name_i), Some(&qual_i), Some(&exp_i), Some(&req_i), Some(&ilvl_i)) = (
                cols.get("ID"),
                cols.get("Display_lang"),
                cols.get("OverallQualityID"),
                cols.get("ExpansionID"),
                cols.get("RequiredLevel"),
                cols.get("ItemLevel"),
            ) {
                for line in lines {
                    if line.is_empty() {
                        continue;
                    }
                    let row = parse_csv_line(line);
                    let Some(id) = row.get(id_i).and_then(|s| s.parse::<u32>().ok()) else {
                        continue;
                    };
                    if blocked_bonding_ids.contains(&id) {
                        continue;
                    }
                    let Some(meta) = item_meta.get(&id) else {
                        continue;
                    };
                    let name = row.get(name_i).map(|s| s.trim()).unwrap_or("");
                    if is_non_auctionable_item_name(name) {
                        continue;
                    }
                    let quality = row
                        .get(qual_i)
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(1);
                    let expansion = row
                        .get(exp_i)
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0);
                    let req_level = row
                        .get(req_i)
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0);
                    let ilvl = row
                        .get(ilvl_i)
                        .and_then(|s| s.parse::<u16>().ok())
                        .unwrap_or(0);
                    let icon = if meta.icon_fdid > 0 {
                        icon_by_fdid.get(&meta.icon_fdid).cloned()
                    } else {
                        None
                    };

                    items.push(CatalogItem {
                        key: format!("item:{id}"),
                        item_id: id,
                        pet_species_id: None,
                        name: name.to_string(),
                        name_lower: String::new(),
                        class_id: meta.class_id,
                        subclass_id: meta.subclass_id,
                        inventory_type: meta.inventory_type,
                        quality,
                        ilvl,
                        req_level,
                        expansion,
                        crafting_quality: meta.crafting_quality,
                        icon,
                        is_commodity: guess_is_commodity(meta.class_id, meta.subclass_id),
                    });
                }
            }
        }
    }

    // 5. Parse SpellName.csv for BattlePetSpecies names
    let mut spell_names: HashMap<u32, String> = HashMap::new();
    {
        let mut lines = spell_name_csv.lines();
        if let Some(hdr) = lines.next() {
            let cols = header_index_map(hdr);
            if let (Some(&id_i), Some(&name_i)) = (cols.get("ID"), cols.get("Name_lang")) {
                for line in lines {
                    if line.is_empty() {
                        continue;
                    }
                    let row = parse_csv_line(line);
                    let Some(id) = row.get(id_i).and_then(|s| s.parse::<u32>().ok()) else {
                        continue;
                    };
                    let name = row.get(name_i).map(|s| s.trim()).unwrap_or("");
                    if !name.is_empty() {
                        spell_names.insert(id, name.to_string());
                    }
                }
            }
        }
    }

    // 6. Parse BattlePetSpecies.csv -> pet:<species_id> under class_id 17 (Battle Pets)
    {
        let mut lines = battle_pet_species_csv.lines();
        if let Some(hdr) = lines.next() {
            let cols = header_index_map(hdr);
            if let (Some(&id_i), Some(&spell_i), Some(&ico_i), Some(&type_i)) = (
                cols.get("ID"),
                cols.get("SummonSpellID"),
                cols.get("IconFileDataID"),
                cols.get("PetTypeEnum"),
            ) {
                for line in lines {
                    if line.is_empty() {
                        continue;
                    }
                    let row = parse_csv_line(line);
                    let Some(species_id) = row.get(id_i).and_then(|s| s.parse::<u32>().ok()) else {
                        continue;
                    };
                    let spell_id = row
                        .get(spell_i)
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(0);
                    let Some(name) = spell_names.get(&spell_id) else {
                        continue;
                    };
                    if is_non_auctionable_item_name(name) {
                        continue;
                    }
                    let ico_fdid = row
                        .get(ico_i)
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(0);
                    let pet_type = row
                        .get(type_i)
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0);
                    let icon = if ico_fdid > 0 {
                        icon_by_fdid.get(&ico_fdid).cloned()
                    } else {
                        None
                    };

                    items.push(CatalogItem {
                        key: format!("pet:{species_id}"),
                        item_id: 82800,
                        pet_species_id: Some(species_id),
                        name: name.clone(),
                        name_lower: String::new(),
                        class_id: 17,
                        subclass_id: pet_type,
                        inventory_type: 0,
                        quality: 3, // Rare default for caged battle pets
                        ilvl: 25,
                        req_level: 0,
                        expansion: 0,
                        crafting_quality: 0,
                        icon,
                        is_commodity: false,
                    });
                }
            }
        }
    }

    let mut catalog = AuctionCatalog {
        build: build.to_string(),
        generated_unix: Utc::now().timestamp(),
        categories,
        items,
        by_key: HashMap::new(),
    };
    catalog.rebuild_indexes();
    catalog
}

async fn fetch_latest_wago_build(client: &Client) -> String {
    let resp = client
        .get(WAGO_LATEST_URL)
        .header("User-Agent", USER_AGENT)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await;
    if let Ok(r) = resp {
        if r.status().is_success() {
            if let Ok(v) = r.json::<Value>().await {
                if let Some(ver) = v.get("version").and_then(|x| x.as_str()) {
                    if !ver.trim().is_empty() {
                        return ver.trim().to_string();
                    }
                }
            }
        }
    }
    FALLBACK_BUILD.to_string()
}

async fn fetch_wago_csv(client: &Client, table: &str, build: &str) -> Result<String> {
    let url = format!("https://wago.tools/db2/{table}/csv?build={build}");
    let resp = client
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .map_err(|e| VaultError::Auction(format!("Failed to download Wago DB2 {table}: {e}")))?;
    if !resp.status().is_success() {
        return Err(VaultError::Auction(format!(
            "Wago DB2 {table} returned HTTP {}",
            resp.status()
        )));
    }
    resp.text()
        .await
        .map_err(|e| VaultError::Auction(format!("Failed to read Wago DB2 {table}: {e}")))
}

pub fn load_cached_catalog(data_dir: &Path) -> Option<AuctionCatalog> {
    let dir = auction_cache_dir(data_dir);
    let entries = fs::read_dir(&dir).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let p = entry.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with(CATALOG_CACHE_PREFIX) && name.ends_with(".json.zst") {
            if let Ok(meta) = entry.metadata() {
                if let Ok(mtime) = meta.modified() {
                    if best.as_ref().map(|(t, _)| mtime > *t).unwrap_or(true) {
                        best = Some((mtime, p));
                    }
                }
            }
        }
    }
    let (_, path) = best?;
    let compressed = fs::read(&path).ok()?;
    let raw = zstd::decode_all(&compressed[..]).ok()?;
    let mut catalog: AuctionCatalog = serde_json::from_slice(&raw).ok()?;
    catalog.rebuild_indexes();
    Some(catalog)
}

pub fn save_cached_catalog(data_dir: &Path, catalog: &AuctionCatalog) -> Result<()> {
    let dir = auction_cache_dir(data_dir);
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{CATALOG_CACHE_PREFIX}{}.json.zst", catalog.build));
    let json = serde_json::to_vec(catalog)?;
    let compressed = zstd::encode_all(&json[..], 3)
        .map_err(|e| VaultError::Auction(format!("Failed to compress catalog cache: {e}")))?;
    let tmp = dir.join(format!("{CATALOG_CACHE_PREFIX}{}.json.zst.tmp", catalog.build));
    fs::write(&tmp, compressed)?;
    fs::rename(&tmp, &path)?;
    Ok(())
}

/// Ensures the Midnight Retail catalog is loaded (from disk cache or freshly built from Wago DB2).
pub async fn ensure_catalog(
    client: &Client,
    data_dir: &Path,
    force_refresh: bool,
) -> Result<AuctionCatalog> {
    if !force_refresh {
        if let Some(cached) = load_cached_catalog(data_dir) {
            // Reuse disk cache if less than 7 days old and non-empty
            let age_secs = Utc::now().timestamp() - cached.generated_unix;
            if age_secs < 7 * 86_400 && !cached.items.is_empty() {
                return Ok(cached);
            }
        }
    }

    let build = fetch_latest_wago_build(client).await;
    let (subclass_csv, search_name_csv, item_csv, pet_csv, spell_csv, manifest_csv) = tokio::try_join!(
        fetch_wago_csv(client, "ItemSubClass", &build),
        fetch_wago_csv(client, "ItemSearchName", &build),
        fetch_wago_csv(client, "Item", &build),
        fetch_wago_csv(client, "BattlePetSpecies", &build),
        fetch_wago_csv(client, "SpellName", &build),
        fetch_wago_csv(client, "ManifestInterfaceData", &build),
    )?;
    // Fetch ItemSparse gracefully so a temporary Wago hiccup never breaks catalog load
    let sparse_csv = fetch_wago_csv(client, "ItemSparse", &build)
        .await
        .unwrap_or_default();

    let catalog = build_catalog_from_csvs_with_sparse(
        &build,
        &subclass_csv,
        &search_name_csv,
        &item_csv,
        &pet_csv,
        &spell_csv,
        &manifest_csv,
        &sparse_csv,
    );
    let _ = save_cached_catalog(data_dir, &catalog);
    Ok(catalog)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_monster_dev_and_bop_items_while_keeping_auctionable_items() {
        assert!(is_non_auctionable_item_name("12.0 Monster - Arator Sword"));
        assert!(is_non_auctionable_item_name("PH Midnight Sword"));
        assert!(is_non_auctionable_item_name("[PH] Placeholder Helmet"));
        assert!(is_non_auctionable_item_name("zzOld Test Blade"));
        assert!(is_non_auctionable_item_name("QA Dev Ring"));
        assert!(is_non_auctionable_item_name("Something [DNT]"));
        assert!(!is_non_auctionable_item_name("Vial of the Sands"));
        assert!(!is_non_auctionable_item_name("Mycobloom"));
        assert!(!is_non_auctionable_item_name("Elven Courtyard Lantern"));

        let subclass_csv = "DisplayName_lang,VerboseName_lang,ID,ClassID,SubClassID,AuctionHouseSortOrder\nMount,Mounts,1,15,5,1\nHerb,Herbs,2,7,9,1\nSword,Swords,3,2,7,1\n";
        let item_csv = "ID,ClassID,SubclassID,InventoryType,IconFileDataID,CraftingQualityID\n65891,15,5,0,5001,0\n210796,7,9,0,5003,3\n900001,2,7,21,0,0\n900002,2,7,21,5001,0\n900003,2,7,21,5001,0\n";
        let search_name_csv = "ID,Display_lang,OverallQualityID,ExpansionID,RequiredLevel,ItemLevel\n65891,\"Vial of the Sands\",4,3,30,45\n210796,\"Mycobloom\",2,10,0,1\n900001,\"12.0 Monster - Arator Blade\",1,11,80,500\n900002,\"Mythic Raid BoP Sword\",4,11,80,639\n900003,\"Crafted BoE Sword\",4,11,80,619\n";
        let sparse_csv = "ID,Bonding\n65891,3\n210796,0\n900001,0\n900002,1\n900003,2\n";
        let manifest_csv = "ID,FilePath,FileName\n5001,Interface\\ICONS\\,ABILITY_MOUNT_DRAKE_BRONZE.BLP\n5003,Interface/Icons/,inv_herbalism_mycobloom.blp\n";

        let cat = build_catalog_from_csvs_with_sparse(
            "12.1.7.71586",
            subclass_csv,
            search_name_csv,
            item_csv,
            "ID,SummonSpellID,IconFileDataID,PetTypeEnum\n",
            "ID,Name_lang\n",
            manifest_csv,
            sparse_csv,
        );

        assert!(cat.get("item:65891").is_some(), "BoU mount kept");
        assert!(cat.get("item:210796").is_some(), "Commodity herb kept");
        assert!(cat.get("item:900003").is_some(), "BoE sword kept");
        assert!(cat.get("item:900001").is_none(), "12.0 Monster item filtered out");
        assert!(cat.get("item:900002").is_none(), "BoP item filtered out");
        assert_eq!(
            cat.get("item:65891").unwrap().icon.as_deref(),
            Some("ability_mount_drake_bronze")
        );
        assert_eq!(
            cat.get("item:210796").unwrap().icon.as_deref(),
            Some("inv_herbalism_mycobloom")
        );
    }

    #[test]
    fn builds_midnight_catalog_with_all_15_categories_mounts_housing_and_pets() {
        let subclass_csv = r#"DisplayName_lang,VerboseName_lang,ID,ClassID,SubClassID,AuctionHouseSortOrder
Mount,Mounts,1,15,5,1
Decor,Housing Decor,2,20,0,1
Herb,Herbs,3,7,9,1
"#;
        let item_csv = r#"ID,ClassID,SubclassID,InventoryType,IconFileDataID,CraftingQualityID
65891,15,5,0,5001,0
234001,20,0,0,5002,0
210796,7,9,0,5003,3
"#;
        let search_name_csv = r#"ID,Display_lang,OverallQualityID,ExpansionID,RequiredLevel,ItemLevel
65891,"Vial of the Sands",4,3,30,45
234001,"Elven Courtyard Lantern",3,11,1,1
210796,"Mycobloom",2,10,0,1
"#;
        let pet_csv = r#"Description_lang,SourceText_lang,ID,CreatureID,SummonSpellID,IconFileDataID,PetTypeEnum
"A mechanical squirrel.","Engineering",39,2671,4055,5004,9
"#;
        let spell_csv = r#"ID,Name_lang
4055,"Mechanical Squirrel"
"#;
        let manifest_csv = r#"ID,FilePath,FileName
5001,Interface\ICONS\,ability_mount_drake_bronze.blp
5002,Interface\ICONS\,inv_housing_lantern_01.blp
5003,Interface\ICONS\,inv_herbalism_mycobloom.blp
5004,Interface\ICONS\,inv_pet_mechanicalsquirrel.blp
"#;

        let cat = build_catalog_from_csvs(
            "12.1.7.71586",
            subclass_csv,
            search_name_csv,
            item_csv,
            pet_csv,
            spell_csv,
            manifest_csv,
        );

        assert_eq!(cat.categories.len(), 15);
        assert!(cat.categories.iter().any(|c| c.class_id == 20 && c.name == "Housing"));
        assert!(cat.categories.iter().any(|c| c.class_id == 19 && c.name == "Profession Equipment"));
        assert!(cat.categories.iter().any(|c| c.class_id == 18 && c.name == "WoW Token"));

        let mount = cat.get("item:65891").expect("mount present");
        assert_eq!(mount.name, "Vial of the Sands");
        assert_eq!(mount.class_id, 15);
        assert_eq!(mount.subclass_id, 5);
        assert_eq!(mount.icon.as_deref(), Some("ability_mount_drake_bronze"));
        assert!(!mount.is_commodity);

        let housing = cat.get("item:234001").expect("housing item present");
        assert_eq!(housing.class_id, 20);
        assert_eq!(housing.name, "Elven Courtyard Lantern");

        let pet = cat.get("pet:39").expect("battle pet present");
        assert_eq!(pet.class_id, 17);
        assert_eq!(pet.name, "Mechanical Squirrel");
        assert_eq!(pet.pet_species_id, Some(39));
        assert_eq!(pet.icon.as_deref(), Some("inv_pet_mechanicalsquirrel"));
    }
}
