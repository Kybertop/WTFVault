use crate::lua_parser::parser::LuaValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileFramework {
    AceDb,
    ElvUi,
    Details,
    Plater,
    BigWigs,
    Dbm,
    Cell,
    Generic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedProfileInfo {
    pub root_var: String,
    pub framework: ProfileFramework,
    pub profile_names: Vec<String>,
    pub character_mappings: BTreeMap<String, String>,
    pub namespaces: Vec<String>,
}

pub fn detect_profiles(vars: &BTreeMap<String, LuaValue>) -> Vec<DetectedProfileInfo> {
    let mut results = Vec::new();

    for (var_name, value) in vars {
        let LuaValue::Table(table) = value else {
            continue;
        };

        let mut profile_names = Vec::new();
        let mut character_mappings = BTreeMap::new();
        let mut namespaces = Vec::new();

        if let Some(pk) = table.get_table("profileKeys") {
            for (char_key, prof_val) in &pk.map {
                if let LuaValue::String(s) = prof_val {
                    character_mappings.insert(char_key.clone(), s.clone());
                }
            }
        }

        if let Some(profs) = table.get_table("profiles") {
            profile_names.extend(profs.map.keys().cloned());
        }

        if let Some(ns) = table.get_table("namespaces") {
            namespaces.extend(ns.map.keys().cloned());
        }

        let framework = if var_name == "ElvDB" || var_name == "ElvPrivateDB" {
            ProfileFramework::ElvUi
        } else if var_name == "_detalhes_global" || var_name == "_detalhes_database" {
            ProfileFramework::Details
        } else if var_name == "PlaterDB" {
            ProfileFramework::Plater
        } else if var_name == "BigWigs3DB" {
            ProfileFramework::BigWigs
        } else if var_name.starts_with("DBM_") {
            ProfileFramework::Dbm
        } else if var_name == "CellDB" {
            ProfileFramework::Cell
        } else if table.get_table("profileKeys").is_some() || table.get_table("profiles").is_some() {
            ProfileFramework::AceDb
        } else {
            ProfileFramework::Generic
        };

        if framework != ProfileFramework::Generic || !profile_names.is_empty() || !character_mappings.is_empty() {
            results.push(DetectedProfileInfo {
                root_var: var_name.clone(),
                framework,
                profile_names,
                character_mappings,
                namespaces,
            });
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lua_parser::parse_saved_variables;

    #[test]
    fn detects_acedb_and_elvui_profiles() {
        let src = r#"
MyAddonDB = {
    ["profileKeys"] = {
        ["Kael - Draenor"] = "Raid",
    },
    ["profiles"] = {
        ["Default"] = {},
        ["Raid"] = { ["barWidth"] = 220 },
    },
    ["namespaces"] = {
        ["Minimap"] = {},
    },
}
"#;
        let vars = parse_saved_variables(src).unwrap();
        let detected = detect_profiles(&vars);
        assert_eq!(detected.len(), 1);
        assert_eq!(detected[0].framework, ProfileFramework::AceDb);
        assert_eq!(detected[0].profile_names, vec!["Default", "Raid"]);
        assert_eq!(
            detected[0].character_mappings.get("Kael - Draenor").map(String::as_str),
            Some("Raid")
        );
        assert_eq!(detected[0].namespaces, vec!["Minimap"]);
    }
}
