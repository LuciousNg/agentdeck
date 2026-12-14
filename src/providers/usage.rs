use std::env;
use std::fmt;
use std::path::PathBuf;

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
    /// RFC 3339 time (`2026-12-16T07:36:23Z`) when known, otherwise the provider's own text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Short human label for display, e.g. `Session` or `Gemini`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Quota window, e.g. `5h` or `7d`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
}

impl UsageMetric {
    /// Builds a "percentage remaining" quota metric.
    pub fn quota(
        source: UsageSource,
        name: impl Into<String>,
        label: impl Into<String>,
        window: Option<&str>,
        remaining_pct: f64,
        reset_at: Option<String>,
    ) -> Self {
        Self {
            source,
            name: name.into(),
            value: format_percent(remaining_pct.clamp(0.0, 100.0)),
            unit: PERCENT_REMAINING_UNIT.to_string(),
            reset_at: reset_at.filter(|r| !r.trim().is_empty()),
            note: None,
            label: Some(label.into()),
            window: window.map(str::to_string),
        }
    }

    /// Remaining percentage for quota metrics.
    pub fn remaining_pct(&self) -> Option<f64> {
        (self.unit == PERCENT_REMAINING_UNIT)
            .then(|| self.value.parse::<f64>().ok())
            .flatten()
    }
}

/// `42.5` -> `42.5`, `100.0` -> `100`, `3.186` -> `3.19`.
pub fn format_percent(pct: f64) -> String {
    let text = format!("{pct:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Seconds since the Unix epoch for `YYYY-MM-DDTHH:MM:SS[.fff](Z|±HH:MM)`.
pub fn parse_rfc3339(raw: &str) -> Option<i64> {
    let b = raw.trim().as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't' | b' ') {
        return None;
    }
    let num = |from: usize, to: usize| -> Option<i64> {
        std::str::from_utf8(b.get(from..to)?).ok()?.parse().ok()
    };
    let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hour, minute, second) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return None;
    }
    let mut rest = &raw.trim()[19..];
    if let Some(frac) = rest.strip_prefix('.') {
        rest = frac.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let offset = match rest {
        "Z" | "z" => 0,
        tz if tz.len() == 6 && (tz.starts_with('+') || tz.starts_with('-')) => {
            let h: i64 = tz[1..3].parse().ok()?;
            let m: i64 = tz[4..6].parse().ok()?;
            let sign = if tz.starts_with('-') { -1 } else { 1 };
            sign * (h * 3600 + m * 60)
        }
        _ => return None,
    };
    // Howard Hinnant's days-from-civil.
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

/// RFC 3339 UTC text for a Unix timestamp.
pub fn unix_to_rfc3339(secs: i64) -> Option<String> {
    u64::try_from(secs)
        .ok()
        .map(crate::account::format_unix_utc)
}

pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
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

    let selected: Vec<UsageCollector> = collectors
        .into_iter()
        .filter(|(id, _)| filter.is_none_or(|target| *id == target))
        .filter(|(id, _)| runner.find_executable(id.executable()).is_some())
        .map(|(_, collect)| collect)
        .collect();

    // Each probe waits on a separate CLI (Gemini needs several seconds), so run them together.
    std::thread::scope(|scope| {
        let handles: Vec<_> = selected
            .into_iter()
            .map(|collect| {
                let observed_at = observed_at.as_str();
                scope.spawn(move || collect(runner, observed_at))
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .collect()
    })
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
