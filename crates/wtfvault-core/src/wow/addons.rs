use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AddOnClassification {
    Public,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddOnInfo {
    pub folder_name: String,
    pub title: String,
    pub version: Option<String>,
    pub author: Option<String>,
    pub interface: Option<String>,
    pub curse_project_id: Option<String>,
    pub wago_id: Option<String>,
    pub saved_variables: Vec<String>,
    pub saved_variables_per_character: Vec<String>,
    pub classification: AddOnClassification,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AddOnsScanResult {
    pub addons: Vec<AddOnInfo>,
    pub custom_media_paths: Vec<PathBuf>,
}

fn find_toc_file(addon_dir: &Path, folder_name: &str) -> Option<PathBuf> {
    let candidates = [
        format!("{folder_name}_Mainline.toc"),
        format!("{folder_name}-Mainline.toc"),
        format!("{folder_name}.toc"),
    ];
    for c in candidates {
        let p = addon_dir.join(&c);
        if p.is_file() {
            return Some(p);
        }
    }
    std::fs::read_dir(addon_dir).ok()?.find_map(|entry| {
        let path = entry.ok()?.path();
        if path.extension().and_then(|e| e.to_str()) == Some("toc") {
            Some(path)
        } else {
            None
        }
    })
}

fn parse_csv_field(val: &str) -> Vec<String> {
    val.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

fn strip_wow_color_codes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '|' && i + 1 < chars.len() {
            match chars[i + 1] {
                'c' if i + 9 < chars.len() => {
                    i += 10;
                    continue;
                }
                'r' => {
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out.trim().to_string()
}

fn dir_size(path: &Path) -> u64 {
    WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

pub fn scan_addons_dir(flavor_root: &Path) -> AddOnsScanResult {
    let interface_dir = flavor_root.join("Interface");
    let addons_dir = interface_dir.join("AddOns");
    let mut result = AddOnsScanResult::default();

    if addons_dir.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&addons_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let folder_name = match path.file_name().and_then(|s| s.to_str()) {
                    Some(n) if !n.starts_with('.') => n.to_string(),
                    _ => continue,
                };
                let mut info = AddOnInfo {
                    folder_name: folder_name.clone(),
                    title: folder_name.clone(),
                    version: None,
                    author: None,
                    interface: None,
                    curse_project_id: None,
                    wago_id: None,
                    saved_variables: vec![],
                    saved_variables_per_character: vec![],
                    classification: AddOnClassification::Custom,
                    total_bytes: dir_size(&path),
                };

                if let Some(toc_path) = find_toc_file(&path, &folder_name) {
                    if let Ok(raw) = std::fs::read_to_string(&toc_path) {
                        for line in raw.lines() {
                            let trimmed = line.trim_start_matches('﻿').trim();
                            if !trimmed.starts_with("##") {
                                continue;
                            }
                            let body = trimmed.trim_start_matches("##").trim();
                            if let Some((k, v)) = body.split_once(':') {
                                let key = k.trim();
                                let val = v.trim();
                                if val.is_empty() {
                                    continue;
                                }
                                match key {
                                    "Title" => info.title = strip_wow_color_codes(val),
                                    "Version" => info.version = Some(val.to_string()),
                                    "Author" => info.author = Some(val.to_string()),
                                    "Interface" => info.interface = Some(val.to_string()),
                                    "X-Curse-Project-ID" => {
                                        info.curse_project_id = Some(val.to_string())
                                    }
                                    "X-Wago-ID" => info.wago_id = Some(val.to_string()),
                                    "SavedVariables" => {
                                        info.saved_variables = parse_csv_field(val)
                                    }
                                    "SavedVariablesPerCharacter" => {
                                        info.saved_variables_per_character = parse_csv_field(val)
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }

                if info.curse_project_id.is_some() || info.wago_id.is_some() {
                    info.classification = AddOnClassification::Public;
                }
                result.addons.push(info);
            }
        }
    }

    result
        .addons
        .sort_by(|a, b| a.folder_name.to_lowercase().cmp(&b.folder_name.to_lowercase()));

    for custom_sub in ["Fonts", "Icons", "SharedMedia"] {
        let p = interface_dir.join(custom_sub);
        if p.is_dir() {
            result.custom_media_paths.push(p);
        }
    }

    result
}
