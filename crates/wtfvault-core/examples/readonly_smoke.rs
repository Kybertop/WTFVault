use std::path::PathBuf;
use wtfvault_core::config::AppConfig;
use wtfvault_core::lua_parser::{detect_profiles, parse_saved_variables};
use wtfvault_core::wow::addons::scan_addons_dir;
use wtfvault_core::wow::config_wtf::{parse_config_wtf, split_config_wtf};
use wtfvault_core::wow::discovery::{discover_accounts, discover_flavors};

fn main() {
    let wow_root = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)\World of Warcraft"));

    println!("=== WTFVault Read-Only Live Smoke Test ===");
    println!("WoW Root: {}", wow_root.display());

    let cfg = AppConfig::default();
    let flavors = discover_flavors(&wow_root);
    println!("Flavors found: {}", flavors.len());
    for f in &flavors {
        println!("  - {} ({}) -> {} accounts", f.id, f.display_name, f.account_count);

        let cfg_wtf_path = f.path.join("WTF").join("Config.wtf");
        if cfg_wtf_path.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&cfg_wtf_path) {
                let parsed = parse_config_wtf(&raw);
                let split = split_config_wtf(&parsed);
                println!(
                    "    Config.wtf: {} total CVars ({} portable, {} hardware)",
                    parsed.cvars.len(),
                    split.portable.len(),
                    split.hardware.len()
                );
            }
        }

        let addons = scan_addons_dir(&f.path);
        let public_cnt = addons
            .addons
            .iter()
            .filter(|a| a.classification == wtfvault_core::wow::addons::AddOnClassification::Public)
            .count();
        let custom_cnt = addons.addons.len() - public_cnt;
        println!(
            "    AddOns: {} total ({} public manifest, {} custom/local), {} custom media dirs",
            addons.addons.len(),
            public_cnt,
            custom_cnt,
            addons.custom_media_paths.len()
        );

        let accounts = discover_accounts(&wow_root, &f.id, &cfg).unwrap_or_default();
        for acc in accounts {
            println!(
                "    Account {}: {} characters, {} SavedVariables ({} bytes)",
                acc.account_id,
                acc.characters.len(),
                acc.total_saved_vars_count,
                acc.total_bytes
            );

            // Strictly READ-ONLY parse of every account-level SavedVariables/*.lua
            let mut ok_count = 0usize;
            let mut err_files: Vec<(String, String)> = Vec::new();
            let mut profiled_addons = 0usize;

            for sv in &acc.account_saved_vars {
                let full_path = acc.path.join(&sv.rel_path);
                match std::fs::read(&full_path).map(|b| String::from_utf8_lossy(&b).into_owned()) {
                    Ok(content) => match parse_saved_variables(&content) {
                        Ok(vars) => {
                            ok_count += 1;
                            if !detect_profiles(&vars).is_empty() {
                                profiled_addons += 1;
                            }
                        }
                        Err(e) => {
                            err_files.push((sv.name.clone(), e.to_string()));
                        }
                    },
                    Err(e) => {
                        err_files.push((sv.name.clone(), format!("read error: {e}")));
                    }
                }
            }

            println!(
                "      Account SV Lua parse: {}/{} OK ({} with detected profiles)",
                ok_count,
                acc.account_saved_vars.len(),
                profiled_addons
            );
            for (fname, err) in &err_files {
                println!("      PARSE_ERROR {}: {}", fname, err);
            }
        }
    }
}
