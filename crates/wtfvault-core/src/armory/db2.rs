use crate::error::{Result, VaultError};
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;

/// Verified Retail Midnight 12.1.7 ChrRaceXChrModel lookup table.
/// Maps (Blizzard race_id, gender_id: 0=Male, 1=Female) -> ZamModelViewer ChrModelID.
/// Handles Pandaren (24/25/26), Dracthyr (52/70), Earthen (84/85), and Haranir (86/91).
pub fn resolve_chr_model_id(race_id: u32, gender_id: u32) -> Option<u32> {
    let female = gender_id == 1;
    let id = match race_id {
        1 => if female { 2 } else { 1 },       // Human
        2 => if female { 4 } else { 3 },       // Orc
        3 => if female { 6 } else { 5 },       // Dwarf
        4 => if female { 8 } else { 7 },       // Night Elf
        5 => if female { 10 } else { 9 },      // Undead
        6 => if female { 12 } else { 11 },     // Tauren
        7 => if female { 14 } else { 13 },     // Gnome
        8 => if female { 16 } else { 15 },     // Troll
        9 => if female { 18 } else { 17 },     // Goblin
        10 => if female { 20 } else { 19 },    // Blood Elf
        11 => if female { 22 } else { 21 },    // Draenei
        22 => if female { 44 } else { 43 },    // Worgen
        24 | 25 | 26 => if female { 48 } else { 47 }, // Pandaren (Neutral / A / H)
        27 => if female { 54 } else { 53 },    // Nightborne
        28 => if female { 56 } else { 55 },    // Highmountain Tauren
        29 => if female { 58 } else { 57 },    // Void Elf
        30 => if female { 60 } else { 59 },    // Lightforged Draenei
        31 => if female { 62 } else { 61 },    // Zandalari Troll
        32 => if female { 64 } else { 63 },    // Kul Tiran
        34 => if female { 68 } else { 67 },    // Dark Iron Dwarf
        35 => if female { 70 } else { 69 },    // Vulpera
        36 => if female { 72 } else { 71 },    // Mag'har Orc
        37 => if female { 74 } else { 73 },    // Mechagnome
        52 | 70 => 89,                         // Dracthyr (A / H)
        84 | 85 => if female { 196 } else { 195 }, // Earthen (A / H)
        86 | 91 => if female { 201 } else { 200 }, // Haranir (Midnight, A / H)
        _ => return None,
    };
    Some(id)
}

/// Fallback race name -> Blizzard race_id lookup (when only Raider.IO race string is available).
pub fn race_name_to_id(race_name: &str) -> Option<u32> {
    match race_name.trim().to_ascii_lowercase().as_str() {
        "human" => Some(1),
        "orc" => Some(2),
        "dwarf" => Some(3),
        "night elf" => Some(4),
        "undead" | "forsaken" => Some(5),
        "tauren" => Some(6),
        "gnome" => Some(7),
        "troll" => Some(8),
        "goblin" => Some(9),
        "blood elf" => Some(10),
        "draenei" => Some(11),
        "worgen" => Some(22),
        "pandaren" => Some(24),
        "nightborne" => Some(27),
        "highmountain tauren" => Some(28),
        "void elf" => Some(29),
        "lightforged draenei" => Some(30),
        "zandalari troll" => Some(31),
        "kul tiran" => Some(32),
        "dark iron dwarf" => Some(34),
        "vulpera" => Some(35),
        "mag'har orc" | "maghar orc" => Some(36),
        "mechagnome" => Some(37),
        "dracthyr" => Some(52),
        "earthen" => Some(84),
        "haranir" => Some(86),
        _ => None,
    }
}

/// Map WoW Armory slot name + inventory_type string to ZamModelViewer inventory slot ID.
pub fn armory_slot_to_zam_slot(slot: &str, inv_type: Option<&str>) -> Option<u32> {
    let inv = inv_type.unwrap_or("").to_ascii_uppercase();
    match slot.to_ascii_lowercase().as_str() {
        "head" => Some(1),
        "shoulder" => Some(3),
        "shirt" => Some(4),
        "chest" => Some(if inv.contains("ROBE") { 20 } else { 5 }),
        "waist" => Some(6),
        "leg" | "legs" => Some(7),
        "foot" | "feet" => Some(8),
        "wrist" => Some(9),
        "hand" | "hands" => Some(10),
        "back" => Some(16),
        "tabard" => Some(19),
        "weapon" | "mainhand" | "main_hand" => {
            if inv == "TWOHWEAPON" || inv == "INVTYPE_2HWEAPON" {
                Some(17)
            } else if inv == "RANGED" || inv == "INVTYPE_RANGED" {
                Some(15)
            } else if inv == "RANGEDRIGHT" || inv == "INVTYPE_RANGEDRIGHT" {
                Some(26)
            } else {
                Some(21)
            }
        }
        "offhand" | "off_hand" => {
            if inv == "SHIELD" || inv == "INVTYPE_SHIELD" {
                Some(14)
            } else if inv == "HOLDABLE" || inv == "INVTYPE_HOLDABLE" {
                Some(23)
            } else {
                Some(22)
            }
        }
        _ => None,
    }
}

/// Map WoW inventory slot ID (from Companion Addon GetInventoryItemID) + equipLoc to ZamModelViewer slot ID.
pub fn wow_inv_slot_to_zam_slot(wow_slot: u32, equip_loc: &str) -> Option<u32> {
    let loc = equip_loc.to_ascii_uppercase();
    match wow_slot {
        1 => Some(1),  // Head
        3 => Some(3),  // Shoulder
        4 => Some(4),  // Shirt
        5 => Some(if loc.contains("ROBE") { 20 } else { 5 }), // Chest
        6 => Some(6),  // Waist
        7 => Some(7),  // Legs
        8 => Some(8),  // Feet
        9 => Some(9),  // Wrist
        10 => Some(10), // Hands
        15 => Some(16), // Back (WoW slot 15 -> Zam slot 16)
        16 => {
            // Main Hand (WoW slot 16)
            if loc == "INVTYPE_2HWEAPON" {
                Some(17)
            } else if loc == "INVTYPE_RANGED" {
                Some(15)
            } else if loc == "INVTYPE_RANGEDRIGHT" {
                Some(26)
            } else {
                Some(21)
            }
        }
        17 => {
            // Off Hand (WoW slot 17)
            if loc == "INVTYPE_SHIELD" {
                Some(14)
            } else if loc == "INVTYPE_HOLDABLE" {
                Some(23)
            } else {
                Some(22)
            }
        }
        19 => Some(19), // Tabard
        _ => None,
    }
}

#[derive(Debug, Default)]
pub struct AppearanceDb {
    pub build: String,
    pub by_modified_appearance_id: HashMap<u32, u32>,
    pub by_item_id: HashMap<u32, u32>,
}

impl AppearanceDb {
    /// Parse Wago.tools ItemAppearance.csv and ItemModifiedAppearance.csv into fast lookup maps.
    pub fn from_csvs(build: String, item_appearance_csv: &str, item_mod_csv: &str) -> Self {
        let mut app_to_display: HashMap<u32, u32> = HashMap::with_capacity(70_000);
        let mut lines = item_appearance_csv.lines();
        if let Some(header) = lines.next() {
            let cols: Vec<&str> = header.split(',').collect();
            let id_idx = cols.iter().position(|c| c.trim() == "ID").unwrap_or(0);
            let disp_idx = cols
                .iter()
                .position(|c| c.trim() == "ItemDisplayInfoID")
                .unwrap_or(2);
            for line in lines {
                let mut iter = line.split(',');
                let mut id_val = None;
                let mut disp_val = None;
                let max_idx = id_idx.max(disp_idx);
                for idx in 0..=max_idx {
                    let Some(cell) = iter.next() else { break };
                    if idx == id_idx {
                        id_val = cell.trim().parse::<u32>().ok();
                    }
                    if idx == disp_idx {
                        disp_val = cell.trim().parse::<u32>().ok();
                    }
                }
                if let (Some(app_id), Some(disp_id)) = (id_val, disp_val) {
                    if disp_id > 0 {
                        app_to_display.insert(app_id, disp_id);
                    }
                }
            }
        }

        let mut by_modified_appearance_id: HashMap<u32, u32> = HashMap::with_capacity(170_000);
        let mut by_item_id: HashMap<u32, u32> = HashMap::with_capacity(100_000);
        let mut by_item_mod_zero: HashMap<u32, u32> = HashMap::with_capacity(90_000);

        let mut mod_lines = item_mod_csv.lines();
        if let Some(header) = mod_lines.next() {
            let cols: Vec<&str> = header.split(',').collect();
            let id_idx = cols.iter().position(|c| c.trim() == "ID").unwrap_or(0);
            let item_idx = cols.iter().position(|c| c.trim() == "ItemID").unwrap_or(1);
            let mod_idx = cols
                .iter()
                .position(|c| c.trim() == "ItemAppearanceModifierID")
                .unwrap_or(2);
            let app_idx = cols
                .iter()
                .position(|c| c.trim() == "ItemAppearanceID")
                .unwrap_or(3);
            let max_idx = id_idx.max(item_idx).max(mod_idx).max(app_idx);

            for line in mod_lines {
                let mut iter = line.split(',');
                let mut id_val = None;
                let mut item_val = None;
                let mut mod_val = None;
                let mut app_val = None;
                for idx in 0..=max_idx {
                    let Some(cell) = iter.next() else { break };
                    if idx == id_idx {
                        id_val = cell.trim().parse::<u32>().ok();
                    }
                    if idx == item_idx {
                        item_val = cell.trim().parse::<u32>().ok();
                    }
                    if idx == mod_idx {
                        mod_val = cell.trim().parse::<u32>().ok();
                    }
                    if idx == app_idx {
                        app_val = cell.trim().parse::<u32>().ok();
                    }
                }
                if let (Some(mod_app_id), Some(item_id), Some(app_id)) = (id_val, item_val, app_val)
                {
                    if let Some(&display_id) = app_to_display.get(&app_id) {
                        by_modified_appearance_id.insert(mod_app_id, display_id);
                        by_item_id.entry(item_id).or_insert(display_id);
                        if mod_val == Some(0) {
                            by_item_mod_zero.insert(item_id, display_id);
                        }
                    }
                }
            }
        }

        for (item_id, disp_id) in by_item_mod_zero {
            by_item_id.insert(item_id, disp_id);
        }

        Self {
            build,
            by_modified_appearance_id,
            by_item_id,
        }
    }

    pub fn resolve_display_id(
        &self,
        modified_appearance_id: Option<u32>,
        transmog_item_id: Option<u32>,
        item_id: Option<u32>,
    ) -> Option<u32> {
        if let Some(mid) = modified_appearance_id.filter(|&v| v > 0) {
            if let Some(&d) = self.by_modified_appearance_id.get(&mid) {
                return Some(d);
            }
        }
        if let Some(tid) = transmog_item_id.filter(|&v| v > 0) {
            if let Some(&d) = self.by_item_id.get(&tid) {
                return Some(d);
            }
        }
        if let Some(iid) = item_id.filter(|&v| v > 0) {
            if let Some(&d) = self.by_item_id.get(&iid) {
                return Some(d);
            }
        }
        None
    }
}

#[derive(Deserialize)]
struct WagoLatestBuild {
    version: String,
}

static APPEARANCE_DB_CACHE: std::sync::OnceLock<RwLock<Option<Arc<AppearanceDb>>>> =
    std::sync::OnceLock::new();

fn db_lock() -> &'static RwLock<Option<Arc<AppearanceDb>>> {
    APPEARANCE_DB_CACHE.get_or_init(|| RwLock::new(None))
}

fn find_latest_cached_build(db2_root: &Path) -> Option<(String, PathBuf, PathBuf)> {
    let entries = std::fs::read_dir(db2_root).ok()?;
    let mut candidates: Vec<(String, PathBuf, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let app = path.join("ItemAppearance.csv");
            let mod_app = path.join("ItemModifiedAppearance.csv");
            if app.is_file() && mod_app.is_file() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    candidates.push((name.to_string(), app, mod_app));
                }
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().next()
}

pub async fn get_or_load_appearance_db(
    client: &Client,
    cache_dir: &Path,
) -> Result<Arc<AppearanceDb>> {
    {
        let guard = db_lock().read().await;
        if let Some(db) = guard.as_ref() {
            return Ok(Arc::clone(db));
        }
    }

    let db2_root = cache_dir.join("db2");
    let _ = std::fs::create_dir_all(&db2_root);

    // Check latest build from wago.tools (fallback to cached build if offline)
    let build = match client
        .get("https://wago.tools/api/builds/wow/latest")
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => resp
            .json::<WagoLatestBuild>()
            .await
            .map(|b| b.version)
            .unwrap_or_else(|_| "12.1.7.71586".to_string()),
        _ => {
            if let Some((cached_build, app_p, mod_p)) = find_latest_cached_build(&db2_root) {
                let app_csv = std::fs::read_to_string(&app_p)?;
                let mod_csv = std::fs::read_to_string(&mod_p)?;
                let db = Arc::new(AppearanceDb::from_csvs(cached_build, &app_csv, &mod_csv));
                *db_lock().write().await = Some(Arc::clone(&db));
                return Ok(db);
            }
            "12.1.7.71586".to_string()
        }
    };

    let build_dir = db2_root.join(&build);
    let _ = std::fs::create_dir_all(&build_dir);
    let app_path = build_dir.join("ItemAppearance.csv");
    let mod_path = build_dir.join("ItemModifiedAppearance.csv");

    if !app_path.is_file() || !mod_path.is_file() {
        let app_url = format!("https://wago.tools/db2/ItemAppearance/csv?build={}", build);
        let mod_url = format!(
            "https://wago.tools/db2/ItemModifiedAppearance/csv?build={}",
            build
        );
        let (r1, r2) = tokio::join!(
            client
                .get(&app_url)
                .timeout(std::time::Duration::from_secs(30))
                .send(),
            client
                .get(&mod_url)
                .timeout(std::time::Duration::from_secs(30))
                .send()
        );
        let app_text = r1
            .map_err(|e| VaultError::Cloud(format!("Wago ItemAppearance fetch failed: {e}")))?
            .error_for_status()
            .map_err(|e| VaultError::Cloud(format!("Wago ItemAppearance status: {e}")))?
            .text()
            .await
            .map_err(|e| VaultError::Cloud(format!("Wago ItemAppearance read failed: {e}")))?;
        let mod_text = r2
            .map_err(|e| {
                VaultError::Cloud(format!("Wago ItemModifiedAppearance fetch failed: {e}"))
            })?
            .error_for_status()
            .map_err(|e| VaultError::Cloud(format!("Wago ItemModifiedAppearance status: {e}")))?
            .text()
            .await
            .map_err(|e| {
                VaultError::Cloud(format!("Wago ItemModifiedAppearance read failed: {e}"))
            })?;

        let tmp1 = build_dir.join("ItemAppearance.csv.tmp");
        let tmp2 = build_dir.join("ItemModifiedAppearance.csv.tmp");
        std::fs::write(&tmp1, &app_text)?;
        std::fs::rename(&tmp1, &app_path)?;
        std::fs::write(&tmp2, &mod_text)?;
        std::fs::rename(&tmp2, &mod_path)?;
    }

    let app_csv = std::fs::read_to_string(&app_path)?;
    let mod_csv = std::fs::read_to_string(&mod_path)?;
    let db = Arc::new(AppearanceDb::from_csvs(build, &app_csv, &mod_csv));
    *db_lock().write().await = Some(Arc::clone(&db));
    Ok(db)
}
