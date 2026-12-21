use crate::armory::realms_data::{normalize_realm_slug, RealmInfo};
use crate::armory::types::{NameAvailability, NameCheckResult};
use futures::stream::{self, StreamExt};
use reqwest::Client;
use serde_json::Value;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

const CHROME_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";

/// Validate a WoW character name: 2-12 Unicode letters, no spaces or digits.
pub fn validate_wow_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    let count = trimmed.chars().count();
    if count < 2 || count > 12 {
        return Err("WoW character names must be between 2 and 12 letters.".to_string());
    }
    if !trimmed.chars().all(|c| c.is_alphabetic()) {
        return Err("WoW character names can only contain letters (no spaces, digits, or symbols).".to_string());
    }
    Ok(trimmed.to_string())
}

fn build_armory_url(region: &str, realm_slug: &str, name_lower: &str) -> String {
    let locale = if region.eq_ignore_ascii_case("us") { "en-us" } else { "en-gb" };
    format!(
        "https://worldofwarcraft.blizzard.com/{}/character/{}/{}/{}",
        locale,
        region.to_ascii_lowercase(),
        realm_slug,
        urlencoding_segment(name_lower)
    )
}

fn build_worldsoul_url(region: &str, realm_slug: &str, name_lower: &str) -> String {
    format!(
        "https://worldofwarcraft.blizzard.com/en-us/worldsoul/{}/armory/character/{}/{}",
        region.to_ascii_lowercase(),
        realm_slug,
        urlencoding_segment(name_lower)
    )
}

fn build_raiderio_url(region: &str, realm_slug: &str, name: &str) -> String {
    format!(
        "https://raider.io/characters/{}/{}/{}",
        region.to_ascii_lowercase(),
        realm_slug,
        urlencoding_segment(name)
    )
}

pub(crate) fn urlencoding_segment(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

pub async fn check_single_realm(
    client: &Client,
    blizz_sem: &Semaphore,
    region: &str,
    realm: &RealmInfo,
    name: &str,
) -> NameCheckResult {
    let started = Instant::now();
    let region_l = region.to_ascii_lowercase();
    let realm_slug = if realm.slug.is_empty() {
        normalize_realm_slug(&realm.name)
    } else {
        realm.slug.clone()
    };
    let name_lower = name.to_lowercase();
    let armory_url = build_armory_url(&region_l, &realm_slug, &name_lower);
    let raiderio_url = build_raiderio_url(&region_l, &realm_slug, name);

    // Stage 1: Raider.IO GET (~110 ms, rich metadata if found)
    let rio_api = format!(
        "https://raider.io/api/v1/characters/profile?region={}&realm={}&name={}&fields=guild",
        region_l,
        realm_slug,
        urlencoding_segment(name)
    );
    if let Ok(resp) = client
        .get(&rio_api)
        .timeout(Duration::from_secs(8))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(json) = resp.json::<Value>().await {
                let class_name = json.get("class").and_then(|v| v.as_str()).map(String::from);
                let race_name = json.get("race").and_then(|v| v.as_str()).map(String::from);
                let guild = json
                    .get("guild")
                    .and_then(|g| g.get("name"))
                    .and_then(|v| v.as_str())
                    .map(String::from);
                return NameCheckResult {
                    region: region_l,
                    realm_name: realm.name.clone(),
                    realm_slug,
                    name: name.to_string(),
                    status: NameAvailability::Taken,
                    source: "raiderio".to_string(),
                    character_class: class_name,
                    character_race: race_name,
                    character_level: None,
                    guild,
                    armory_url,
                    raiderio_url,
                    latency_ms: started.elapsed().as_millis() as u64,
                    error_message: None,
                };
            }
        }
    }

    // Stage 2: Blizzard Worldsoul Armory HEAD (authoritative for all Lv 10+ characters)
    let _permit = match blizz_sem.acquire().await {
        Ok(p) => p,
        Err(_) => {
            return NameCheckResult {
                region: region_l,
                realm_name: realm.name.clone(),
                realm_slug,
                name: name.to_string(),
                status: NameAvailability::Error,
                source: "blizzard_armory".to_string(),
                character_class: None,
                character_race: None,
                character_level: None,
                guild: None,
                armory_url,
                raiderio_url,
                latency_ms: started.elapsed().as_millis() as u64,
                error_message: Some("Cancelled".to_string()),
            };
        }
    };

    let worldsoul_url = build_worldsoul_url(&region_l, &realm_slug, &name_lower);
    let mut last_err = None;
    for attempt in 0..2 {
        match client
            .head(&worldsoul_url)
            .header(reqwest::header::USER_AGENT, CHROME_UA)
            .timeout(Duration::from_secs(10))
            .send()
            .await
        {
            Ok(resp) => {
                let code = resp.status().as_u16();
                if code == 200 {
                    return NameCheckResult {
                        region: region_l,
                        realm_name: realm.name.clone(),
                        realm_slug,
                        name: name.to_string(),
                        status: NameAvailability::Taken,
                        source: "blizzard_armory".to_string(),
                        character_class: None,
                        character_race: None,
                        character_level: None,
                        guild: None,
                        armory_url,
                        raiderio_url,
                        latency_ms: started.elapsed().as_millis() as u64,
                        error_message: None,
                    };
                } else if code == 404 || code == 500 {
                    return NameCheckResult {
                        region: region_l,
                        realm_name: realm.name.clone(),
                        realm_slug,
                        name: name.to_string(),
                        status: NameAvailability::LikelyAvailable,
                        source: "blizzard_armory".to_string(),
                        character_class: None,
                        character_race: None,
                        character_level: None,
                        guild: None,
                        armory_url,
                        raiderio_url,
                        latency_ms: started.elapsed().as_millis() as u64,
                        error_message: None,
                    };
                } else if code == 429 && attempt == 0 {
                    tokio::time::sleep(Duration::from_millis(600)).await;
                    continue;
                } else {
                    last_err = Some(format!("HTTP {}", code));
                    break;
                }
            }
            Err(e) => {
                last_err = Some(e.to_string());
                if attempt == 0 {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
            }
        }
    }

    NameCheckResult {
        region: region_l,
        realm_name: realm.name.clone(),
        realm_slug,
        name: name.to_string(),
        status: NameAvailability::Error,
        source: "blizzard_armory".to_string(),
        character_class: None,
        character_race: None,
        character_level: None,
        guild: None,
        armory_url,
        raiderio_url,
        latency_ms: started.elapsed().as_millis() as u64,
        error_message: last_err,
    }
}

/// Check character name availability across a list of realms with bounded concurrency.
/// Calls on_result as each realm completes so UI can stream results live.
pub async fn check_character_name_realms<F>(
    region: &str,
    name: &str,
    realms: Vec<RealmInfo>,
    on_result: F,
) -> Result<Vec<NameCheckResult>, String>
where
    F: Fn(&NameCheckResult) + Send + Sync + 'static,
{
    let validated = validate_wow_name(name)?;
    let client = Client::builder()
        .gzip(true)
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

    let blizz_sem = Arc::new(Semaphore::new(6));
    let on_result = Arc::new(on_result);
    let region_owned = region.to_ascii_lowercase();

    let results: Vec<NameCheckResult> = stream::iter(realms.into_iter().map(|realm| {
        let client = client.clone();
        let blizz_sem = Arc::clone(&blizz_sem);
        let region_s = region_owned.clone();
        let name_s = validated.clone();
        let cb = Arc::clone(&on_result);
        async move {
            let res = check_single_realm(&client, &blizz_sem, &region_s, &realm, &name_s).await;
            cb(&res);
            res
        }
    }))
    .buffer_unordered(8)
    .collect()
    .await;

    Ok(results)
}
