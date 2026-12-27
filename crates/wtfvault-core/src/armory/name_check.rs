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

// Raider.IO uses HTTP 400 for both invalid queries and missing characters.
// Only the explicit missing-character response is a usable negative result.
fn missing_profile(code: u16, json: &Value) -> bool {
    matches!(code, 400 | 404)
        && json["message"].as_str() == Some("Could not find requested character")
}

fn classify(armory: Option<u16>, missing: bool) -> NameAvailability {
    match armory {
        Some(200) => NameAvailability::Taken,
        Some(404) if missing => NameAvailability::LikelyAvailable,
        Some(404) => NameAvailability::NotIndexed,
        _ if missing => NameAvailability::NotIndexed,
        _ => NameAvailability::Error,
    }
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

    let mut result = NameCheckResult {
        region: region_l.clone(),
        realm_name: realm.name.clone(),
        realm_slug: realm_slug.clone(),
        name: name.to_string(),
        status: NameAvailability::Error,
        source: "raiderio".into(),
        character_class: None,
        character_race: None,
        character_level: None,
        guild: None,
        armory_url,
        raiderio_url,
        latency_ms: 0,
        error_message: None,
    };
    let mut missing = false;
    let rio = client.get("https://raider.io/api/v1/characters/profile")
        .query(&[("region", region_l.as_str()), ("realm", realm_slug.as_str()),
            ("name", name), ("fields", "guild")])
        .timeout(Duration::from_secs(8)).send().await;
    if let Ok(resp) = rio {
        let code = resp.status().as_u16();
        if let Ok(json) = resp.json::<Value>().await {
            if code == 200 && json["name"].as_str().is_some_and(|n| n.to_lowercase() == name_lower) {
                result.status = NameAvailability::Taken;
                result.character_class = json["class"].as_str().map(String::from);
                result.character_race = json["race"].as_str().map(String::from);
                result.guild = json["guild"]["name"].as_str().map(String::from);
                result.latency_ms = started.elapsed().as_millis() as u64;
                return result;
            }
            missing = missing_profile(code, &json);
        }
    }

    // Armory can still find a profile even when Raider.IO has never seen it.
    let url = build_worldsoul_url(&region_l, &realm_slug, &name_lower);
    let mut status = None;
    if let Ok(_permit) = blizz_sem.acquire().await {
        for attempt in 0..2 {
            let response = client.head(&url)
                .header(reqwest::header::USER_AGENT, CHROME_UA)
                .timeout(Duration::from_secs(8)).send().await;
            status = response.ok().and_then(|r| {
                // A redirect to a generic landing page does not identify a character.
                (r.url().as_str().trim_end_matches('/') == url)
                    .then_some(r.status().as_u16())
            });
            if status.is_some() || missing || attempt > 0 { break; }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
    result.status = classify(status, missing);
    result.source = match result.status {
        NameAvailability::NotIndexed if missing => "raiderio",
        NameAvailability::LikelyAvailable => "both",
        _ => "blizzard_armory",
    }.into();
    if result.status == NameAvailability::Error {
        result.error_message = Some(match status {
            Some(429) => "Too many requests. Retry later.",
            _ => "Profile services unavailable. Retry later.",
        }.into());
    }
    result.latency_ms = started.elapsed().as_millis() as u64;
    result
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
    let catalog = crate::armory::realms_data::list_realms_for_region(region);
    let mut seen = std::collections::HashSet::new();
    let realms: Vec<_> = realms.into_iter()
        .filter_map(|r| catalog.iter().find(|x| x.slug == r.slug && x.region.eq_ignore_ascii_case(region)).cloned())
        .filter(|r| seen.insert(r.slug.clone()))
        .collect();
    if realms.is_empty() { return Err("Select a valid Retail realm.".into()); }
    let client = Client::builder()
        .gzip(true)
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

    let blizz_sem = Arc::new(Semaphore::new(3));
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
    .buffer_unordered(4)
    .collect()
    .await;

    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_invalid_realms_from_missing_profiles() {
        let absent = serde_json::json!({"message":"Could not find requested character"});
        assert!(missing_profile(400, &absent));
        assert!(!missing_profile(500, &absent));
        assert!(!missing_profile(400, &serde_json::json!({"message":"Invalid realm"})));
        assert!(!missing_profile(400, &Value::Null));
    }

    #[test]
    fn server_errors_never_mean_available() {
        use NameAvailability::*;
        for code in [None, Some(500), Some(429), Some(403), Some(503)] {
            assert_eq!(classify(code, true), NotIndexed);
            assert_eq!(classify(code, false), Error);
        }
        assert_eq!(classify(Some(200), true), Taken);
        assert_eq!(classify(Some(404), false), NotIndexed);
        assert_eq!(classify(Some(404), true), LikelyAvailable);
    }
}
