use serde::Serialize;

use crate::error::AppError;
use crate::logging::Logger;
use crate::providers::ProviderId;
use crate::providers::exec::SystemCommandRunner;
use crate::providers::usage::{
    OfficialUsageState, PERCENT_REMAINING_UNIT, ProviderUsageReport, collect_usage_all,
};
use crate::storage::config::{AppConfig, OutputFormat};
use crate::storage::usage_history::{UsageSnapshot, append_usage_reports, load_usage_history};
use crate::system::paths::AppPaths;

const BAR_WIDTH: usize = 20;

#[derive(Serialize)]
struct UsageJson<'a> {
    current: &'a [ProviderUsageReport],
    history: &'a [UsageSnapshot],
}

/// Executes `agentdeck usage`: checks quota now, records it to the local history,
/// then shows the history of installed providers as percentage bars.
pub fn execute(
    provider_filter: Option<ProviderId>,
    limit: usize,
    paths: &AppPaths,
    logger: Logger,
) -> Result<(), AppError> {
    let (cfg, _) = AppConfig::load_for_paths(paths)?;

    logger.debug("usage", "collecting provider usage");
    let reports = collect_usage_all(&SystemCommandRunner, provider_filter);

    let added = append_usage_reports(&paths.usage_history_file, &reports)?;
    logger.debug(
        "usage",
        &format!("recorded {added} usage metrics to history"),
    );
    let snapshots = load_usage_history(&paths.usage_history_file)?;

    match cfg.output_format {
        OutputFormat::Text => print_usage_text(&snapshots, &reports, provider_filter, limit),
        OutputFormat::Json => {
            let filtered: Vec<_> = snapshots
                .into_iter()
                .filter(|s| reports.iter().any(|r| r.provider == s.provider))
                .collect();
            let start = filtered.len().saturating_sub(limit);
            let payload = UsageJson {
                current: &reports,
                history: &filtered[start..],
            };
            let json = serde_json::to_string(&payload)
                .map_err(|err| AppError::serialize("JSON output", err))?;
            println!("{json}");
        }
    }

    Ok(())
}

fn no_installed_message(filter: Option<ProviderId>) -> String {
    match filter {
        Some(id) => format!(
            "{} ({}) is not installed: '{}' was not found on PATH.",
            id.display_name(),
            id,
            id.executable()
        ),
        None => {
            "No supported provider CLI (codex, claude, agy, gemini) was found on PATH.".to_string()
        }
    }
}

/// Prints quota history as percentage bars, one section per installed provider
/// (`reports` holds exactly the installed providers that were just checked).
fn print_usage_text(
    snapshots: &[UsageSnapshot],
    reports: &[ProviderUsageReport],
    filter: Option<ProviderId>,
    limit: usize,
) {
    if reports.is_empty() {
        println!("{}", no_installed_message(filter));
        return;
    }

    let quota: Vec<(&UsageSnapshot, f64)> = snapshots
        .iter()
        .filter(|s| s.unit == PERCENT_REMAINING_UNIT)
        .filter(|s| reports.iter().any(|r| r.provider == s.provider))
        .filter_map(|s| s.metric_value.parse::<f64>().ok().map(|pct| (s, pct)))
        .collect();
    let shown = &quota[quota.len().saturating_sub(limit)..];

    for (idx, report) in reports.iter().enumerate() {
        let provider = report.provider;
        if idx > 0 {
            println!();
        }
        println!("{} ({})", provider.display_name(), provider);

        if let OfficialUsageState::Unavailable { reason } = &report.official_state {
            println!("  latest check failed: {reason}");
        }

        let rows: Vec<_> = shown
            .iter()
            .filter(|(s, _)| s.provider == provider)
            .collect();
        if rows.is_empty() {
            if quota.iter().any(|(s, _)| s.provider == provider) {
                println!("  no entries within the last {limit}; raise --limit to see older ones");
            } else if matches!(
                report.official_state,
                OfficialUsageState::Unsupported { .. }
            ) {
                println!(
                    "  no quota data: the CLI does not expose it outside a session; {}",
                    provider.interactive_usage_hint()
                );
            } else {
                println!("  no quota recorded yet");
            }
            continue;
        }

        let name_width = rows
            .iter()
            .map(|(s, _)| s.metric_name.len())
            .max()
            .unwrap_or(0);
        for (snap, pct) in rows {
            println!(
                "  {}  {:<name_width$}  {}",
                format_timestamp(&snap.observed_at),
                snap.metric_name,
                format_quota(*pct, snap.reset_at.as_deref())
            );
        }
    }
}

/// `[████░░░░]  42.5% left · resets 2026-12-16 07:36 UTC`
fn format_quota(pct: f64, reset_at: Option<&str>) -> String {
    let mut text = format!("{}  {:>6}% left", percent_bar(pct), format_percent(pct));
    if let Some(reset) = reset_at {
        text.push_str(&format!(" · resets {}", format_timestamp(reset)));
    }
    text
}

fn percent_bar(pct: f64) -> String {
    let clamped = pct.clamp(0.0, 100.0);
    let mut filled = ((clamped / 100.0) * BAR_WIDTH as f64).round() as usize;
    if clamped > 0.0 && filled == 0 {
        filled = 1;
    }
    format!("[{}{}]", "█".repeat(filled), "░".repeat(BAR_WIDTH - filled))
}

fn format_percent(pct: f64) -> String {
    let text = format!("{pct:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Turns `2026-12-16T07:36:23Z` into `2026-12-16 07:36 UTC`; other formats are kept as is.
fn format_timestamp(raw: &str) -> String {
    let bytes = raw.as_bytes();
    if raw.len() >= 17 && raw.ends_with('Z') && bytes[10] == b'T' && raw.is_char_boundary(16) {
        format!("{} {} UTC", &raw[..10], &raw[11..16])
    } else {
        raw.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_bar_scales_and_never_hides_a_nonzero_value() {
        assert_eq!(percent_bar(100.0), format!("[{}]", "█".repeat(20)));
        assert_eq!(percent_bar(0.0), format!("[{}]", "░".repeat(20)));
        assert_eq!(
            percent_bar(50.0),
            format!("[{}{}]", "█".repeat(10), "░".repeat(10))
        );
        assert_eq!(percent_bar(0.4), format!("[█{}]", "░".repeat(19)));
    }

    #[test]
    fn format_quota_states_the_remaining_percentage_without_unit_names() {
        let text = format_quota(3.19, Some("2026-12-16T07:36:23Z"));
        assert!(text.ends_with("  3.19% left · resets 2026-12-16 07:36 UTC"));
        assert!(!text.contains("percent"));
        assert!(format_quota(100.0, None).ends_with("   100% left"));
    }

    #[test]
    fn format_timestamp_keeps_unknown_formats() {
        assert_eq!(
            format_timestamp("2026-12-14T04:29:52Z"),
            "2026-12-14 04:29 UTC"
        );
        assert_eq!(format_timestamp("tomorrow"), "tomorrow");
    }
}
