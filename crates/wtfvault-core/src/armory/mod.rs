pub mod db2;
pub mod name_check;
pub mod realms_data;
pub mod title_rarity;
pub mod types;

use crate::armory::db2::{
    armory_slot_to_zam_slot, get_or_load_appearance_db, race_name_to_id, resolve_chr_model_id,
    wow_inv_slot_to_zam_slot, AppearanceDb,
};
use crate::armory::name_check::urlencoding_segment;
use crate::armory::realms_data::normalize_realm_slug;
use crate::armory::title_rarity::match_rarest_titles;
use crate::armory::types::*;
use crate::error::{Result, VaultError};
use reqwest::Client;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::RwLock;

const CHROME_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";

const MOUNTS_RARITY_FALLBACK: &str = include_str!("mounts_rarity_fallback.lua");
const MOUNTS_RARITY_URL: &str =
    "https://raw.githubusercontent.com/sgade/MountsRarity/main/MountsRarity.lua";

const RAIDERIO_FIELDS: &str = concat!(
    "gear,guild,mythic_plus_ranks,mythic_plus_best_runs:all,",
    "mythic_plus_scores_by_season:",
    "season-mn-2:season-mn-1:",
    "season-tww-3:season-tww-2:season-tww-1:",
    "season-df-4:season-df-3:season-df-2:season-df-1:",
    "season-sl-4:season-sl-3:season-sl-2:season-sl-1:",
    "season-bfa-4:season-bfa-3:season-bfa-2:season-bfa-1:",
    "season-7.3.2:season-7.3.0:season-7.2.5:season-7.2.0,",
    "raid_progression:",
    "the-worldcore:the-venomous-abyss:tier-mn-1:sporefall:the-tidebound-grotto:the-unbinding-of-kithix:",
    "manaforge-omega:liberation-of-undermine:nerubar-palace:",
    "amirdrassil-the-dreams-hope:aberrus-the-shadowed-crucible:vault-of-the-incarnates:",
    "sepulcher-of-the-first-ones:sanctum-of-domination:castle-nathria:",
    "nyalotha-the-waking-city:the-eternal-palace:battle-of-dazaralor:uldir:",
    "antorus-the-burning-throne:tomb-of-sargeras:the-nighthold:the-emerald-nightmare"
);

static PROFILE_CACHE: OnceLock<RwLock<HashMap<String, (Instant, ArmoryProfile)>>> = OnceLock::new();
static MOUNTS_RARITY_CACHE: OnceLock<RwLock<Option<Arc<HashMap<u32, f32>>>>> = OnceLock::new();

fn profile_cache() -> &'static RwLock<HashMap<String, (Instant, ArmoryProfile)>> {
    PROFILE_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn mounts_rarity_lock() -> &'static RwLock<Option<Arc<HashMap<u32, f32>>>> {
    MOUNTS_RARITY_CACHE.get_or_init(|| RwLock::new(None))
}

fn build_http_client() -> Result<Client> {
    Client::builder()
        .gzip(true)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| VaultError::Cloud(format!("HTTP client init failed: {e}")))
}

/// Parse sgade/MountsRarity Lua table lines like [221] = 84.123, into HashMap<mount_id, rarity_pct>.
pub fn parse_mounts_rarity_lua(src: &str) -> HashMap<u32, f32> {
    let slice = if let Some(start) = src.find("-- BEGIN DATA retail") {
        let rest = &src[start..];
        if let Some(end) = rest.find("-- END DATA retail") {
            &rest[..end]
        } else {
            rest
        }
    } else {
        src
    };
    let mut map = HashMap::with_capacity(2048);
    for line in slice.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        let Some(end_bracket) = trimmed.find(']') else {
            continue;
        };
        let Ok(mount_id) = trimmed[1..end_bracket].trim().parse::<u32>() else {
            continue;
        };
        let rest = &trimmed[end_bracket + 1..];
        let Some(eq_idx) = rest.find('=') else {
            continue;
        };
        let num_str = rest[eq_idx + 1..]
            .trim()
            .trim_end_matches(',')
            .trim();
        if let Ok(pct) = num_str.parse::<f32>() {
            map.insert(mount_id, pct);
        }
    }
    map
}

pub async fn get_mounts_rarity_map(client: &Client, cache_dir: &Path) -> Arc<HashMap<u32, f32>> {
    {
        let guard = mounts_rarity_lock().read().await;
        if let Some(m) = guard.as_ref() {
            return Arc::clone(m);
        }
    }

    let rarity_path = cache_dir.join("mounts_rarity.lua");
    let _ = std::fs::create_dir_all(cache_dir);

    let fresh_on_disk = rarity_path
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|mt| SystemTime::now().duration_since(mt).ok())
        .map(|age| age < Duration::from_secs(24 * 3600))
        .unwrap_or(false);

    let lua_src = if fresh_on_disk {
        std::fs::read_to_string(&rarity_path).unwrap_or_else(|_| MOUNTS_RARITY_FALLBACK.to_string())
    } else {
        match client
            .get(MOUNTS_RARITY_URL)
            .timeout(Duration::from_secs(10))
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => match resp.text().await {
                Ok(text) if text.len() > 5000 => {
                    let _ = std::fs::write(&rarity_path, &text);
                    text
                }
                _ => std::fs::read_to_string(&rarity_path)
                    .unwrap_or_else(|_| MOUNTS_RARITY_FALLBACK.to_string()),
            },
            _ => std::fs::read_to_string(&rarity_path)
                .unwrap_or_else(|_| MOUNTS_RARITY_FALLBACK.to_string()),
        }
    };

    let parsed = Arc::new(parse_mounts_rarity_lua(&lua_src));
    *mounts_rarity_lock().write().await = Some(Arc::clone(&parsed));
    parsed
}

/// Extract embedded JSON from Blizzard Worldsoul Armory HTML:
/// var characterProfileInitialState = { ... };
pub fn extract_character_profile_initial_state(html: &str) -> Option<Value> {
    let marker = "characterProfileInitialState =";
    let idx = html.find(marker)?;
    let rest = html[idx + marker.len()..].trim_start();
    let mut de = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
    de.next().and_then(|r| r.ok())
}

pub fn expansion_name(id: u8) -> &'static str {
    match id {
        11 => "Midnight",
        10 => "The War Within",
        9 => "Dragonflight",
        8 => "Shadowlands",
        7 => "Battle for Azeroth",
        6 => "Legion",
        _ => "Legacy",
    }
}

pub fn season_slug_to_expansion(slug: &str) -> (u8, String) {
    if let Some(rest) = slug.strip_prefix("season-mn-") {
        (11, format!("Midnight S{}", rest))
    } else if let Some(rest) = slug.strip_prefix("season-tww-") {
        (10, format!("TWW S{}", rest))
    } else if let Some(rest) = slug.strip_prefix("season-df-") {
        (9, format!("DF S{}", rest))
    } else if let Some(rest) = slug.strip_prefix("season-sl-") {
        (8, format!("SL S{}", rest))
    } else if let Some(rest) = slug.strip_prefix("season-bfa-") {
        (7, format!("BfA S{}", rest))
    } else if let Some(rest) = slug.strip_prefix("season-7.") {
        (6, format!("Legion 7.{}", rest))
    } else {
        (0, slug.to_string())
    }
}

pub fn pretty_raid_name(slug: &str) -> String {
    match slug {
        "the-worldcore" => "The Worldcore".to_string(),
        "the-venomous-abyss" => "The Venomous Abyss".to_string(),
        "tier-mn-1" => "Midnight Tier 1".to_string(),
        "sporefall" => "Sporefall".to_string(),
        "the-tidebound-grotto" => "The Tidebound Grotto".to_string(),
        "the-unbinding-of-kithix" => "The Unbinding of Kithix".to_string(),
        "manaforge-omega" => "Manaforge Omega".to_string(),
        "liberation-of-undermine" => "Liberation of Undermine".to_string(),
        "nerubar-palace" => "Nerub-ar Palace".to_string(),
        "amirdrassil-the-dreams-hope" => "Amirdrassil, the Dream's Hope".to_string(),
        "aberrus-the-shadowed-crucible" => "Aberrus, the Shadowed Crucible".to_string(),
        "vault-of-the-incarnates" => "Vault of the Incarnates".to_string(),
        "sepulcher-of-the-first-ones" => "Sepulcher of the First Ones".to_string(),
        "sanctum-of-domination" => "Sanctum of Domination".to_string(),
        "castle-nathria" => "Castle Nathria".to_string(),
        "nyalotha-the-waking-city" => "Ny'alotha, the Waking City".to_string(),
        "the-eternal-palace" => "The Eternal Palace".to_string(),
        "battle-of-dazaralor" => "Battle of Dazar'alor".to_string(),
        "uldir" => "Uldir".to_string(),
        "antorus-the-burning-throne" => "Antorus, the Burning Throne".to_string(),
        "tomb-of-sargeras" => "Tomb of Sargeras".to_string(),
        "the-nighthold" => "The Nighthold".to_string(),
        "the-emerald-nightmare" => "The Emerald Nightmare".to_string(),
        other => other
            .split('-')
            .map(|w| {
                let mut c = w.chars();
                match c.next() {
                    None => String::new(),
                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn parse_rank_bucket(v: Option<&Value>) -> Option<MythicPlusRankBucket> {
    let obj = v?.as_object()?;
    Some(MythicPlusRankBucket {
        world: obj.get("world").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        region: obj.get("region").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        realm: obj.get("realm").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
    })
}

/// Group Raider.IO M+ seasons & raid progression cleanly by expansion (newest first).
pub fn parse_expansion_history(rio: &Value) -> (f64, String, Vec<ExpansionHistory>) {
    let mut by_exp: BTreeMap<u8, ExpansionHistory> = BTreeMap::new();
    let mut current_score = 0.0_f64;
    let mut current_color = "#8E95A5".to_string();

    if let Some(seasons) = rio
        .get("mythic_plus_scores_by_season")
        .and_then(|v| v.as_array())
    {
        for (idx, s) in seasons.iter().enumerate() {
            let slug = s.get("season").and_then(|v| v.as_str()).unwrap_or("");
            if slug.is_empty() {
                continue;
            }
            let score = s
                .get("scores")
                .and_then(|sc| sc.get("all"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let tank = s
                .get("scores")
                .and_then(|sc| sc.get("tank"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let healer = s
                .get("scores")
                .and_then(|sc| sc.get("healer"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let dps = s
                .get("scores")
                .and_then(|sc| sc.get("dps"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let color = s
                .get("segments")
                .and_then(|seg| seg.get("all"))
                .and_then(|a| a.get("color"))
                .and_then(|c| c.as_str())
                .unwrap_or("#8E95A5")
                .to_string();

            if idx == 0 {
                current_score = score;
                current_color = color.clone();
            }

            let (exp_id, label) = season_slug_to_expansion(slug);
            if exp_id == 0 {
                continue;
            }
            let entry = by_exp.entry(exp_id).or_insert_with(|| ExpansionHistory {
                expansion_id: exp_id,
                expansion_name: expansion_name(exp_id).to_string(),
                mp_seasons: Vec::new(),
                raids: Vec::new(),
            });
            entry.mp_seasons.push(SeasonScore {
                slug: slug.to_string(),
                label,
                score,
                color,
                tank,
                healer,
                dps,
            });
        }
    }

    if let Some(raids) = rio.get("raid_progression").and_then(|v| v.as_object()) {
        for (slug, r) in raids {
            let exp_id = r
                .get("expansion_id")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u8;
            if exp_id == 0 {
                continue;
            }
            let total = r.get("total_bosses").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let normal = r
                .get("normal_bosses_killed")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let heroic = r
                .get("heroic_bosses_killed")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let mythic = r
                .get("mythic_bosses_killed")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let summary = r
                .get("summary")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            let entry = by_exp.entry(exp_id).or_insert_with(|| ExpansionHistory {
                expansion_id: exp_id,
                expansion_name: expansion_name(exp_id).to_string(),
                mp_seasons: Vec::new(),
                raids: Vec::new(),
            });
            entry.raids.push(RaidProgress {
                slug: slug.clone(),
                name: pretty_raid_name(slug),
                summary,
                total_bosses: total,
                normal_killed: normal,
                heroic_killed: heroic,
                mythic_killed: mythic,
            });
        }
    }

    let mut list: Vec<ExpansionHistory> = by_exp.into_values().collect();
    list.sort_by(|a, b| b.expansion_id.cmp(&a.expansion_id));
    (current_score, current_color, list)
}

fn derive_main_raw_from_avatar(avatar_url: &str) -> Option<String> {
    let base = avatar_url.split('?').next().unwrap_or(avatar_url);
    if base.ends_with("-avatar.jpg") {
        Some(base.replace("-avatar.jpg", "-main-raw.png"))
    } else {
        None
    }
}

pub fn parse_mounts_from_worldsoul_state(
    state: &Value,
    rarity_map: &HashMap<u32, f32>,
    limit: usize,
) -> (Option<u32>, Vec<RareMount>) {
    let Some(mounts_obj) = state.get("mounts") else {
        return (None, Vec::new());
    };
    let collected_count = mounts_obj
        .get("mountsCollected")
        .and_then(|v| v.as_u64())
        .map(|n| n as u32);

    let mut collected: Vec<RareMount> = Vec::new();
    if let Some(arr) = mounts_obj.get("mounts").and_then(|v| v.as_array()) {
        for m in arr {
            let is_collected = m.get("collected").and_then(|v| v.as_bool()).unwrap_or(true);
            if !is_collected {
                continue;
            }
            let Some(id) = m.get("id").and_then(|v| v.as_u64()).map(|n| n as u32) else {
                continue;
            };
            let name = m
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown Mount")
                .to_string();
            let render_url = m
                .get("render")
                .and_then(|r| r.get("url"))
                .and_then(|u| u.as_str())
                .map(String::from);
            if let Some(&pct) = rarity_map.get(&id) {
                collected.push(RareMount {
                    mount_id: id,
                    name,
                    rarity_percent: pct,
                    render_url,
                });
            }
        }
    }

    collected.sort_by(|a, b| {
        a.rarity_percent
            .partial_cmp(&b.rarity_percent)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.cmp(&b.name))
    });
    collected.truncate(limit);
    (collected_count, collected)
}

fn build_3d_config(
    db: Option<&AppearanceDb>,
    race_id: Option<u32>,
    gender_id: Option<u32>,
    class_id: Option<u32>,
    armory_gear: &HashMap<String, (Option<u32>, Option<u32>, Option<u32>, Option<String>)>,
    local_data: Option<&LocalCompanionArmoryData>,
    render_main_raw_url: Option<String>,
    render_bg_url: Option<String>,
    avatar_url: Option<String>,
    armory_url: String,
) -> Option<Character3DConfig> {
    let eff_race_id = local_data.and_then(|l| l.race_id).or(race_id)?;
    let eff_gender_id = local_data
        .and_then(|l| l.sex_id)
        .map(|sex| if sex == 3 { 1 } else { 0 })
        .or(gender_id)
        .unwrap_or(0);
    let chr_model_id = resolve_chr_model_id(eff_race_id, eff_gender_id)?;

    let mut items_by_slot: BTreeMap<u32, u32> = BTreeMap::new();
    let mut source = "armory".to_string();

    if let Some(app_db) = db {
        for (slot_key, (mod_app_id, transmog_id, item_id, inv_type)) in armory_gear {
            if let Some(zam_slot) = armory_slot_to_zam_slot(slot_key, inv_type.as_deref()) {
                if let Some(disp) = app_db.resolve_display_id(*mod_app_id, *transmog_id, *item_id) {
                    items_by_slot.insert(zam_slot, disp);
                }
            }
        }

        if let Some(local) = local_data {
            if !local.equipped_transmog.is_empty() {
                source = "companion_live".to_string();
                for (&wow_slot, entry) in &local.equipped_transmog {
                    if let Some(zam_slot) = wow_inv_slot_to_zam_slot(wow_slot, &entry.equip_loc) {
                        if entry.hidden {
                            items_by_slot.remove(&zam_slot);
                        } else if let Some(disp) = app_db.resolve_display_id(
                            (entry.source_id > 0).then_some(entry.source_id),
                            None,
                            (entry.item_id > 0).then_some(entry.item_id),
                        ) {
                            items_by_slot.insert(zam_slot, disp);
                        }
                    }
                }
            }
        }
    }

    let items: Vec<[u32; 2]> = items_by_slot.into_iter().map(|(s, d)| [s, d]).collect();

    Some(Character3DConfig {
        chr_model_id,
        race_id: eff_race_id,
        gender_id: eff_gender_id,
        class_id: class_id.unwrap_or(0),
        items,
        render_main_raw_url,
        render_bg_url,
        avatar_url,
        armory_url,
        source,
    })
}

/// Fetch complete Armory profile (Raider.IO + Blizzard Worldsoul Armory + Mounts + Rarity + 3D Config)
/// merged with optional local Companion Addon data.
pub async fn fetch_armory_profile(
    region: &str,
    realm: &str,
    name: &str,
    cache_dir: &Path,
    local_data: Option<LocalCompanionArmoryData>,
    force_refresh: bool,
) -> Result<ArmoryProfile> {
    let region_l = region.trim().to_ascii_lowercase();
    let realm_slug = normalize_realm_slug(realm);
    let name_clean = name.trim();
    let name_lower = name_clean.to_lowercase();
    let cache_key = format!("{}::{}::{}", region_l, realm_slug, name_lower);

    if !force_refresh && local_data.is_none() {
        let guard = profile_cache().read().await;
        if let Some((ts, cached)) = guard.get(&cache_key) {
            if ts.elapsed() < Duration::from_secs(300) {
                return Ok(cached.clone());
            }
        }
    }

    let client = build_http_client()?;
    let locale = if region_l == "us" { "en-us" } else { "en-gb" };
    let armory_url = format!(
        "https://worldofwarcraft.blizzard.com/{}/character/{}/{}/{}",
        locale,
        region_l,
        realm_slug,
        urlencoding_segment(&name_lower)
    );
    let worldsoul_profile_url = format!(
        "https://worldofwarcraft.blizzard.com/en-us/worldsoul/{}/armory/character/{}/{}",
        region_l,
        realm_slug,
        urlencoding_segment(&name_lower)
    );
    let worldsoul_mounts_url = format!("{}/collections/mounts", worldsoul_profile_url);
    let raiderio_api_url = format!(
        "https://raider.io/api/v1/characters/profile?region={}&realm={}&name={}&fields={}",
        region_l,
        realm_slug,
        urlencoding_segment(name_clean),
        RAIDERIO_FIELDS
    );
    let raiderio_web_url = format!(
        "https://raider.io/characters/{}/{}/{}",
        region_l,
        realm_slug,
        urlencoding_segment(name_clean)
    );

    let (rio_res, ws_prof_res, ws_mounts_res, rarity_map, db2_res) = tokio::join!(
        async {
            let resp = client.get(&raiderio_api_url).send().await.ok()?;
            if !resp.status().is_success() {
                return None;
            }
            resp.json::<Value>().await.ok()
        },
        async {
            let resp = client
                .get(&worldsoul_profile_url)
                .header(reqwest::header::USER_AGENT, CHROME_UA)
                .send()
                .await
                .ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let html = resp.text().await.ok()?;
            extract_character_profile_initial_state(&html)
        },
        async {
            let resp = client
                .get(&worldsoul_mounts_url)
                .header(reqwest::header::USER_AGENT, CHROME_UA)
                .send()
                .await
                .ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let html = resp.text().await.ok()?;
            extract_character_profile_initial_state(&html)
        },
        get_mounts_rarity_map(&client, cache_dir),
        get_or_load_appearance_db(&client, cache_dir)
    );

    if rio_res.is_none() && ws_prof_res.is_none() && ws_mounts_res.is_none() {
        return Err(VaultError::Cloud(format!(
            "Character '{}' on {} ({}) was not found on Raider.IO or Blizzard Armory.",
            name_clean,
            realm,
            region_l.to_uppercase()
        )));
    }

    let rio = rio_res.as_ref();
    let ws_char = ws_prof_res
        .as_ref()
        .and_then(|v| v.get("character"))
        .or_else(|| ws_mounts_res.as_ref().and_then(|v| v.get("character")));

    let resolved_name = rio
        .and_then(|r| r.get("name"))
        .and_then(|v| v.as_str())
        .or_else(|| ws_char.and_then(|c| c.get("name")).and_then(|v| v.as_str()))
        .unwrap_or(name_clean)
        .to_string();

    let resolved_realm = rio
        .and_then(|r| r.get("realm"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            ws_char
                .and_then(|c| c.get("realm"))
                .and_then(|r| r.get("name"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or(realm)
        .to_string();

    let race = rio
        .and_then(|r| r.get("race"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            ws_char
                .and_then(|c| c.get("race"))
                .and_then(|r| r.get("name"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or("Unknown")
        .to_string();

    let race_id = ws_char
        .and_then(|c| c.get("race"))
        .and_then(|r| r.get("id"))
        .and_then(|v| v.as_u64())
        .map(|n| n as u32)
        .or_else(|| race_name_to_id(&race));

    let class_name = rio
        .and_then(|r| r.get("class"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            ws_char
                .and_then(|c| c.get("class"))
                .and_then(|cl| cl.get("name"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or("Unknown")
        .to_string();

    let class_id = ws_char
        .and_then(|c| c.get("class"))
        .and_then(|cl| cl.get("id"))
        .and_then(|v| v.as_u64())
        .map(|n| n as u32);

    let active_spec = rio
        .and_then(|r| r.get("active_spec_name"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            ws_char
                .and_then(|c| c.get("spec"))
                .and_then(|s| s.get("name"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or("")
        .to_string();

    let active_role = rio
        .and_then(|r| r.get("active_spec_role"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let faction = rio
        .and_then(|r| r.get("faction"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            ws_char
                .and_then(|c| c.get("faction"))
                .and_then(|f| f.get("name"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or("neutral")
        .to_string();

    let gender = rio
        .and_then(|r| r.get("gender"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            ws_char
                .and_then(|c| c.get("gender"))
                .and_then(|g| g.get("name"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or("male")
        .to_string();

    let gender_id = ws_char
        .and_then(|c| c.get("gender"))
        .and_then(|g| g.get("id"))
        .and_then(|v| v.as_u64())
        .map(|n| n as u32)
        .or_else(|| Some(if gender.eq_ignore_ascii_case("female") { 1 } else { 0 }));

    let level = ws_char
        .and_then(|c| c.get("level"))
        .and_then(|v| v.as_u64())
        .map(|n| n as u32);

    let guild_name = rio
        .and_then(|r| r.get("guild"))
        .and_then(|g| g.get("name"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            ws_char
                .and_then(|c| c.get("guild"))
                .and_then(|g| g.get("name"))
                .and_then(|v| v.as_str())
        })
        .map(String::from);

    let guild_realm = rio
        .and_then(|r| r.get("guild"))
        .and_then(|g| g.get("realm"))
        .and_then(|v| v.as_str())
        .map(String::from);

    let item_level_equipped = rio
        .and_then(|r| r.get("gear"))
        .and_then(|g| g.get("item_level_equipped"))
        .and_then(|v| v.as_u64())
        .map(|n| n as u32)
        .or_else(|| {
            ws_char
                .and_then(|c| c.get("averageItemLevel"))
                .and_then(|v| v.as_u64())
                .map(|n| n as u32)
        });

    let item_level_total = rio
        .and_then(|r| r.get("gear"))
        .and_then(|g| g.get("item_level_total"))
        .and_then(|v| v.as_u64())
        .map(|n| n as u32)
        .or(item_level_equipped);

    let achievement_points = local_data
        .as_ref()
        .and_then(|l| l.achievement_points)
        .or_else(|| {
            rio.and_then(|r| r.get("achievement_points"))
                .and_then(|v| v.as_u64())
                .map(|n| n as u32)
        })
        .or_else(|| {
            ws_char
                .and_then(|c| c.get("achievement"))
                .and_then(|v| v.as_u64())
                .map(|n| n as u32)
        });

    let avatar_url = ws_char
        .and_then(|c| c.get("avatar"))
        .and_then(|a| a.get("url"))
        .and_then(|u| u.as_str())
        .or_else(|| {
            ws_char
                .and_then(|c| c.get("media"))
                .and_then(|m| m.get("avatar"))
                .and_then(|a| a.get("url"))
                .and_then(|u| u.as_str())
        })
        .or_else(|| rio.and_then(|r| r.get("thumbnail_url")).and_then(|v| v.as_str()))
        .map(String::from);

    let main_render_url = ws_char
        .and_then(|c| c.get("media"))
        .and_then(|m| m.get("main-raw"))
        .and_then(|mr| mr.get("url"))
        .and_then(|u| u.as_str())
        .map(String::from)
        .or_else(|| avatar_url.as_deref().and_then(derive_main_raw_from_avatar));

    let render_bg_url = ws_char
        .and_then(|c| c.get("render"))
        .and_then(|r| r.get("background"))
        .and_then(|b| b.get("url"))
        .and_then(|u| u.as_str())
        .map(String::from);

    let last_crawled_at = rio
        .and_then(|r| r.get("last_crawled_at"))
        .and_then(|v| v.as_str())
        .map(String::from);

    let mp_ranks = rio.and_then(|r| r.get("mythic_plus_ranks")).map(|rk| MythicPlusRanks {
        overall: parse_rank_bucket(rk.get("overall")),
        class_rank: parse_rank_bucket(rk.get("class")),
        tank: parse_rank_bucket(rk.get("tank")),
        healer: parse_rank_bucket(rk.get("healer")),
        dps: parse_rank_bucket(rk.get("dps")),
    });

    let mut mp_best_runs: Vec<MythicPlusRun> = Vec::new();
    if let Some(runs) = rio
        .and_then(|r| r.get("mythic_plus_best_runs"))
        .and_then(|v| v.as_array())
    {
        for run in runs {
            mp_best_runs.push(MythicPlusRun {
                dungeon: run
                    .get("dungeon")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Dungeon")
                    .to_string(),
                short_name: run
                    .get("short_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                mythic_level: run
                    .get("mythic_level")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32,
                completed_at: run
                    .get("completed_at")
                    .and_then(|v| v.as_str())
                    .map(String::from),
                clear_time_ms: run
                    .get("clear_time_ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0),
                par_time_ms: run
                    .get("par_time_ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0),
                num_keystone_upgrades: run
                    .get("num_keystone_upgrades")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32,
                score: run.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0),
                icon_url: run
                    .get("icon_url")
                    .and_then(|v| v.as_str())
                    .map(String::from),
                url: run.get("url").and_then(|v| v.as_str()).map(String::from),
            });
        }
    }

    let (current_mp_score, current_mp_color, expansion_history) = rio
        .map(parse_expansion_history)
        .unwrap_or_else(|| (0.0, "#8E95A5".to_string(), Vec::new()));

    let mut armory_gear_for_3d: HashMap<
        String,
        (Option<u32>, Option<u32>, Option<u32>, Option<String>),
    > = HashMap::new();
    let mut ws_gear_meta: HashMap<String, (Option<u32>, Option<u32>, Option<String>)> =
        HashMap::new();

    if let Some(ws_gear) = ws_char.and_then(|c| c.get("gear")).and_then(|g| g.as_object()) {
        for (slot_key, item) in ws_gear {
            let item_id = item.get("id").and_then(|v| v.as_u64()).map(|n| n as u32);
            let mod_app_id = item
                .get("modified_appearance_id")
                .and_then(|v| v.as_u64())
                .map(|n| n as u32);
            let transmog_id = item
                .get("transmog")
                .and_then(|t| t.get("item"))
                .and_then(|it| it.get("id"))
                .and_then(|v| v.as_u64())
                .map(|n| n as u32);
            let inv_type = item
                .get("inventory_type")
                .and_then(|it| it.get("type"))
                .and_then(|v| v.as_str())
                .map(String::from);
            ws_gear_meta.insert(
                slot_key.to_ascii_lowercase(),
                (mod_app_id, transmog_id, inv_type.clone()),
            );
            armory_gear_for_3d.insert(
                slot_key.to_ascii_lowercase(),
                (mod_app_id, transmog_id, item_id, inv_type),
            );
        }
    }

    let slot_order = [
        "head", "neck", "shoulder", "back", "chest", "shirt", "tabard", "wrist", "hands",
        "waist", "legs", "feet", "finger1", "finger2", "trinket1", "trinket2", "mainhand",
        "offhand",
    ];
    let mut gear: Vec<GearSlot> = Vec::new();
    if let Some(rio_items) = rio
        .and_then(|r| r.get("gear"))
        .and_then(|g| g.get("items"))
        .and_then(|it| it.as_object())
    {
        for slot in slot_order {
            let Some(item) = rio_items.get(slot) else {
                continue;
            };
            let item_id = item
                .get("item_id")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let ws_key = match slot {
                "hands" => "hand",
                "legs" => "leg",
                "feet" => "foot",
                "mainhand" => "weapon",
                other => other,
            };
            let (mod_app_id, transmog_id, inv_type) = ws_gear_meta
                .get(ws_key)
                .cloned()
                .unwrap_or((None, None, None));

            armory_gear_for_3d
                .entry(ws_key.to_string())
                .or_insert((mod_app_id, transmog_id, Some(item_id), inv_type.clone()));

            let enchants = item
                .get("enchants_detail")
                .and_then(|e| e.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            let gems = item
                .get("gems_detail")
                .and_then(|g| g.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(String::from))
                        .collect()
                })
                .unwrap_or_default();

            gear.push(GearSlot {
                slot: slot.to_string(),
                item_id,
                name: item
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Unknown Item")
                    .to_string(),
                item_level: item
                    .get("item_level")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u32,
                item_quality: item
                    .get("item_quality")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1) as u32,
                icon: item.get("icon").and_then(|v| v.as_str()).map(String::from),
                transmog_item_id: transmog_id,
                modified_appearance_id: mod_app_id,
                inventory_type: inv_type,
                enchants,
                gems,
            });
        }
    }

    let (ws_mounts_count, mut rarest_mounts) = ws_mounts_res
        .as_ref()
        .map(|s| parse_mounts_from_worldsoul_state(s, &rarity_map, 12))
        .unwrap_or((None, Vec::new()));

    let mounts_collected = ws_mounts_count.or_else(|| local_data.as_ref().and_then(|l| l.mount_count));

    if rarest_mounts.is_empty() {
        if let Some(local) = local_data.as_ref() {
            let mut local_mounts: Vec<RareMount> = local
                .collected_mount_ids
                .iter()
                .filter_map(|&id| {
                    rarity_map.get(&id).map(|&pct| RareMount {
                        mount_id: id,
                        name: format!("Mount #{}", id),
                        rarity_percent: pct,
                        render_url: None,
                    })
                })
                .collect();
            local_mounts.sort_by(|a, b| {
                a.rarity_percent
                    .partial_cmp(&b.rarity_percent)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            local_mounts.truncate(12);
            rarest_mounts = local_mounts;
        }
    }

    let ws_active_title = ws_char
        .and_then(|c| c.get("title"))
        .and_then(|t| t.get("name"))
        .and_then(|v| v.as_str())
        .map(String::from);
    let current_title = local_data
        .as_ref()
        .and_then(|l| l.current_title.clone())
        .or(ws_active_title);
    let known_titles = local_data
        .as_ref()
        .map(|l| l.known_titles.as_slice())
        .unwrap_or(&[]);
    let titles_count = if !known_titles.is_empty() {
        Some(known_titles.len() as u32)
    } else {
        None
    };
    let rarest_titles = match_rarest_titles(known_titles, current_title.as_deref(), 12);

    let model_3d = build_3d_config(
        db2_res.as_ref().ok().map(|arc| arc.as_ref()),
        race_id,
        gender_id,
        class_id,
        &armory_gear_for_3d,
        local_data.as_ref(),
        main_render_url.clone(),
        render_bg_url.clone(),
        avatar_url.clone(),
        armory_url.clone(),
    );

    let profile = ArmoryProfile {
        region: region_l,
        realm: resolved_realm,
        realm_slug,
        name: resolved_name,
        level,
        race,
        race_id,
        class_name,
        class_id,
        active_spec,
        active_role,
        faction,
        gender,
        gender_id,
        guild_name,
        guild_realm,
        item_level_equipped,
        item_level_total,
        achievement_points,
        avatar_url,
        main_render_url,
        render_bg_url,
        armory_url,
        raiderio_url: raiderio_web_url,
        wowhead_dressing_room_url: "https://www.wowhead.com/dressing-room".to_string(),
        last_crawled_at,
        current_mp_score,
        current_mp_color,
        mp_ranks,
        mp_best_runs,
        expansion_history,
        gear,
        mounts_collected,
        rarest_mounts,
        titles_count,
        current_title,
        rarest_titles,
        companion_enriched: local_data.is_some(),
        model_3d,
    };

    {
        let mut guard = profile_cache().write().await;
        guard.insert(cache_key, (Instant::now(), profile.clone()));
    }

    Ok(profile)
}

/// Fetch and disk-cache a Wowhead ZamModelViewer asset under cache_dir/zam/subpath.
/// Security: strictly allows only modelviewer/live/... with no path traversal.
pub async fn fetch_zam_asset(cache_dir: &Path, raw_path: &str) -> Result<(Vec<u8>, &'static str)> {
    let clean = raw_path.trim_start_matches('/');
    if !clean.starts_with("modelviewer/live/") || clean.contains("..") || clean.contains('\\') {
        return Err(VaultError::Cloud(format!(
            "Disallowed zam asset path: {}",
            raw_path
        )));
    }

    let mime = guess_zam_mime(clean);
    let cache_file = cache_dir.join("zam").join(clean);
    if cache_file.is_file() {
        if let Ok(bytes) = std::fs::read(&cache_file) {
            return Ok((bytes, mime));
        }
    }

    let url = format!("https://wow.zamimg.com/{}", clean);
    let client = build_http_client()?;
    let resp = client
        .get(&url)
        .header(reqwest::header::USER_AGENT, CHROME_UA)
        .send()
        .await
        .map_err(|e| VaultError::Cloud(format!("zam proxy fetch failed: {e}")))?;

    if !resp.status().is_success() {
        return Err(VaultError::Cloud(format!(
            "zam upstream returned HTTP {} for {}",
            resp.status(),
            clean
        )));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| VaultError::Cloud(format!("zam proxy read failed: {e}")))?
        .to_vec();

    if let Some(parent) = cache_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = cache_file.with_extension("tmp");
    if std::fs::write(&tmp, &bytes).is_ok() {
        let _ = std::fs::rename(&tmp, &cache_file);
    }

    Ok((bytes, mime))
}

fn guess_zam_mime(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".js") {
        "application/javascript; charset=utf-8"
    } else if lower.ends_with(".json") {
        "application/json; charset=utf-8"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".css") {
        "text/css; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::armory::name_check::validate_wow_name;
    use crate::armory::realms_data::{list_realms_for_region, EU_REALMS, US_REALMS};

    #[test]
    fn test_chr_race_model_mapping_midnight_12_1_7() {
        assert_eq!(resolve_chr_model_id(1, 0), Some(1));
        assert_eq!(resolve_chr_model_id(10, 1), Some(20));
        assert_eq!(resolve_chr_model_id(25, 0), Some(47));
        assert_eq!(resolve_chr_model_id(26, 1), Some(48));
        assert_eq!(resolve_chr_model_id(52, 0), Some(89));
        assert_eq!(resolve_chr_model_id(70, 1), Some(89));
        assert_eq!(resolve_chr_model_id(84, 0), Some(195));
        assert_eq!(resolve_chr_model_id(85, 1), Some(196));
        assert_eq!(resolve_chr_model_id(86, 0), Some(200));
        assert_eq!(resolve_chr_model_id(91, 1), Some(201));
        assert_eq!(resolve_chr_model_id(999, 0), None);
    }

    #[test]
    fn test_wago_db2_display_id_lookup() {
        let app_csv = "ID,DisplayType,ItemDisplayInfoID,DefaultIconFileDataID\n100,0,168886,0\n200,0,732040,0\n";
        let mod_csv = "ID,ItemID,ItemAppearanceModifierID,ItemAppearanceID\n5001,162947,0,100\n5002,266097,0,200\n5003,266097,1,100\n";
        let db = AppearanceDb::from_csvs("12.1.7.71586".into(), app_csv, mod_csv);

        assert_eq!(db.resolve_display_id(Some(5003), None, Some(266097)), Some(168886));
        assert_eq!(db.resolve_display_id(None, Some(162947), Some(266097)), Some(168886));
        assert_eq!(db.resolve_display_id(None, None, Some(266097)), Some(732040));
    }

    #[test]
    fn test_mounts_rarity_lua_parsing() {
        let map = parse_mounts_rarity_lua(MOUNTS_RARITY_FALLBACK);
        assert!(map.len() > 1500, "expected >1500 mounts, got {}", map.len());
        assert!(map.get(&6).copied().unwrap_or(0.0) > 10.0);
        assert!(map.get(&8).copied().unwrap_or(100.0) < 1.0);
    }

    #[test]
    fn test_worldsoul_html_initial_state_extraction() {
        let html = r#"<html><head></head><body><script id="character-profile-mount-initial-state">var characterProfileInitialState = {"character":{"level":90,"achievement":21865},"mounts":{"mountsCollected":342,"mounts":[{"id":8,"name":"Swift Zulian Tiger","collected":true}]}}; console.log("ok");</script></body></html>"#;
        let state = extract_character_profile_initial_state(html).expect("should parse JSON");
        let rarity = parse_mounts_rarity_lua("[8] = 0.0001,\n");
        let (count, rarest) = parse_mounts_from_worldsoul_state(&state, &rarity, 5);
        assert_eq!(count, Some(342));
        assert_eq!(rarest.len(), 1);
        assert_eq!(rarest[0].mount_id, 8);
        assert!(rarest[0].rarity_percent < 0.01);
    }

    #[test]
    fn test_raiderio_multi_expansion_grouping() {
        let sample = serde_json::json!({
            "mythic_plus_scores_by_season": [
                { "season": "season-mn-2", "scores": { "all": 3450.5, "tank": 3450.5, "healer": 0, "dps": 0 }, "segments": { "all": { "color": "#ff8000" } } },
                { "season": "season-tww-3", "scores": { "all": 2800.0, "tank": 0, "healer": 0, "dps": 2800.0 }, "segments": { "all": { "color": "#a335ee" } } }
            ],
            "raid_progression": {
                "the-venomous-abyss": { "summary": "8/8 M", "expansion_id": 11, "total_bosses": 8, "normal_bosses_killed": 8, "heroic_bosses_killed": 8, "mythic_bosses_killed": 8 },
                "nerubar-palace": { "summary": "8/8 H", "expansion_id": 10, "total_bosses": 8, "normal_bosses_killed": 8, "heroic_bosses_killed": 8, "mythic_bosses_killed": 0 }
            }
        });
        let (cur, color, history) = parse_expansion_history(&sample);
        assert_eq!(cur, 3450.5);
        assert_eq!(color, "#ff8000");
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].expansion_id, 11);
        assert_eq!(history[0].expansion_name, "Midnight");
        assert_eq!(history[0].mp_seasons.len(), 1);
        assert_eq!(history[0].raids.len(), 1);
        assert_eq!(history[1].expansion_id, 10);
        assert_eq!(history[1].expansion_name, "The War Within");
    }

    #[test]
    fn test_rare_titles_matching() {
        let known = vec![
            LocalTitleEntry { id: 1, name: "the Insane".into() },
            LocalTitleEntry { id: 2, name: "Scarab Lord".into() },
            LocalTitleEntry { id: 3, name: "Famed Slayer of Queen Ansurek".into() },
            LocalTitleEntry { id: 4, name: "Jenkins".into() },
        ];
        let rarest = match_rarest_titles(&known, Some("Gladiator"), 10);
        assert_eq!(rarest[0].name, "Scarab Lord");
        assert_eq!(rarest[1].name, "Famed Slayer of Queen Ansurek");
        assert!(rarest.iter().any(|t| t.name == "Gladiator"));
        assert!(!rarest.iter().any(|t| t.name == "Jenkins"));
    }

    #[test]
    fn test_realm_list_and_slug_normalization() {
        assert_eq!(EU_REALMS.len(), 268);
        assert_eq!(US_REALMS.len(), 246);
        assert_eq!(list_realms_for_region("eu").len(), 268);
        assert_eq!(list_realms_for_region("us").len(), 246);
        assert_eq!(normalize_realm_slug("Tarren Mill"), "tarren-mill");
        assert_eq!(normalize_realm_slug("Mal'Ganis"), "malganis");
        assert_eq!(normalize_realm_slug("Area 52"), "area-52");
        assert_eq!(normalize_realm_slug("Pozzo dell'Eternità"), "pozzo-delleternita");
        assert!(validate_wow_name("Kayle").is_ok());
        assert!(validate_wow_name("A").is_err());
        assert!(validate_wow_name("TooLongCharacterName").is_err());
        assert!(validate_wow_name("Bad 123").is_err());
    }
}
