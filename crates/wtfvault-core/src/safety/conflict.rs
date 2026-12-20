use crate::safety::guards::{evaluate_empty_account_guard, GuardAlert};
use crate::storage::snapshot::{AccountIndexEntry, SnapshotManifest};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncState {
    NoCloudSnapshot,
    InSync,
    LocalAhead,
    CloudAhead,
    Conflict,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncDiff {
    pub state: SyncState,
    pub flavor: String,
    pub account_id: String,
    pub local_hash: String,
    pub cloud_hash: Option<String>,
    pub base_hash: Option<String>,
    pub local_timestamp_utc: DateTime<Utc>,
    pub cloud_timestamp_utc: Option<DateTime<Utc>>,
    pub cloud_source_machine: Option<String>,
    pub local_saved_vars_count: usize,
    pub cloud_saved_vars_count: Option<usize>,
    pub local_bytes: u64,
    pub cloud_bytes: Option<u64>,
    pub added_files: Vec<String>,
    pub modified_files: Vec<String>,
    pub removed_files: Vec<String>,
    pub changed_addons: Vec<String>,
    pub guard_alert: Option<GuardAlert>,
}

fn extract_addon_label(rel_path: &str) -> Option<String> {
    if let Some(pos) = rel_path.find("SavedVariables/") {
        let fname = &rel_path[pos + "SavedVariables/".len()..];
        if let Some(stem) = fname.strip_suffix(".lua") {
            return Some(stem.to_string());
        }
    }
    if let Some(rest) = rel_path.strip_prefix("Interface/AddOns/") {
        if let Some(folder) = rest.split('/').next() {
            return Some(folder.to_string());
        }
    }
    None
}

pub fn compute_sync_diff(
    local: &SnapshotManifest,
    cloud_index: Option<&AccountIndexEntry>,
    cloud_manifest: Option<&SnapshotManifest>,
    base_hash: Option<&str>,
) -> SyncDiff {
    let Some(cloud_entry) = cloud_index else {
        return SyncDiff {
            state: SyncState::NoCloudSnapshot,
            flavor: local.flavor.clone(),
            account_id: local.account_id.clone(),
            local_hash: local.manifest_hash.clone(),
            cloud_hash: None,
            base_hash: base_hash.map(String::from),
            local_timestamp_utc: local.created_utc,
            cloud_timestamp_utc: None,
            cloud_source_machine: None,
            local_saved_vars_count: local.saved_vars_count,
            cloud_saved_vars_count: None,
            local_bytes: local.total_uncompressed_bytes,
            cloud_bytes: None,
            added_files: local.files.keys().cloned().collect(),
            modified_files: vec![],
            removed_files: vec![],
            changed_addons: local
                .files
                .keys()
                .filter_map(|p| extract_addon_label(p))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
            guard_alert: None,
        };
    };

    let cloud_hash = cloud_entry.latest_manifest_hash.as_str();
    let local_hash = local.manifest_hash.as_str();

    let state = if local_hash == cloud_hash {
        SyncState::InSync
    } else {
        match base_hash {
            Some(base) if base == cloud_hash => SyncState::LocalAhead,
            Some(base) if base == local_hash => SyncState::CloudAhead,
            _ => SyncState::Conflict,
        }
    };

    let mut added_files = Vec::new();
    let mut modified_files = Vec::new();
    let mut removed_files = Vec::new();
    let mut changed_addons = BTreeSet::new();

    if let Some(cm) = cloud_manifest {
        for (path, entry) in &local.files {
            match cm.files.get(path) {
                None => {
                    added_files.push(path.clone());
                    if let Some(a) = extract_addon_label(path) {
                        changed_addons.insert(a);
                    }
                }
                Some(other) if other.sha256 != entry.sha256 => {
                    modified_files.push(path.clone());
                    if let Some(a) = extract_addon_label(path) {
                        changed_addons.insert(a);
                    }
                }
                _ => {}
            }
        }
        for path in cm.files.keys() {
            if !local.files.contains_key(path) {
                removed_files.push(path.clone());
                if let Some(a) = extract_addon_label(path) {
                    changed_addons.insert(a);
                }
            }
        }
    }

    let guard_alert = evaluate_empty_account_guard(local, cloud_entry);

    SyncDiff {
        state,
        flavor: local.flavor.clone(),
        account_id: local.account_id.clone(),
        local_hash: local.manifest_hash.clone(),
        cloud_hash: Some(cloud_entry.latest_manifest_hash.clone()),
        base_hash: base_hash.map(String::from),
        local_timestamp_utc: local.created_utc,
        cloud_timestamp_utc: Some(cloud_entry.last_updated_utc),
        cloud_source_machine: Some(cloud_entry.source_machine_name.clone()),
        local_saved_vars_count: local.saved_vars_count,
        cloud_saved_vars_count: Some(cloud_entry.saved_vars_count),
        local_bytes: local.total_uncompressed_bytes,
        cloud_bytes: Some(cloud_entry.total_uncompressed_bytes),
        added_files,
        modified_files,
        removed_files,
        changed_addons: changed_addons.into_iter().collect(),
        guard_alert,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AddOnsSyncMode;
    use std::collections::BTreeMap;

    #[test]
    fn three_way_conflict_classification() {
        let mut local = SnapshotManifest {
            schema_version: 1,
            flavor: "_retail_".into(),
            account_id: "1#1".into(),
            machine_id: "pc1".into(),
            machine_name: "PC1".into(),
            created_utc: Utc::now(),
            addons_sync_mode: AddOnsSyncMode::Hybrid,
            encrypted: false,
            saved_vars_count: 5,
            total_uncompressed_bytes: 10_000,
            companion_populated: true,
            files: BTreeMap::new(),
            addons_manifest: vec![],
            chunks: Vec::new(),
            manifest_hash: "LOCAL_NEW".into(),
        };
        let cloud = AccountIndexEntry {
            flavor: "_retail_".into(),
            account_id: "1#1".into(),
            nickname: None,
            latest_manifest_path: "p".into(),
            latest_manifest_hash: "CLOUD_NEW".into(),
            last_updated_utc: Utc::now(),
            source_machine_id: "pc2".into(),
            source_machine_name: "PC2".into(),
            saved_vars_count: 5,
            total_uncompressed_bytes: 10_000,
            companion_populated: true,
            addon_names: vec![],
            history: vec![],
        };

        // Both diverged from BASE -> Conflict
        let d = compute_sync_diff(&local, Some(&cloud), None, Some("BASE"));
        assert_eq!(d.state, SyncState::Conflict);

        // Base == Cloud -> LocalAhead
        let d2 = compute_sync_diff(&local, Some(&cloud), None, Some("CLOUD_NEW"));
        assert_eq!(d2.state, SyncState::LocalAhead);

        // Base == Local -> CloudAhead
        let d3 = compute_sync_diff(&local, Some(&cloud), None, Some("LOCAL_NEW"));
        assert_eq!(d3.state, SyncState::CloudAhead);

        // Local == Cloud -> InSync
        local.manifest_hash = "CLOUD_NEW".into();
        let d4 = compute_sync_diff(&local, Some(&cloud), None, Some("BASE"));
        assert_eq!(d4.state, SyncState::InSync);
    }
}
