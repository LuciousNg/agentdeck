use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::account::now_utc_iso8601;
use crate::providers::exec::CommandRunner;
use crate::providers::{ProviderId, antigravity, claude, codex, gemini};

/// Unit of quota metrics expressed as the percentage still available (0 to 100).
pub const PERCENT_REMAINING_UNIT: &str = "percent_remaining";

/// Provenance category for every usage metric (per docs/architecture.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageSource {
    Official,
    LocalSession,
    #[allow(dead_code)]
    Estimated,
    #[allow(dead_code)]
    Unsupported,
}

impl fmt::Display for UsageSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Official => f.write_str("official"),
            Self::LocalSession => f.write_str("local_session"),
            Self::Estimated => f.write_str("estimated"),
            Self::Unsupported => f.write_str("unsupported"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsageMetric {
    pub source: UsageSource,
    pub name: String,
    pub value: String,
    pub unit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum OfficialUsageState {
    Available,
    Unsupported { reason: &'static str },
    Unavailable { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProviderUsageReport {
    pub provider: ProviderId,
    pub display_name: &'static str,
    pub official_state: OfficialUsageState,
    pub metrics: Vec<UsageMetric>,
    pub observed_at: String,
}

type UsageCollector = fn(&dyn CommandRunner, &str) -> ProviderUsageReport;

/// Collects usage data independently for the requested providers whose CLI is installed.
/// Providers whose CLI is not on `PATH` are skipped.
pub fn collect_usage_all(
    runner: &dyn CommandRunner,
    filter: Option<ProviderId>,
) -> Vec<ProviderUsageReport> {
    let observed_at = now_utc_iso8601();
    let collectors: [(ProviderId, UsageCollector); 4] = [
        (ProviderId::Codex, codex::collect_usage),
        (ProviderId::Claude, claude::collect_usage),
        (ProviderId::Antigravity, antigravity::collect_usage),
        (ProviderId::Gemini, gemini::collect_usage),
    ];

    collectors
        .into_iter()
        .filter(|(id, _)| filter.is_none_or(|target| *id == target))
        .filter(|(id, _)| runner.find_executable(id.executable()).is_some())
        .map(|(_, collect)| collect(runner, &observed_at))
        .collect()
}

pub(crate) fn user_home_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        env::var_os("USERPROFILE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }
    #[cfg(not(target_os = "windows"))]
    {
        env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }
}

/// Counts files under `dir` (without reading file contents), skipping any entry (file or directory) whose name is in `excluded_names`.
/// Returns `None` if `dir` does not exist or cannot be read.
pub(crate) fn count_local_metadata_files(dir: &Path, excluded_names: &[&str]) -> Option<usize> {
    if !dir.is_dir() {
        return None;
    }

    let mut stack = vec![dir.to_path_buf()];
    let mut count = 0usize;

    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let file_name = entry.file_name();
            let name_str = file_name.to_string_lossy();
            if excluded_names
                .iter()
                .any(|excluded| name_str.eq_ignore_ascii_case(excluded))
            {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                count += 1;
            }
        }
    }

    Some(count)
}
