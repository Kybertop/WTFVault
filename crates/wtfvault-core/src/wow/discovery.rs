use crate::config::AppConfig;
use crate::error::Result;
use crate::lua_parser::parser::{parse_saved_variables, LuaValue};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

pub const KNOWN_FLAVORS: &[(&str, &str)] = &[
    ("_retail_", "Retail (Midnight)"),
    ("_ptr_", "Retail PTR"),
    ("_xptr_", "Retail XPTR"),
    ("_forever_", "WoW Forever"),
    ("_classic_", "Classic Progression"),
    ("_classic_era_", "Classic Era"),
    ("_anniversary_", "Classic Anniversary"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlavorInfo {
    #[serde(default)]
    pub executable: Option<PathBuf>,
    pub id: String,
    pub display_name: String,
    pub path: PathBuf,
    pub account_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedWowInstallation {
    pub path: PathBuf,
    pub source: String,
    pub flavors: Vec<FlavorInfo>,
    pub total_accounts: usize,
    pub companion_addon_installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionIntegrity {
    pub populated: bool,
    pub addon_version: Option<String>,
    pub last_saved_utc: Option<i64>,
    pub client_build: Option<String>,
    pub interface_version: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedVarFileInfo {
    pub name: String,
    pub rel_path: String,
    pub bytes: u64,
    pub modified_utc: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterSummary {
    pub name: String,
    pub realm: String,
    pub class_file: Option<String>,
    pub level: Option<u32>,
    pub spec_name: Option<String>,
    pub faction: Option<String>,
    pub money_copper: Option<u64>,
    pub ilvl_equipped: Option<f32>,
    pub ilvl_overall: Option<f32>,
    pub guild_name: Option<String>,
    pub zone_name: Option<String>,
    pub last_seen_utc: Option<i64>,
    pub saved_vars_count: usize,
    pub character_files: Vec<SavedVarFileInfo>,
    pub total_bytes: u64,
    pub folder_bytes: u64,
    pub last_modified_utc: Option<DateTime<Utc>>,
    pub seen_by_addon: bool,
    pub days_inactive: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountSummary {
    pub flavor: String,
    pub account_id: String,
    pub nickname: Option<String>,
    pub path: PathBuf,
    pub characters: Vec<CharacterSummary>,
    pub account_saved_vars: Vec<SavedVarFileInfo>,
    pub total_saved_vars_count: usize,
    pub total_bytes: u64,
    pub total_money_copper: u64,
    pub companion_integrity: Option<CompanionIntegrity>,
    pub mounto_installed: bool,
    pub mount_collection: Option<Vec<u32>>,
    pub tracker_history: Vec<TrackerRecord>,
    pub mounts: Vec<MountStat>,
    pub instances: Vec<InstanceStat>,
}

pub fn is_excluded_wtf_file(path: &Path) -> bool {
    let name = match path.file_name().and_then(|s| s.to_str()) {
        Some(n) => n,
        None => return true,
    };
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".lua.bak") || lower == "cache.md5" || lower.ends_with(".tmp")
}

pub fn is_mounto_installed(flavor_path: &Path) -> bool {
    let dir = flavor_path.join("Interface/AddOns/Mounto");
    ["Mounto.toc", "Mounto_Mainline.toc"].iter().any(|toc| dir.join(toc).is_file())
}

pub fn is_companion_addon_installed(flavor_path: &Path) -> bool {
    flavor_path
        .join("Interface")
        .join("AddOns")
        .join("WTFVault")
        .join("WTFVault.toc")
        .is_file()
}

fn normalize_wow_root_candidate(raw: &Path) -> PathBuf {
    let trimmed = raw
        .to_string_lossy()
        .trim()
        .trim_matches('"')
        .trim_end_matches(['\\', '/'])
        .to_string();
    let p = PathBuf::from(trimmed);
    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
        if KNOWN_FLAVORS.iter().any(|(f, _)| f.eq_ignore_ascii_case(name)) {
            if let Some(parent) = p.parent() {
                return parent.to_path_buf();
            }
        }
    }
    p
}

#[cfg(target_os = "windows")]
fn query_windows_registry_wow_paths() -> Vec<PathBuf> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let keys = [
        r"HKLM\SOFTWARE\WOW6432Node\Blizzard Entertainment\World of Warcraft",
        r"HKLM\SOFTWARE\Blizzard Entertainment\World of Warcraft",
    ];
    let mut found = Vec::new();
    for key in keys {
        let output = std::process::Command::new("reg")
            .args(["query", key, "/v", "InstallPath"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if let Ok(out) = output {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                for line in text.lines() {
                    if let Some(idx) = line.find("REG_SZ") {
                        let val = line[idx + "REG_SZ".len()..].trim();
                        if !val.is_empty() {
                            found.push(normalize_wow_root_candidate(Path::new(val)));
                        }
                    }
                }
            }
        }
    }
    found
}

#[cfg(not(target_os = "windows"))]
fn query_windows_registry_wow_paths() -> Vec<PathBuf> {
    Vec::new()
}

fn collect_json_paths(val: &serde_json::Value, out: &mut Vec<PathBuf>) {
    match val {
        serde_json::Value::String(s) => {
            if s.to_ascii_lowercase().contains("world of warcraft") {
                out.push(normalize_wow_root_candidate(Path::new(s)));
            } else if s.ends_with("\\Games") || s.ends_with("/Games") || s.ends_with("Program Files (x86)") {
                out.push(PathBuf::from(s).join("World of Warcraft"));
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_json_paths(item, out);
            }
        }
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                if k == "DefaultPath" {
                    if let Some(s) = v.as_str() {
                        out.push(PathBuf::from(s).join("World of Warcraft"));
                    }
                }
                collect_json_paths(v, out);
            }
        }
        _ => {}
    }
}

fn query_battlenet_config_paths() -> Vec<PathBuf> {
    let Ok(appdata) = std::env::var("APPDATA") else {
        return Vec::new();
    };
    let cfg_path = PathBuf::from(appdata)
        .join("Battle.net")
        .join("Battle.net.config");
    let Ok(raw) = std::fs::read_to_string(&cfg_path) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    collect_json_paths(&json, &mut found);
    found
}

fn scan_windows_drive_candidates() -> Vec<PathBuf> {
    let suffixes = [
        r"Program Files (x86)\World of Warcraft",
        r"Program Files\World of Warcraft",
        r"Games\World of Warcraft",
        r"World of Warcraft",
        r"Blizzard\World of Warcraft",
        r"Battle.net\World of Warcraft",
    ];
    let mut out = Vec::new();
    for letter in b'C'..=b'Z' {
        let drive = format!("{}:\\", letter as char);
        let drive_path = PathBuf::from(&drive);
        if !drive_path.exists() {
            continue;
        }
        for suf in &suffixes {
            let p = drive_path.join(suf);
            if p.is_dir() {
                out.push(p);
            }
        }
    }
    out
}

pub fn discover_wow_installations_from_candidates(
    candidates: Vec<(PathBuf, &'static str)>,
) -> Vec<DetectedWowInstallation> {
    let mut seen = HashSet::new();
    let mut results = Vec::new();

    for (raw_path, source) in candidates {
        let path = normalize_wow_root_candidate(&raw_path);
        if !path.is_dir() {
            continue;
        }
        let canonical = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let dedup_key = canonical.to_string_lossy().to_ascii_lowercase();
        if !seen.insert(dedup_key) {
            continue;
        }
        let flavors = discover_flavors(&path);
        if flavors.is_empty() {
            continue;
        }
        let total_accounts = flavors.iter().map(|f| f.account_count).sum();
        let companion_addon_installed = flavors
            .iter()
            .any(|f| is_companion_addon_installed(&f.path));
        results.push(DetectedWowInstallation {
            path,
            source: source.to_string(),
            flavors,
            total_accounts,
            companion_addon_installed,
        });
    }

    results
}

pub fn discover_wow_installations(
    configured_root: Option<&Path>,
) -> Vec<DetectedWowInstallation> {
    let mut candidates: Vec<(PathBuf, &'static str)> = Vec::new();
    if let Some(cfg) = configured_root {
        candidates.push((cfg.to_path_buf(), "configured"));
    }
    for p in query_windows_registry_wow_paths() {
        candidates.push((p, "registry"));
    }
    for p in query_battlenet_config_paths() {
        candidates.push((p, "battlenet_config"));
    }
    for p in scan_windows_drive_candidates() {
        candidates.push((p, "drive_scan"));
    }
    discover_wow_installations_from_candidates(candidates)
}

pub fn detect_wow_install_roots() -> Vec<PathBuf> {
    discover_wow_installations(None)
        .into_iter()
        .map(|i| i.path)
        .collect()
}

pub fn discover_flavors(wow_root: &Path) -> Vec<FlavorInfo> {
    let mut flavors = Vec::new();
    for &(folder, label) in KNOWN_FLAVORS {
        let p = wow_root.join(folder);
        if p.is_dir() && p.join("WTF").is_dir() {
            let acc_dir = p.join("WTF").join("Account");
            let account_count = std::fs::read_dir(&acc_dir)
                .ok()
                .map(|rd| {
                    rd.flatten()
                        .filter(|e| {
                            e.path().is_dir()
                                && e.file_name()
                                    .to_str()
                                    .map(|n| n != "SavedVariables" && !n.starts_with('.'))
                                    .unwrap_or(false)
                        })
                        .count()
                })
                .unwrap_or(0);
            flavors.push(FlavorInfo {
                executable: super::launcher::game_executable(wow_root, folder),
                id: folder.to_string(),
                display_name: label.to_string(),
                path: p,
                account_count,
            });
        }
    }
    flavors
}

pub fn normalize_realm_key(realm: &str) -> String {
    realm
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '\'' && *c != '\u{2019}')
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn char_lookup_key(realm: &str, name: &str) -> String {
    format!("{}::{}", normalize_realm_key(realm), name.trim().to_lowercase())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MountStat {
    pub id: u32,
    pub km: f64,
    pub seconds: u64,
    pub summons: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerRecord {
    pub character: String,
    pub realm: String,
    pub name: String,
    pub kind: String,
    pub last_seen: i64,
    pub visits: u32,
    pub kills: u32,
    pub wipes: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Encounter {
    pub name: String,
    pub killed: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceStat {
    pub encounters: Vec<Encounter>,
    pub character: String,
    pub realm: String,
    pub name: String,
    pub kind: String,
    pub difficulty: String,
    pub progress: u32,
    pub total: u32,
    pub reset: i64,
    pub last_visit: Option<i64>,
}

fn activity(account: &Path, mounto: bool, history: &mut Vec<TrackerRecord>, meta: &mut BTreeMap<String, CompanionCharMeta>) -> (Vec<MountStat>, Vec<InstanceStat>) {
    let load = |name: &str, root: &str| {
        let raw = std::fs::read_to_string(account.join("SavedVariables").join(name)).ok()?;
        match parse_saved_variables(&raw).ok()?.remove(root)? {
            LuaValue::Table(t) => Some(t),
            _ => None,
        }
    };
    let mut mounts = Vec::new();
    if mounto {
        if let Some(db) = load("Mounto.lua","MountoDB") {
            if let Some(records) = db.get_table("stats").and_then(|t| t.get_table("mounts")) {
                for (key,value) in &records.map {
                    let (Ok(id),LuaValue::Table(t)) = (key.parse(),value) else { continue };
                    mounts.push(MountStat { id,
                        km: t.get_number("distance").unwrap_or_default().max(0.0) / 1093.61,
                        seconds: t.get_number("time").unwrap_or_default() as u64,
                        summons: t.get_number("summons").unwrap_or_default() as u64 });
                }
            }
        }
    }
    let mut instances = Vec::new();
    if let Some(db) = load("Super Instance Tracker.lua","SITDB") {
        if let Some(chars) = db.get_table("characters") {
            for (key,value) in &chars.map {
                let (Some((r,n)),LuaValue::Table(t)) = (key.rsplit_once('-'),value) else { continue };
                let name = t.get_str("name").unwrap_or(n);
                let realm = t.get_str("realm").unwrap_or(r);
                let entry = meta.entry(char_lookup_key(realm,name)).or_default();
                let seen = t.get_number("lastSeen").unwrap_or_default() as i64;
                let newer = seen > entry.last_seen_utc.unwrap_or_default();
                if newer || entry.money_copper.is_none() {
                    entry.money_copper = t.get_number("gold").map(|n| n as u64).or(entry.money_copper);
                }
                if newer || entry.level.is_none() {
                    entry.level = t.get_number("level").filter(|n| *n > 0.0).map(|n| n as u32).or(entry.level);
                }
                if newer { entry.last_seen_utc = Some(seen); }
                for bucket in ["instances","encounters"] {
                    let Some(rows) = t.get_table("stats").and_then(|s| s.get_table(bucket)) else {continue};
                    for row in rows.map.values().chain(&rows.array) {
                        let LuaValue::Table(s) = row else {continue};
                        let Some(label) = s.get_str("name") else {continue};
                        history.push(TrackerRecord {
                            character: name.into(), realm: realm.into(), name: label.into(), kind: bucket.into(),
                            last_seen: s.get_number("lastSeen").unwrap_or_default() as i64,
                            visits: s.get_number("visits").unwrap_or_default() as u32,
                            kills: s.get_number("kills").unwrap_or_default() as u32,
                            wipes: s.get_number("wipes").unwrap_or_default() as u32,
                        });
                    }
                }
                let visits = t.get_table("stats").and_then(|s| s.get_table("instances"));
                for (bucket,kind) in [("raids","Raid"), ("dungeons","Dungeon"), ("worldBosses","World boss")] {
                    let Some(entries) = t.get_table(bucket) else {continue};
                    for item in entries.map.values().chain(&entries.array) {
                        let LuaValue::Table(i) = item else {continue};
                        let reset = i.get_number("resetTime").unwrap_or_default() as i64;
                        if reset <= Utc::now().timestamp() {continue}
                        let Some(instance) = i.get_str("name") else {continue};
                        let last_visit = visits.and_then(|v| v.map.values().filter_map(|x| match x {
                            LuaValue::Table(s) if s.get_str("name")==Some(instance) => s.get_number("lastSeen").map(|d| d as i64),
                            _=>None,
                        }).max());
                        let mut encounters = Vec::new();
                        if let Some(rows) = i.get_table("encounters") {
                            let mut indexed: Vec<_> = rows.map.iter().collect();
                            indexed.sort_by_key(|(k,_)| k.parse::<usize>().unwrap_or(usize::MAX));
                            for row in rows.array.iter().chain(indexed.into_iter().map(|(_,v)|v)) {
                                let LuaValue::Table(boss) = row else {continue};
                                if let Some(label) = boss.get_str("name") {
                                    encounters.push(Encounter { name: label.into(), killed: boss.get_bool("killed") });
                                }
                            }
                        }
                        if kind == "World boss" {
                            encounters.push(Encounter {name: instance.into(), killed: Some(true)});
                        }
                        instances.push(InstanceStat {
                            encounters,
                            character:name.into(),realm:realm.into(),name:instance.into(),kind:kind.into(),
                            difficulty:i.get_str("difficultyName").unwrap_or_default().into(),
                            progress:i.get_number("progress").unwrap_or_default() as u32,
                            total:i.get_number("total").unwrap_or_default() as u32, reset,last_visit,
                        });
                    }
                }
            }
        }
    }
    (mounts,instances)
}

fn enrich_from_saved_instances(account_path: &Path, char_meta: &mut BTreeMap<String, CompanionCharMeta>) {
    let si_path = account_path.join("SavedVariables").join("SavedInstances.lua");
    let Ok(raw_bytes) = std::fs::read(&si_path) else {
        return;
    };
    let raw = String::from_utf8_lossy(&raw_bytes);
    let Ok(parsed) = parse_saved_variables(&raw) else {
        return;
    };
    let Some(LuaValue::Table(db)) = parsed.get("SavedInstancesDB") else {
        return;
    };
    let Some(toons) = db.get_table("Toons") else {
        return;
    };
    for (toon_key, val) in &toons.map {
        let LuaValue::Table(t) = val else { continue };
        let Some((char_name, realm_name)) = toon_key.split_once(" - ") else {
            continue;
        };
        let lookup = char_lookup_key(realm_name, char_name);
        let entry = char_meta.entry(lookup).or_default();
        if entry.class_file.is_none() {
            entry.class_file = t.get_str("Class").map(String::from);
        }
        let newer = t.get_number("LastSeen").is_some_and(|s| s as i64 > entry.last_seen_utc.unwrap_or(0));
        if newer || entry.level.is_none() {
            entry.level = t.get_number("Level").filter(|n| *n > 0.0).map(|n| n as u32).or(entry.level);
        }
        if entry.faction.is_none() {
            entry.faction = t.get_str("Faction").map(String::from);
        }
        if newer || entry.money_copper.is_none() {
            entry.money_copper = t.get_number("Money").map(|n| n.max(0.0) as u64).or(entry.money_copper);
        }
        if entry.ilvl_equipped.is_none() {
            entry.ilvl_equipped = t.get_number("ILe").or_else(|| t.get_number("IL")).map(|n| n as f32);
        }
        if entry.ilvl_overall.is_none() {
            entry.ilvl_overall = t.get_number("IL").map(|n| n as f32);
        }
        if entry.zone_name.is_none() {
            entry.zone_name = t.get_str("Zone").map(String::from);
        }
        if newer || entry.last_seen_utc.is_none() {
            entry.last_seen_utc = t.get_number("LastSeen").map(|n| n as i64);
        }
    }
}

fn enrich_from_elvui(account_path: &Path, char_meta: &mut BTreeMap<String, CompanionCharMeta>) {
    let elv_path = account_path.join("SavedVariables").join("ElvUI.lua");
    let Ok(raw_bytes) = std::fs::read(&elv_path) else {
        return;
    };
    let raw = String::from_utf8_lossy(&raw_bytes);
    let Ok(parsed) = parse_saved_variables(&raw) else {
        return;
    };
    let Some(LuaValue::Table(db)) = parsed.get("ElvDB") else {
        return;
    };

    if let Some(gold_tbl) = db.get_table("gold") {
        for (realm_name, realm_val) in &gold_tbl.map {
            let LuaValue::Table(rt) = realm_val else { continue };
            for (char_name, money_val) in &rt.map {
                if let LuaValue::Number(n) = money_val {
                    let lookup = char_lookup_key(realm_name, char_name);
                    let entry = char_meta.entry(lookup).or_default();
                    if entry.money_copper.is_none() {
                        entry.money_copper = Some((*n).max(0.0) as u64);
                    }
                }
            }
        }
    }
    if let Some(class_tbl) = db.get_table("class") {
        for (realm_name, realm_val) in &class_tbl.map {
            let LuaValue::Table(rt) = realm_val else { continue };
            for (char_name, cls_val) in &rt.map {
                if let LuaValue::String(cls) = cls_val {
                    let lookup = char_lookup_key(realm_name, char_name);
                    let entry = char_meta.entry(lookup).or_default();
                    if entry.class_file.is_none() {
                        entry.class_file = Some(cls.clone());
                    }
                }
            }
        }
    }
    if let Some(fac_tbl) = db.get_table("faction") {
        for (realm_name, realm_val) in &fac_tbl.map {
            let LuaValue::Table(rt) = realm_val else { continue };
            for (char_name, fac_val) in &rt.map {
                if let LuaValue::String(fac) = fac_val {
                    let lookup = char_lookup_key(realm_name, char_name);
                    let entry = char_meta.entry(lookup).or_default();
                    if entry.faction.is_none() {
                        entry.faction = Some(fac.clone());
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
struct CompanionCharMeta {
    class_file: Option<String>,
    level: Option<u32>,
    spec_name: Option<String>,
    faction: Option<String>,
    money_copper: Option<u64>,
    ilvl_equipped: Option<f32>,
    ilvl_overall: Option<f32>,
    guild_name: Option<String>,
    zone_name: Option<String>,
    last_seen_utc: Option<i64>,
}

fn read_companion_db(
    collection: &mut Option<Vec<u32>>,
    account_path: &Path,
) -> (Option<CompanionIntegrity>, BTreeMap<String, CompanionCharMeta>) {
    let db_path = account_path.join("SavedVariables").join("WTFVault.lua");
    let raw = match std::fs::read(&db_path).map(|b| String::from_utf8_lossy(&b).into_owned()) {
        Ok(s) => s,
        Err(_) => return (None, BTreeMap::new()),
    };
    let parsed = match parse_saved_variables(&raw) {
        Ok(v) => v,
        Err(_) => return (None, BTreeMap::new()),
    };
    let db = match parsed.get("WTFVaultDB") {
        Some(LuaValue::Table(t)) => t,
        _ => return (None, BTreeMap::new()),
    };

    if let Some(snapshot) = db.get_table("accountCollections") {
        if let Some(ids) = snapshot.get_table("collectedMountIds") {
            let values: Vec<u32> = ids.array.iter().chain(ids.map.values()).filter_map(|value| match value {
                LuaValue::Number(n) if *n > 0.0 => Some(*n as u32),
                _ => None,
            }).collect();
            if snapshot.get_number("mountCount") == Some(values.len() as f64) && !values.is_empty() {
                *collection = Some(values);
            }
        }
    }
    let integrity = db.get_table("integrity").map(|int_tbl| CompanionIntegrity {
        populated: int_tbl.get_bool("populated").unwrap_or(false),
        addon_version: int_tbl.get_str("addonVersion").map(String::from),
        last_saved_utc: int_tbl.get_number("lastSavedUtc").map(|n| n as i64),
        client_build: int_tbl.get_str("clientBuild").map(String::from),
        interface_version: int_tbl.get_number("interfaceVersion").map(|n| n as i64),
    });

    let mut char_meta = BTreeMap::new();
    if let Some(chars_tbl) = db.get_table("characters") {
        for (_k, val) in &chars_tbl.map {
            if let LuaValue::Table(ct) = val {
                let name = ct.get_str("name").unwrap_or_default();
                let realm = ct
                    .get_str("realm")
                    .filter(|s| !s.is_empty())
                    .or_else(|| ct.get_str("normalizedRealm"))
                    .unwrap_or_default();
                if !name.is_empty() && !realm.is_empty() {
                    let lookup = char_lookup_key(realm, name);
                    char_meta.insert(
                        lookup,
                        CompanionCharMeta {
                            class_file: ct.get_str("classFile").map(String::from),
                            level: ct.get_number("level").map(|n| n as u32),
                            spec_name: ct.get_str("specName").map(String::from),
                            faction: ct.get_str("faction").map(String::from),
                            money_copper: ct.get_number("moneyCopper").map(|n| n.max(0.0) as u64),
                            ilvl_equipped: ct.get_number("ilvlEquipped").map(|n| n as f32),
                            ilvl_overall: ct.get_number("ilvlOverall").map(|n| n as f32),
                            guild_name: ct.get_str("guildName").map(String::from),
                            zone_name: ct.get_str("zoneName").map(String::from),
                            last_seen_utc: ct.get_number("lastSeenUtc").map(|n| n as i64),
                        },
                    );
                }
            }
        }
    }

    (integrity, char_meta)
}

fn scan_saved_vars_dir(sv_dir: &Path, rel_prefix: &str) -> Vec<SavedVarFileInfo> {
    let mut files = Vec::new();
    if !sv_dir.is_dir() {
        return files;
    }
    if let Ok(entries) = std::fs::read_dir(sv_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || is_excluded_wtf_file(&path) {
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("lua") {
                continue;
            }
            let name = match path.file_name().and_then(|s| s.to_str()) {
                Some(n) => n.to_string(),
                None => continue,
            };
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let modified_utc = meta.modified().ok().map(DateTime::<Utc>::from);
            files.push(SavedVarFileInfo {
                rel_path: format!("{rel_prefix}/{name}"),
                name,
                bytes: meta.len(),
                modified_utc,
            });
        }
    }
    files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    files
}


fn scan_char_folder_activity(char_path: &Path) -> (u64, Option<DateTime<Utc>>) {
    let mut total = 0u64;
    let mut newest: Option<DateTime<Utc>> = None;
    for entry in walkdir::WalkDir::new(char_path).into_iter().filter_map(|e| e.ok()) {
        if entry.path().is_file() {
            if let Ok(m) = entry.metadata() {
                total += m.len();
                if let Ok(mt) = m.modified() {
                    let dt = DateTime::<Utc>::from(mt);
                    if newest.map(|n| dt > n).unwrap_or(true) {
                        newest = Some(dt);
                    }
                }
            }
        }
    }
    (total, newest)
}

pub fn discover_accounts(
    wow_root: &Path,
    flavor: &str,
    config: &AppConfig,
) -> Result<Vec<AccountSummary>> {
    let accounts_root = wow_root.join(flavor).join("WTF").join("Account");
    if !accounts_root.is_dir() {
        return Ok(Vec::new());
    }

    let mounto_installed = is_mounto_installed(&wow_root.join(flavor));
    let mut accounts = Vec::new();
    for entry in std::fs::read_dir(&accounts_root)?.flatten() {
        let acc_path = entry.path();
        if !acc_path.is_dir() {
            continue;
        }
        let account_id = match acc_path.file_name().and_then(|s| s.to_str()) {
            Some(n) if n != "SavedVariables" && !n.starts_with('.') => n.to_string(),
            _ => continue,
        };

        let mut mount_collection = None;
        let (companion_integrity, mut char_meta) = read_companion_db(&mut mount_collection, &acc_path);
        let companion_keys: HashSet<String> = char_meta.keys().cloned().collect();
        enrich_from_saved_instances(&acc_path, &mut char_meta);
        enrich_from_elvui(&acc_path, &mut char_meta);
        let mut tracker_history = Vec::new();
        let (mounts, mut instances) = activity(&acc_path, mounto_installed, &mut tracker_history, &mut char_meta);
        let account_saved_vars =
            scan_saved_vars_dir(&acc_path.join("SavedVariables"), "SavedVariables");
        let mut total_saved_vars_count = account_saved_vars.len();
        let mut total_bytes: u64 = account_saved_vars.iter().map(|f| f.bytes).sum();

        let mut characters = Vec::new();
        if let Ok(realm_entries) = std::fs::read_dir(&acc_path) {
            for realm_entry in realm_entries.flatten() {
                let realm_path = realm_entry.path();
                if !realm_path.is_dir() {
                    continue;
                }
                let realm_name = match realm_path.file_name().and_then(|s| s.to_str()) {
                    Some(n) if n != "SavedVariables" && !n.starts_with('.') => n.to_string(),
                    _ => continue,
                };
                if let Ok(char_entries) = std::fs::read_dir(&realm_path) {
                    for char_entry in char_entries.flatten() {
                        let char_path = char_entry.path();
                        if !char_path.is_dir() {
                            continue;
                        }
                        let char_name = match char_path.file_name().and_then(|s| s.to_str()) {
                            Some(n) if !n.starts_with('.') => n.to_string(),
                            _ => continue,
                        };
                        let char_sv = scan_saved_vars_dir(
                            &char_path.join("SavedVariables"),
                            &format!("{realm_name}/{char_name}/SavedVariables"),
                        );
                        let char_bytes: u64 = char_sv.iter().map(|f| f.bytes).sum();
                        total_saved_vars_count += char_sv.len();
                        total_bytes += char_bytes;

                        let lookup = char_lookup_key(&realm_name, &char_name);
                        let seen_by_addon = companion_keys.contains(&lookup);
                        let meta = char_meta.get(&lookup).cloned().unwrap_or_default();
                        let (folder_bytes, last_modified_utc) = scan_char_folder_activity(&char_path);
                        let days_inactive = last_modified_utc.map(|dt| {
                            let secs = (Utc::now() - dt).num_seconds().max(0) as u64;
                            secs / 86_400
                        });

                        characters.push(CharacterSummary {
                            name: char_name,
                            realm: realm_name.clone(),
                            class_file: meta.class_file,
                            level: meta.level,
                            spec_name: meta.spec_name,
                            faction: meta.faction,
                            money_copper: meta.money_copper,
                            ilvl_equipped: meta.ilvl_equipped,
                            ilvl_overall: meta.ilvl_overall,
                            guild_name: meta.guild_name,
                            zone_name: meta.zone_name,
                            last_seen_utc: meta.last_seen_utc,
                            saved_vars_count: char_sv.len(),
                            character_files: char_sv,
                            total_bytes: char_bytes,
                            folder_bytes,
                            last_modified_utc,
                            seen_by_addon,
                            days_inactive,
                        });
                    }
                }
            }
        }

        characters.sort_by(|a, b| a.realm.cmp(&b.realm).then(a.name.cmp(&b.name)));

        let total_money_copper: u64 = characters
            .iter()
            .filter_map(|c| c.money_copper)
            .sum();

        instances.retain(|i| characters.iter().any(|ch| char_lookup_key(&ch.realm,&ch.name) == char_lookup_key(&i.realm,&i.character)));
        tracker_history.retain(|i| characters.iter().any(|ch| char_lookup_key(&ch.realm,&ch.name) == char_lookup_key(&i.realm,&i.character)));
        accounts.push(AccountSummary {
            mounto_installed, mount_collection, tracker_history,
            mounts, instances,
            flavor: flavor.to_string(),
            nickname: config.nickname_for(flavor, &account_id).map(String::from),
            account_id,
            path: acc_path,
            characters,
            account_saved_vars,
            total_saved_vars_count,
            total_bytes,
            total_money_copper,
            companion_integrity,
        });
    }

    accounts.sort_by(|a, b| a.account_id.cmp(&b.account_id));
    Ok(accounts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn forever_accounts_require_a_real_mounto_installation() {
        let root = tempdir().unwrap();
        let game = root.path().join("_forever_");
        let account = game.join("WTF/Account/TEST");
        std::fs::create_dir_all(account.join("Realm/Hero/SavedVariables")).unwrap();
        std::fs::create_dir_all(account.join("SavedVariables")).unwrap();
        std::fs::write(account.join("SavedVariables/Mounto.lua"), "MountoDB={}").unwrap();
        let backup = game.join("Interface/AddOns/Mounto_Backup");
        std::fs::create_dir_all(&backup).unwrap();
        std::fs::write(backup.join("Mounto.toc"), "## Title: Mounto").unwrap();
        let scan = || discover_accounts(root.path(), "_forever_", &Default::default()).unwrap().remove(0);
        assert_eq!(discover_flavors(root.path())[0].id, "_forever_");
        assert_eq!(scan().characters.len(), 1);
        assert!(!scan().mounto_installed);
        std::fs::rename(backup,game.join("Interface/AddOns/Mounto")).unwrap();
        assert!(scan().mounto_installed);
    }

    #[test]
    fn boss_status_history_and_collection_are_distinct() {
        let root = tempdir().unwrap();
        let account = root.path().join("_retail_/WTF/Account/TEST");
        std::fs::create_dir_all(account.join("Realm/Hero/SavedVariables")).unwrap();
        let sv = account.join("SavedVariables");
        std::fs::create_dir_all(&sv).unwrap();
        std::fs::write(sv.join("WTFVault.lua"), "WTFVaultDB={accountCollections={mountCount=1,collectedMountIds={363}}}").unwrap();
        std::fs::write(sv.join("Super Instance Tracker.lua"), r#"SITDB={characters={["Realm-Hero"]={
            stats={instances={[1]={name="Keep",visits=5,lastSeen=123}},encounters={[2]={name="King",kills=4,wipes=1}}},
            raids={active={resetTime=4102444800,name="Keep",total=3,progress=1,encounters={
                {name="King",killed=true},{name="Queen",killed=false},{name="Prince"}}},
                expired={resetTime=1,name="Old"}}
        }}}"#).unwrap();
        let acc = discover_accounts(root.path(), "_retail_", &Default::default()).unwrap().remove(0);
        assert_eq!(acc.mount_collection, Some(vec![363]));
        assert_eq!(acc.instances.len(), 1);
        assert_eq!(acc.instances[0].encounters.iter().map(|b| b.killed).collect::<Vec<_>>(), vec![Some(true),Some(false),None]);
        assert_eq!(acc.tracker_history.len(), 2);
        assert_eq!(acc.instances[0].last_visit, Some(123));
    }

    #[test]
    fn discovers_and_deduplicates_wow_roots_with_addon_status() {
        let dir = tempdir().unwrap();
        let wow1 = dir.path().join("WoW1");
        std::fs::create_dir_all(wow1.join("_retail_/WTF/Account/111#1")).unwrap();
        std::fs::create_dir_all(wow1.join("_retail_/Interface/AddOns/WTFVault")).unwrap();
        std::fs::write(wow1.join("_retail_/Interface/AddOns/WTFVault/WTFVault.toc"), "## Interface: 120107").unwrap();

        let wow2 = dir.path().join("WoW2");
        std::fs::create_dir_all(wow2.join("_retail_/WTF/Account/222#1")).unwrap();

        let found = discover_wow_installations_from_candidates(vec![
            (wow1.join("_retail_"), "registry"),
            (wow1.clone(), "drive_scan"),
            (wow2.clone(), "battlenet_config"),
        ]);

        assert_eq!(found.len(), 2);
        assert_eq!(found[0].source, "registry");
        assert!(found[0].companion_addon_installed);
        assert_eq!(found[0].total_accounts, 1);
        assert_eq!(found[1].source, "battlenet_config");
        assert!(!found[1].companion_addon_installed);
    }

    #[test]
    fn normalizes_realm_names_and_enriches_from_saved_instances_and_elvui() {
        let dir = tempfile::tempdir().unwrap();
        let wow_root = dir.path();
        let acc = wow_root
            .join("_retail_")
            .join("WTF")
            .join("Account")
            .join("467161687#1");
        let sv = acc.join("SavedVariables");
        std::fs::create_dir_all(&sv).unwrap();
        std::fs::create_dir_all(acc.join("Tarren Mill").join("Yoyoyu")).unwrap();
        std::fs::create_dir_all(acc.join("Outland").join("Twinkypie")).unwrap();

        // Companion addon writes normalized realm "TarrenMill" (no space)
        std::fs::write(
            sv.join("WTFVault.lua"),
            r#"WTFVaultDB = {
                ["characters"] = {
                    ["TarrenMill-Yoyoyu"] = {
                        ["name"] = "Yoyoyu",
                        ["realm"] = "TarrenMill",
                        ["classFile"] = "PALADIN",
                        ["level"] = 80,
                        ["faction"] = "Horde",
                        ["moneyCopper"] = 15451770,
                        ["ilvlEquipped"] = 102,
                        ["ilvlOverall"] = 102,
                    },
                },
            }"#,
        )
        .unwrap();

        // SavedInstances fallback for Twinkypie - Outland (not yet in WTFVaultDB)
        std::fs::write(
            sv.join("SavedInstances.lua"),
            r#"SavedInstancesDB = {
                ["Toons"] = {
                    ["Twinkypie - Outland"] = {
                        ["Class"] = "MONK",
                        ["Level"] = 70,
                        ["Faction"] = "Alliance",
                        ["IL"] = 480,
                        ["ILe"] = 476.5,
                        ["Money"] = 2500000,
                        ["Zone"] = "Stormwind City",
                    },
                },
            }"#,
        )
        .unwrap();

        let cfg = AppConfig::default();
        let accounts = discover_accounts(wow_root, "_retail_", &cfg).unwrap();
        assert_eq!(accounts.len(), 1);
        let a = &accounts[0];
        assert_eq!(a.total_money_copper, 15451770 + 2500000);

        let yoyo = a.characters.iter().find(|c| c.name == "Yoyoyu").unwrap();
        assert_eq!(yoyo.realm, "Tarren Mill");
        assert_eq!(yoyo.level, Some(80));
        assert_eq!(yoyo.class_file.as_deref(), Some("PALADIN"));
        assert_eq!(yoyo.money_copper, Some(15451770));
        assert_eq!(yoyo.ilvl_equipped, Some(102.0));
        assert!(yoyo.seen_by_addon);

        let twink = a.characters.iter().find(|c| c.name == "Twinkypie").unwrap();
        assert_eq!(twink.level, Some(70));
        assert_eq!(twink.class_file.as_deref(), Some("MONK"));
        assert_eq!(twink.faction.as_deref(), Some("Alliance"));
        assert_eq!(twink.money_copper, Some(2500000));
        assert!(!twink.seen_by_addon);
    }
}

/// Read live Armory enrichment data (raceId, sexId, achievementPoints, collectedMountIds,
/// knownTitles, currentTitle, equippedTransmog) from Companion Addon v0.2.3+ WTFVault.lua.
pub fn read_companion_armory_data(
    wow_root: &Path,
    realm: &str,
    char_name: &str,
) -> Option<crate::armory::types::LocalCompanionArmoryData> {
    use crate::armory::types::{LocalCompanionArmoryData, LocalTitleEntry, LocalTransmogSlot};
    use std::collections::HashMap;

    let target_key = char_lookup_key(realm, char_name);
    let accounts_dir = wow_root.join("_retail_").join("WTF").join("Account");
    let entries = std::fs::read_dir(&accounts_dir).ok()?;

    for entry in entries.flatten() {
        let acc_path = entry.path();
        if !acc_path.is_dir() {
            continue;
        }
        let db_path = acc_path.join("SavedVariables").join("WTFVault.lua");
        let Ok(raw_bytes) = std::fs::read(&db_path) else {
            continue;
        };
        let raw = String::from_utf8_lossy(&raw_bytes);
        let Ok(parsed) = parse_saved_variables(&raw) else {
            continue;
        };
        let Some(LuaValue::Table(db)) = parsed.get("WTFVaultDB") else {
            continue;
        };

        let mut account_mounts: Vec<u32> = Vec::new();
        let mut account_mount_count: Option<u32> = None;
        if let Some(col) = db.get_table("accountCollections") {
            account_mount_count = col.get_number("mountCount").map(|n| n as u32);
            if let Some(m_tbl) = col.get_table("collectedMountIds") {
                for v in &m_tbl.array {
                    if let LuaValue::Number(n) = v {
                        account_mounts.push(*n as u32);
                    }
                }
                for v in m_tbl.map.values() {
                    if let LuaValue::Number(n) = v {
                        account_mounts.push(*n as u32);
                    }
                }
            }
        }

        let Some(chars_tbl) = db.get_table("characters") else {
            continue;
        };
        for val in chars_tbl.map.values() {
            let LuaValue::Table(ct) = val else { continue };
            let name = ct.get_str("name").unwrap_or_default();
            let r = ct
                .get_str("realm")
                .filter(|s| !s.is_empty())
                .or_else(|| ct.get_str("normalizedRealm"))
                .unwrap_or_default();
            if name.is_empty() || r.is_empty() {
                continue;
            }
            if char_lookup_key(r, name) != target_key {
                continue;
            }

            let race_id = ct.get_number("raceId").map(|n| n as u32).filter(|&v| v > 0);
            let sex_id = ct.get_number("sexId").map(|n| n as u32).filter(|&v| v > 0);
            let achievement_points = ct
                .get_number("achievementPoints")
                .map(|n| n as u32)
                .filter(|&v| v > 0);
            let mount_count = ct
                .get_number("mountCount")
                .map(|n| n as u32)
                .or(account_mount_count);
            let current_title = ct.get_str("currentTitle").map(String::from);

            let mut known_titles: Vec<LocalTitleEntry> = Vec::new();
            if let Some(t_tbl) = ct.get_table("knownTitles") {
                for v in t_tbl.array.iter().chain(t_tbl.map.values()) {
                    if let LuaValue::Table(te) = v {
                        let id = te.get_number("id").unwrap_or(0.0) as u32;
                        if let Some(tn) = te.get_str("name") {
                            if !tn.trim().is_empty() {
                                known_titles.push(LocalTitleEntry {
                                    id,
                                    name: tn.trim().to_string(),
                                });
                            }
                        }
                    }
                }
            }

            let mut equipped_transmog: HashMap<u32, LocalTransmogSlot> = HashMap::new();
            if let Some(eq_tbl) = ct.get_table("equippedTransmog") {
                for (k, v) in &eq_tbl.map {
                    let Ok(slot_id) = k.parse::<u32>() else { continue };
                    if let LuaValue::Table(se) = v {
                        equipped_transmog.insert(
                            slot_id,
                            LocalTransmogSlot {
                                item_id: se.get_number("itemID").unwrap_or(0.0) as u32,
                                source_id: se.get_number("sourceID").unwrap_or(0.0) as u32,
                                hidden: se.get_bool("hidden").unwrap_or(false),
                                equip_loc: se.get_str("equipLoc").unwrap_or("").to_string(),
                            },
                        );
                    }
                }
            }

            return Some(LocalCompanionArmoryData {
                race_id,
                sex_id,
                achievement_points,
                mount_count,
                collected_mount_ids: account_mounts,
                current_title,
                known_titles,
                equipped_transmog,
            });
        }
    }

    None
}
