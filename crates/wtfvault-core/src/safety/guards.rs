use crate::storage::snapshot::{AccountIndexEntry, SnapshotManifest};
use serde::{Deserialize, Serialize};
use sysinfo::{ProcessesToUpdate, System};

pub const WOW_PROCESS_NAMES: &[&str] = &[
    "wow.exe",
    "wowclassic.exe",
    "wowt.exe",
    "wowb.exe",
    "wow-64.exe",
];

pub trait ProcessChecker: Send + Sync {
    fn running_wow_process(&self) -> Option<String>;
}

#[derive(Debug, Default)]
pub struct SysinfoProcessChecker;

impl ProcessChecker for SysinfoProcessChecker {
    fn running_wow_process(&self) -> Option<String> {
        let mut sys = System::new();
        sys.refresh_processes(ProcessesToUpdate::All, true);
        for proc_info in sys.processes().values() {
            let name = proc_info.name().to_string_lossy().to_ascii_lowercase();
            if WOW_PROCESS_NAMES.iter().any(|w| *w == name) {
                return Some(proc_info.name().to_string_lossy().into_owned());
            }
        }
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardAlert {
    pub guard_id: String,
    pub title: String,
    pub reasons: Vec<String>,
    pub local_sv_count: usize,
    pub cloud_sv_count: usize,
    pub local_bytes: u64,
    pub cloud_bytes: u64,
}

pub fn evaluate_empty_account_guard(
    local: &SnapshotManifest,
    cloud: &AccountIndexEntry,
) -> Option<GuardAlert> {
    let mut reasons = Vec::new();

    if cloud.saved_vars_count > 0 && local.saved_vars_count == 0 {
        reasons.push(format!(
            "Local SavedVariables folder is empty or missing (cloud has {} files).",
            cloud.saved_vars_count
        ));
    } else if cloud.saved_vars_count >= 3 {
        let drop_ratio =
            1.0 - (local.saved_vars_count as f64 / cloud.saved_vars_count as f64);
        if drop_ratio > 0.30 {
            reasons.push(format!(
                "SavedVariables file count dropped by {:.0}% ({} -> {}).",
                drop_ratio * 100.0,
                cloud.saved_vars_count,
                local.saved_vars_count
            ));
        }
    }

    if cloud.total_uncompressed_bytes > 4096 {
        let byte_drop = 1.0
            - (local.total_uncompressed_bytes as f64 / cloud.total_uncompressed_bytes as f64);
        if byte_drop > 0.40 {
            reasons.push(format!(
                "Total account data size dropped by {:.0}% ({} B -> {} B).",
                byte_drop * 100.0,
                cloud.total_uncompressed_bytes,
                local.total_uncompressed_bytes
            ));
        }
    }

    if cloud.companion_populated && !local.companion_populated {
        reasons.push(
            "Companion addon 'populated = true' integrity marker disappeared from local WTFVault.lua."
                .to_string(),
        );
    }

    if reasons.is_empty() {
        None
    } else {
        Some(GuardAlert {
            guard_id: "empty_account_guard".to_string(),
            title: "Upload paused: possible empty or fresh WoW account detected".to_string(),
            reasons,
            local_sv_count: local.saved_vars_count,
            cloud_sv_count: cloud.saved_vars_count,
            local_bytes: local.total_uncompressed_bytes,
            cloud_bytes: cloud.total_uncompressed_bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AddOnsSyncMode;
    use chrono::Utc;
    use std::collections::BTreeMap;

    fn dummy_cloud() -> AccountIndexEntry {
        AccountIndexEntry {
            flavor: "_retail_".into(),
            account_id: "12345#1".into(),
            nickname: Some("Main".into()),
            latest_manifest_path: "snapshots/_retail_/12345#1/latest.zst".into(),
            latest_manifest_hash: "abc".into(),
            last_updated_utc: Utc::now(),
            source_machine_id: "m1".into(),
            source_machine_name: "PC1".into(),
            saved_vars_count: 20,
            total_uncompressed_bytes: 500_000,
            companion_populated: true,
            addon_names: vec!["ElvUI".into()],
            history: vec![],
        }
    }

    fn dummy_local(sv: usize, bytes: u64, populated: bool) -> SnapshotManifest {
        SnapshotManifest {
            schema_version: 1,
            flavor: "_retail_".into(),
            account_id: "12345#1".into(),
            machine_id: "m2".into(),
            machine_name: "PC2".into(),
            created_utc: Utc::now(),
            addons_sync_mode: AddOnsSyncMode::Hybrid,
            encrypted: false,
            saved_vars_count: sv,
            total_uncompressed_bytes: bytes,
            companion_populated: populated,
            files: BTreeMap::new(),
            addons_manifest: vec![],
            chunks: Vec::new(),
            manifest_hash: "def".into(),
        }
    }

    #[test]
    fn blocks_empty_or_shrunk_account() {
        let cloud = dummy_cloud();
        let empty = dummy_local(0, 0, false);
        let alert = evaluate_empty_account_guard(&empty, &cloud).expect("must trigger");
        assert!(alert.reasons.len() >= 2);

        let healthy = dummy_local(19, 480_000, true);
        assert!(evaluate_empty_account_guard(&healthy, &cloud).is_none());
    }
}
