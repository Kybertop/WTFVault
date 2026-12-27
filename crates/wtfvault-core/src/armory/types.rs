use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArmoryProfile {
    pub region: String,
    pub realm: String,
    pub realm_slug: String,
    pub name: String,
    pub level: Option<u32>,
    pub race: String,
    pub race_id: Option<u32>,
    pub class_name: String,
    pub class_id: Option<u32>,
    pub active_spec: String,
    pub active_role: String,
    pub faction: String,
    pub gender: String,
    pub gender_id: Option<u32>,
    pub guild_name: Option<String>,
    pub guild_realm: Option<String>,
    pub item_level_equipped: Option<u32>,
    pub item_level_total: Option<u32>,
    pub achievement_points: Option<u32>,
    pub avatar_url: Option<String>,
    pub main_render_url: Option<String>,
    pub render_bg_url: Option<String>,
    pub armory_url: String,
    pub raiderio_url: String,
    pub wowhead_dressing_room_url: String,
    pub last_crawled_at: Option<String>,
    pub current_mp_score: f64,
    pub current_mp_color: String,
    pub mp_ranks: Option<MythicPlusRanks>,
    pub mp_best_runs: Vec<MythicPlusRun>,
    pub expansion_history: Vec<ExpansionHistory>,
    pub gear: Vec<GearSlot>,
    pub mounts_collected: Option<u32>,
    pub rarest_mounts: Vec<RareMount>,
    pub titles_count: Option<u32>,
    pub current_title: Option<String>,
    pub rarest_titles: Vec<RareTitle>,
    pub companion_enriched: bool,
    pub model_3d: Option<Character3DConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MythicPlusRankBucket {
    pub world: u32,
    pub region: u32,
    pub realm: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MythicPlusRanks {
    pub overall: Option<MythicPlusRankBucket>,
    pub class_rank: Option<MythicPlusRankBucket>,
    pub tank: Option<MythicPlusRankBucket>,
    pub healer: Option<MythicPlusRankBucket>,
    pub dps: Option<MythicPlusRankBucket>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MythicPlusRun {
    pub dungeon: String,
    pub short_name: String,
    pub mythic_level: u32,
    pub completed_at: Option<String>,
    pub clear_time_ms: u64,
    pub par_time_ms: u64,
    pub num_keystone_upgrades: u32,
    pub score: f64,
    pub icon_url: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpansionHistory {
    pub expansion_id: u8,
    pub expansion_name: String,
    pub mp_seasons: Vec<SeasonScore>,
    pub raids: Vec<RaidProgress>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeasonScore {
    pub slug: String,
    pub label: String,
    pub score: f64,
    pub color: String,
    pub tank: f64,
    pub healer: f64,
    pub dps: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaidProgress {
    pub slug: String,
    pub name: String,
    pub summary: String,
    pub total_bosses: u32,
    pub normal_killed: u32,
    pub heroic_killed: u32,
    pub mythic_killed: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GearSlot {
    pub slot: String,
    pub item_id: u32,
    pub name: String,
    pub item_level: u32,
    pub item_quality: u32,
    pub icon: Option<String>,
    pub transmog_item_id: Option<u32>,
    pub modified_appearance_id: Option<u32>,
    pub inventory_type: Option<String>,
    pub enchants: Vec<String>,
    pub gems: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RareMount {
    pub mount_id: u32,
    pub name: String,
    pub rarity_percent: f32,
    pub render_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RareTitle {
    pub title_id: u32,
    pub name: String,
    pub rarity_percent: f32,
    pub tier: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Character3DConfig {
    pub chr_model_id: u32,
    pub race_id: u32,
    pub gender_id: u32,
    pub class_id: u32,
    pub items: Vec<[u32; 2]>,
    pub render_main_raw_url: Option<String>,
    pub render_bg_url: Option<String>,
    pub avatar_url: Option<String>,
    pub armory_url: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LocalTransmogSlot {
    pub item_id: u32,
    pub source_id: u32,
    pub hidden: bool,
    pub equip_loc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LocalTitleEntry {
    pub id: u32,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LocalCompanionArmoryData {
    pub race_id: Option<u32>,
    pub sex_id: Option<u32>,
    pub achievement_points: Option<u32>,
    pub mount_count: Option<u32>,
    pub collected_mount_ids: Vec<u32>,
    pub current_title: Option<String>,
    pub known_titles: Vec<LocalTitleEntry>,
    pub equipped_transmog: HashMap<u32, LocalTransmogSlot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NameAvailability {
    Taken,
    LikelyAvailable,
    NotIndexed,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NameCheckResult {
    pub region: String,
    pub realm_name: String,
    pub realm_slug: String,
    pub name: String,
    pub status: NameAvailability,
    pub source: String,
    pub character_class: Option<String>,
    pub character_race: Option<String>,
    pub character_level: Option<u32>,
    pub guild: Option<String>,
    pub armory_url: String,
    pub raiderio_url: String,
    pub latency_ms: u64,
    pub error_message: Option<String>,
}
