use crate::auction::types::WowTokenPrices;
use crate::error::{Result, VaultError};
use chrono::Utc;
use reqwest::Client;
use serde_json::Value;

const WOWTOKEN_APP_URL: &str = "https://data.wowtoken.app/v2/current/retail.json";

/// Parses the JSON payload from `https://data.wowtoken.app/v2/current/retail.json`.
/// Format: `{"eu": ["2026-12-21T08:35:30+00:00", 496925], "us": ["2026-12-21T08:37:30+00:00", 339966], ...}`
pub fn parse_wowtoken_app_json(body: &str, now_unix: i64) -> Result<WowTokenPrices> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| VaultError::Auction(format!("Failed to parse WoW Token JSON: {e}")))?;

    let parse_region = |key: &str| -> (Option<u64>, Option<String>) {
        let Some(arr) = v.get(key).and_then(|x| x.as_array()) else {
            return (None, None);
        };
        let ts = arr.first().and_then(|x| x.as_str()).map(|s| s.to_string());
        let gold = arr.get(1).and_then(|x| x.as_u64());
        (gold, ts)
    };

    let (eu_gold, eu_updated_utc) = parse_region("eu");
    let (us_gold, us_updated_utc) = parse_region("us");

    if eu_gold.is_none() && us_gold.is_none() {
        return Err(VaultError::Auction(
            "WoW Token payload did not contain EU or US prices".into(),
        ));
    }

    Ok(WowTokenPrices {
        eu_gold,
        eu_updated_utc,
        us_gold,
        us_updated_utc,
        fetched_at_unix: now_unix,
    })
}

pub async fn fetch_live_wow_token(client: &Client) -> Result<WowTokenPrices> {
    let resp = client
        .get(WOWTOKEN_APP_URL)
        .header("User-Agent", "WTFVault/0.3.5")
        .timeout(std::time::Duration::from_secs(12))
        .send()
        .await
        .map_err(|e| VaultError::Auction(format!("WoW Token request failed: {e}")))?;

    if !resp.status().is_success() {
        return Err(VaultError::Auction(format!(
            "WoW Token API returned HTTP {}",
            resp.status()
        )));
    }

    let body = resp
        .text()
        .await
        .map_err(|e| VaultError::Auction(format!("Failed to read WoW Token body: {e}")))?;

    parse_wowtoken_app_json(&body, Utc::now().timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_live_wowtoken_app_payload() {
        let sample = r#"{"kr": ["2026-12-21T08:35:52+00:00", 323688], "eu": ["2026-12-21T08:35:30+00:00", 496925], "tw": ["2026-12-21T08:37:30+00:00", 667715], "us": ["2026-12-21T08:37:30+00:00", 339966]}"#;
        let parsed = parse_wowtoken_app_json(sample, 1_797_842_500).unwrap();
        assert_eq!(parsed.eu_gold, Some(496_925));
        assert_eq!(parsed.eu_updated_utc.as_deref(), Some("2026-12-21T08:35:30+00:00"));
        assert_eq!(parsed.us_gold, Some(339_966));
        assert_eq!(parsed.us_updated_utc.as_deref(), Some("2026-12-21T08:37:30+00:00"));
        assert_eq!(parsed.fetched_at_unix, 1_797_842_500);
    }
}
