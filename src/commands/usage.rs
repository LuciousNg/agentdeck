use std::io::IsTerminal;

use serde::Serialize;

use crate::cli::UsageArgs;
use crate::error::AppError;
use crate::logging::Logger;
use crate::providers::exec::SystemCommandRunner;
use crate::providers::usage::{
    OfficialUsageState, PERCENT_REMAINING_UNIT, ProviderUsageReport, collect_usage_all,
    format_percent, now_unix,
};
use crate::providers::{ProviderId, ProviderStatus, inspect_all};
use crate::storage::config::{AppConfig, OutputFormat};
use crate::storage::usage_history::{UsageSnapshot, append_usage_reports, load_usage_history};
use crate::system::paths::AppPaths;
use crate::ui::quota_view::{self, percent_bar_text};

/// Cards never grow wider than this, even on very wide terminals.
const MAX_TEXT_WIDTH: usize = 100;
const MIN_TEXT_WIDTH: usize = 40;
const HISTORY_BAR_WIDTH: usize = 20;

#[derive(Serialize)]
struct UsageJson<'a> {
    current: &'a [ProviderUsageReport],
    history: &'a [UsageSnapshot],
}

/// Executes `agentdeck usage`: asks each installed provider CLI for its quota, records the
/// result to the local history, and prints quota cards (or the history with `--history`).
pub fn execute(args: &UsageArgs, paths: &AppPaths, logger: Logger) -> Result<(), AppError> {
    let (cfg, _) = AppConfig::load_for_paths(paths)?;
    let provider_filter = args.provider();

    logger.debug("usage", "collecting provider usage and status");
    let runner = SystemCommandRunner;
    let (reports, statuses) = std::thread::scope(|scope| {
        let statuses = scope.spawn(|| inspect_all(&runner, provider_filter));
        let reports = collect_usage_all(&runner, provider_filter);
        (reports, statuses.join().unwrap_or_default())
    });

    let added = append_usage_reports(&paths.usage_history_file, &reports)?;
    logger.debug(
        "usage",
        &format!("recorded {added} usage metrics to history"),
    );

    if args.json || cfg.output_format == OutputFormat::Json {
        let snapshots = load_usage_history(&paths.usage_history_file)?;
        let filtered: Vec<_> = snapshots
            .into_iter()
            .filter(|s| reports.iter().any(|r| r.provider == s.provider))
            .collect();
        let start = filtered.len().saturating_sub(args.limit);
        let payload = UsageJson {
            current: &reports,
            history: &filtered[start..],
        };
        let json = serde_json::to_string(&payload)
            .map_err(|err| AppError::serialize("JSON output", err))?;
        println!("{json}");
        return Ok(());
    }

    if reports.is_empty() {
        println!("{}", no_installed_message(provider_filter));
        return Ok(());
    }

    if args.history {
        let snapshots = load_usage_history(&paths.usage_history_file)?;
        print_history(&snapshots, &reports, args.limit);
    } else {
        print_cards(&reports, &statuses);
    }
    Ok(())
}

fn text_width() -> usize {
    let width = if std::io::stdout().is_terminal() {
        crossterm::terminal::size()
            .map(|(cols, _)| cols as usize)
            .unwrap_or(MAX_TEXT_WIDTH)
    } else {
        MAX_TEXT_WIDTH
    };
    width.clamp(MIN_TEXT_WIDTH, MAX_TEXT_WIDTH)
}

fn use_color() -> bool {
    std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

fn print_cards(reports: &[ProviderUsageReport], statuses: &[ProviderStatus]) {
    let width = text_width();
    let color = use_color();
    let now = now_unix();
    for line in quota_view::cards(reports, statuses, width, now) {
        println!("{}", quota_view::to_ansi(&line, color));
    }
    if reports.len() > 1 {
        println!();
        println!(
            "{}",
            quota_view::to_ansi(&quota_view::summary_line(reports, width), color)
        );
    }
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
fn print_history(snapshots: &[UsageSnapshot], reports: &[ProviderUsageReport], limit: usize) {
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
        println!("{} ({})", provider.short_name(), provider);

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
            } else if let OfficialUsageState::Unsupported { reason } = &report.official_state {
                println!("  no quota data: {reason}");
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
    let mut text = format!(
        "{}  {:>6}% left",
        percent_bar_text(pct, HISTORY_BAR_WIDTH),
        format_percent(pct)
    );
    if let Some(reset) = reset_at {
        text.push_str(&format!(" · resets {}", format_timestamp(reset)));
    }
    text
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
        assert_eq!(percent_bar_text(100.0, 20), format!("[{}]", "█".repeat(20)));
        assert_eq!(percent_bar_text(0.0, 20), format!("[{}]", "░".repeat(20)));
        assert_eq!(
            percent_bar_text(50.0, 20),
            format!("[{}{}]", "█".repeat(10), "░".repeat(10))
        );
        assert_eq!(percent_bar_text(0.4, 20), format!("[█{}]", "░".repeat(19)));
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
