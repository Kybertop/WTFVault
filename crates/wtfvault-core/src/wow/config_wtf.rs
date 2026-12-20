use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const BLIZZARD_SYNC_CVARS: &[&str] = &[
    "synchronizeConfig",
    "synchronizeBindings",
    "synchronizeMacros",
    "synchronizeChatFrames",
];

const HARDWARE_CVARS: &[&str] = &[
    "gxAdapter",
    "gxMonitor",
    "gxWindow",
    "gxMaximize",
    "gxFullscreenResolution",
    "gxWindowedResolution",
    "gxRefresh",
    "gxApi",
    "RenderScale",
    "graphicsQuality",
    "raidGraphicsQuality",
    "hwDetect",
    "videoOptionsVersion",
    "RAIDsettingsEnabled",
    "maxFPS",
    "maxFPSBk",
    "vsync",
    "Sound_OutputDriverIndex",
    "Sound_OutputDriverName",
    "Sound_VoiceChatInputDriverIndex",
    "Sound_VoiceChatOutputDriverIndex",
    "accountName",
    "lastCharacterIndex",
    "portal",
    "textLocale",
    "audioLocale",
    "installLocale",
];

pub fn is_hardware_cvar(name: &str) -> bool {
    HARDWARE_CVARS
        .iter()
        .any(|hw| hw.eq_ignore_ascii_case(name))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigWtfData {
    pub cvars: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitConfigWtf {
    pub portable: BTreeMap<String, String>,
    pub hardware: BTreeMap<String, String>,
}

pub fn parse_config_wtf(content: &str) -> ConfigWtfData {
    let mut cvars = BTreeMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let rest = match trimmed.strip_prefix("SET ") {
            Some(r) => r.trim(),
            None => continue,
        };
        let mut parts = rest.splitn(2, char::is_whitespace);
        let key = match parts.next() {
            Some(k) if !k.is_empty() => k.to_string(),
            _ => continue,
        };
        let raw_val = parts.next().unwrap_or("").trim();
        let val = raw_val
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(raw_val)
            .to_string();
        cvars.insert(key, val);
    }
    ConfigWtfData { cvars }
}

pub fn split_config_wtf(data: &ConfigWtfData) -> SplitConfigWtf {
    let mut split = SplitConfigWtf::default();
    for (k, v) in &data.cvars {
        if is_hardware_cvar(k) {
            split.hardware.insert(k.clone(), v.clone());
        } else {
            split.portable.insert(k.clone(), v.clone());
        }
    }
    split
}

pub fn serialize_config_wtf(data: &ConfigWtfData) -> String {
    let mut out = String::new();
    for (k, v) in &data.cvars {
        out.push_str(&format!("SET {k} \"{v}\"\n"));
    }
    out
}

pub fn merge_portable_config_wtf(
    existing_target: Option<&ConfigWtfData>,
    backup: &ConfigWtfData,
) -> ConfigWtfData {
    let backup_split = split_config_wtf(backup);
    let mut merged = BTreeMap::new();

    if let Some(existing) = existing_target {
        let existing_split = split_config_wtf(existing);
        for (k, v) in existing_split.hardware {
            merged.insert(k, v);
        }
    }

    for (k, v) in backup_split.portable {
        merged.insert(k, v);
    }

    ConfigWtfData { cvars: merged }
}

pub fn set_sync_cvars_disabled(data: &mut ConfigWtfData) -> BTreeMap<String, String> {
    let mut previous = BTreeMap::new();
    for &cvar in BLIZZARD_SYNC_CVARS {
        let prev = data
            .cvars
            .get(cvar)
            .cloned()
            .unwrap_or_else(|| "1".to_string());
        previous.insert(cvar.to_string(), prev);
        data.cvars.insert(cvar.to_string(), "0".to_string());
    }
    previous
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_and_merges_portable_vs_hardware_cvars() {
        let pc1 = parse_config_wtf(
            r#"
SET gxAdapter "NVIDIA RTX 4090"
SET gxFullscreenResolution "3840x2160"
SET Sound_OutputDriverName "Headphones PC1"
SET uiScale "0.71"
SET useUiScale "1"
SET Sound_MasterVolume "0.45"
"#,
        );
        let pc2 = parse_config_wtf(
            r#"
SET gxAdapter "AMD Radeon RX 7800 XT"
SET gxFullscreenResolution "2560x1440"
SET Sound_OutputDriverName "Speakers PC2"
SET uiScale "1.0"
"#,
        );

        let split = split_config_wtf(&pc1);
        assert_eq!(split.hardware.len(), 3);
        assert_eq!(split.portable.len(), 3);

        let merged = merge_portable_config_wtf(Some(&pc2), &pc1);
        assert_eq!(
            merged.cvars.get("gxAdapter").map(String::as_str),
            Some("AMD Radeon RX 7800 XT")
        );
        assert_eq!(
            merged.cvars.get("gxFullscreenResolution").map(String::as_str),
            Some("2560x1440")
        );
        assert_eq!(merged.cvars.get("uiScale").map(String::as_str), Some("0.71"));
        assert_eq!(
            merged.cvars.get("Sound_MasterVolume").map(String::as_str),
            Some("0.45")
        );
    }
}
