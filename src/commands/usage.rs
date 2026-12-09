use crate::cli::UsageAction;
use crate::error::AppError;
use crate::logging::Logger;
use crate::providers::ProviderId;
use crate::providers::exec::SystemCommandRunner;
use crate::providers::usage::{OfficialUsageState, ProviderUsageReport, collect_usage_all};
use crate::storage::config::{AppConfig, OutputFormat};
use crate::storage::usage_history::{append_usage_reports, load_usage_history};
use crate::system::paths::AppPaths;

/// Executes `agentdeck usage`.
pub fn execute(
    provider_filter: Option<ProviderId>,
    record: bool,
    action: Option<UsageAction>,
    paths: &AppPaths,
    logger: Logger,
) -> Result<(), AppError> {
    let (cfg, _) = AppConfig::load_for_paths(paths)?;

    if let Some(UsageAction::History { provider, limit }) = action {
        logger.debug("usage", "loading usage history snapshots");
        let snapshots = load_usage_history(&paths.usage_history_file)?;
        let filtered: Vec<_> = snapshots
            .into_iter()
            .filter(|s| provider.is_none_or(|p| s.provider == p))
            .collect();
        let start = filtered.len().saturating_sub(limit);
        let slice = &filtered[start..];

        match cfg.output_format {
            OutputFormat::Text => {
                if slice.is_empty() {
                    println!("No usage history snapshots recorded.");
                } else {
                    for snap in slice {
                        let reset = snap
                            .reset_at
                            .as_deref()
                            .map(|r| format!(" (resets {r})"))
                            .unwrap_or_default();
                        println!(
                            "{} | {} | [{}] {} = {} {}{}",
                            snap.observed_at,
                            snap.provider,
                            snap.source,
                            snap.metric_name,
                            snap.metric_value,
                            snap.unit,
                            reset
                        );
                    }
                }
            }
            OutputFormat::Json => {
                let json = serde_json::to_string(slice).map_err(|err| {
                    AppError::ConfigValidation(format!("json serialization error: {err}"))
                })?;
                println!("{json}");
            }
        }
        return Ok(());
    }

    logger.debug(
        "usage",
        "collecting provider usage and local session metadata",
    );
    let runner = SystemCommandRunner;
    let reports = collect_usage_all(&runner, provider_filter);

    if record {
        let added = append_usage_reports(&paths.usage_history_file, &reports)?;
        logger.debug(
            "usage",
            &format!("recorded {added} usage metrics to history"),
        );
    }

    match cfg.output_format {
        OutputFormat::Text => {
            for (idx, report) in reports.iter().enumerate() {
                if idx > 0 {
                    println!();
                }
                print_report_text(report);
            }
        }
        OutputFormat::Json => {
            let json = serde_json::to_string(&reports).map_err(|err| {
                AppError::ConfigValidation(format!("json serialization error: {err}"))
            })?;
            println!("{json}");
        }
    }

    Ok(())
}

fn print_report_text(report: &ProviderUsageReport) {
    println!("{} ({})", report.display_name, report.provider);
    match &report.official_state {
        OfficialUsageState::Available => println!("  official_usage: available"),
        OfficialUsageState::Unsupported { reason } => {
            println!("  official_usage: unsupported ({reason})");
        }
        OfficialUsageState::Unavailable { reason } => {
            println!("  official_usage: unavailable ({reason})");
        }
    }

    if report.metrics.is_empty() {
        println!("  metrics: none collected");
    } else {
        for metric in &report.metrics {
            let reset = metric
                .reset_at
                .as_deref()
                .map(|r| format!(" (resets {r})"))
                .unwrap_or_default();
            let note = metric
                .note
                .as_deref()
                .map(|n| format!(" - {n}"))
                .unwrap_or_default();
            println!(
                "  [{}] {}: {} {}{}{}",
                metric.source, metric.name, metric.value, metric.unit, reset, note
            );
        }
    }
}
