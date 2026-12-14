use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::providers::ProviderId;
use crate::providers::usage::{ProviderUsageReport, UsageSource};
use crate::storage::write_private_file;

pub const USAGE_HISTORY_SCHEMA_VERSION: u32 = 1;
const MAX_HISTORY_ENTRIES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsageSnapshot {
    pub provider: ProviderId,
    pub source: UsageSource,
    pub metric_name: String,
    pub metric_value: String,
    pub unit: String,
    pub observed_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct UsageHistoryFile {
    schema_version: u32,
    #[serde(default)]
    snapshots: Vec<UsageSnapshot>,
}

pub fn load_usage_history(path: &Path) -> Result<Vec<UsageSnapshot>, AppError> {
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => {
            return Err(AppError::io(
                "read usage history file",
                Some(path.to_path_buf()),
                err,
            ));
        }
    };

    let file: UsageHistoryFile =
        toml::from_str(&content).map_err(|source| AppError::MetadataParse {
            file: "usage history",
            path: path.to_path_buf(),
            source: Box::new(source),
        })?;

    if file.schema_version != USAGE_HISTORY_SCHEMA_VERSION {
        return Err(AppError::MetadataValidation(format!(
            "unsupported usage history schema_version {}; expected {USAGE_HISTORY_SCHEMA_VERSION}",
            file.schema_version
        )));
    }

    Ok(file.snapshots)
}

pub fn append_usage_reports(
    path: &Path,
    reports: &[ProviderUsageReport],
) -> Result<usize, AppError> {
    let mut snapshots = load_usage_history(path)?;
    let mut added = 0usize;

    for report in reports {
        for metric in &report.metrics {
            snapshots.push(UsageSnapshot {
                provider: report.provider,
                source: metric.source,
                metric_name: metric.name.clone(),
                metric_value: metric.value.clone(),
                unit: metric.unit.clone(),
                observed_at: report.observed_at.clone(),
                reset_at: metric.reset_at.clone(),
            });
            added += 1;
        }
    }

    if snapshots.len() > MAX_HISTORY_ENTRIES {
        let excess = snapshots.len() - MAX_HISTORY_ENTRIES;
        snapshots.drain(0..excess);
    }

    let payload = UsageHistoryFile {
        schema_version: USAGE_HISTORY_SCHEMA_VERSION,
        snapshots,
    };
    let content = toml::to_string_pretty(&payload)
        .map_err(|err| AppError::serialize("usage history", err))?;
    write_private_file(path, &content, "write usage history file")?;

    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::usage::{OfficialUsageState, UsageMetric};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_history_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("agentdeck_hist_{name}_{nanos}_{seq}.toml"))
    }

    #[test]
    fn append_and_load_usage_history_roundtrip() {
        let path = temp_history_path("roundtrip");
        let report = ProviderUsageReport {
            provider: ProviderId::Antigravity,
            display_name: "Google Antigravity",
            official_state: OfficialUsageState::Available,
            metrics: vec![UsageMetric {
                source: UsageSource::Official,
                name: "gemini-pro".to_string(),
                value: "85".to_string(),
                unit: "percent".to_string(),
                reset_at: Some("2026-12-09T22:00:00Z".to_string()),
                note: None,
                label: None,
                window: None,
            }],
            observed_at: "2026-12-09T21:15:00Z".to_string(),
        };

        let added = append_usage_reports(&path, &[report]);
        assert_eq!(added.ok(), Some(1));

        let loaded = load_usage_history(&path).expect("load history");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].source, UsageSource::Official);
        assert_eq!(loaded[0].metric_name, "gemini-pro");
        assert_eq!(loaded[0].metric_value, "85");

        let _ = fs::remove_file(&path);
    }
}
