use std::path::Path;

use serde::Deserialize;

use crate::providers::exec::{CommandRunner, USAGE_COMMAND_TIMEOUT};
use crate::providers::usage::{OfficialUsageState, ProviderUsageReport, UsageMetric, UsageSource};
use crate::providers::{
    AuthStatus, ProviderAdapter, ProviderId, ProviderStatus, detect_cli_installation,
    first_non_empty_line,
};

const EXECUTABLE: &str = "agy";

#[derive(Debug, Default, Clone, Copy)]
pub struct AntigravityAdapter;

impl ProviderAdapter for AntigravityAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::Antigravity
    }

    fn inspect(&self, runner: &dyn CommandRunner) -> ProviderStatus {
        let install = detect_cli_installation(runner, EXECUTABLE);
        let auth = AuthStatus::Unsupported {
            reason: "Google Antigravity does not provide a dedicated non-interactive auth status command",
        };

        ProviderStatus {
            provider: ProviderId::Antigravity,
            display_name: ProviderId::Antigravity.display_name(),
            install,
            auth,
            switch_support: ProviderId::Antigravity.switch_support(),
        }
    }
}

pub fn collect_usage(runner: &dyn CommandRunner, observed_at: &str) -> ProviderUsageReport {
    let mut metrics = Vec::new();
    let official_state = match runner.find_executable(EXECUTABLE) {
        None => OfficialUsageState::Unavailable {
            reason: "agy CLI is not installed".to_string(),
        },
        Some(executable) => collect_official_usage(runner, &executable, &mut metrics),
    };

    ProviderUsageReport {
        provider: ProviderId::Antigravity,
        display_name: ProviderId::Antigravity.display_name(),
        official_state,
        metrics,
        observed_at: observed_at.to_string(),
    }
}

fn collect_official_usage(
    runner: &dyn CommandRunner,
    executable: &Path,
    metrics: &mut Vec<UsageMetric>,
) -> OfficialUsageState {
    let output = match runner.run(executable, &["usage", "--json"], USAGE_COMMAND_TIMEOUT) {
        Ok(out) => out,
        Err(err) => {
            return OfficialUsageState::Unavailable {
                reason: err.to_string(),
            };
        }
    };

    if !output.success {
        let detail = first_non_empty_line(&output.stderr)
            .or_else(|| first_non_empty_line(&output.stdout))
            .unwrap_or_else(|| "agy usage --json returned non-zero status".to_string());
        return OfficialUsageState::Unavailable { reason: detail };
    }

    match parse_agy_usage(&output.stdout) {
        Ok(parsed) => {
            metrics.extend(parsed);
            OfficialUsageState::Available
        }
        Err(reason) => OfficialUsageState::Unavailable { reason },
    }
}

/// Placeholder `reset_time` that agy reports for buckets with no pending reset.
const NO_PENDING_RESET: &str = "1970-01-01T00:00:00Z";

/// Top-level document printed by `agy usage --json` (agy 1.5.22+).
/// Schema: `status` and `command.data.groups[].buckets[]`. Unknown fields are ignored.
#[derive(Debug, Deserialize)]
struct AgyUsageDocument {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    command: Option<AgyCommand>,
}

#[derive(Debug, Deserialize)]
struct AgyCommand {
    #[serde(default)]
    data: Option<AgyCommandData>,
}

#[derive(Debug, Deserialize)]
struct AgyCommandData {
    #[serde(default)]
    groups: Vec<AgyGroup>,
}

#[derive(Debug, Deserialize)]
struct AgyGroup {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    buckets: Vec<AgyBucket>,
}

/// One quota bucket. `window` ("weekly" or "5h") and `reset_time` are absent for some
/// account types, so only `id` and `remaining_fraction` are required.
#[derive(Debug, Deserialize)]
struct AgyBucket {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    window: Option<String>,
    remaining_fraction: f64,
    #[serde(default)]
    reset_time: Option<String>,
}

fn parse_agy_usage(stdout: &str) -> Result<Vec<UsageMetric>, String> {
    let document: AgyUsageDocument = serde_json::from_str(stdout).map_err(|_| {
        first_non_empty_line(stdout)
            .map(|line| format!("agy usage --json did not return JSON: {line}"))
            .unwrap_or_else(|| "agy usage --json returned no output".to_string())
    })?;

    if let Some(status) = document.status.as_deref()
        && status != "SUCCESS"
    {
        return Err(format!("agy usage --json reported status {status}"));
    }

    let groups = document
        .command
        .and_then(|command| command.data)
        .map(|data| data.groups)
        .ok_or_else(|| "agy usage --json output has no command.data.groups".to_string())?;

    let metrics: Vec<UsageMetric> = groups.iter().flat_map(group_metrics).collect();
    if metrics.is_empty() {
        return Err("agy usage --json returned no quota buckets for this account".to_string());
    }
    Ok(metrics)
}

fn group_metrics(group: &AgyGroup) -> Vec<UsageMetric> {
    group
        .buckets
        .iter()
        .filter(|bucket| (0.0..=1.0).contains(&bucket.remaining_fraction))
        .map(|bucket| {
            let note_parts: Vec<&str> = [
                group.name.as_deref(),
                bucket.name.as_deref(),
                bucket.window.as_deref(),
            ]
            .into_iter()
            .flatten()
            .collect();
            let mut metric = UsageMetric::quota(
                UsageSource::Official,
                bucket.id.clone(),
                bucket_label(group, bucket),
                bucket.window.as_deref().map(short_window),
                bucket.remaining_fraction * 100.0,
                bucket
                    .reset_time
                    .clone()
                    .filter(|t| !t.is_empty() && t != NO_PENDING_RESET),
            );
            metric.note = (!note_parts.is_empty()).then(|| note_parts.join(", "));
            metric
        })
        .collect()
}

/// `Gemini Models` -> `Gemini`, `Claude and GPT models` -> `Claude/GPT`; enterprise buckets
/// carry their own model name.
fn bucket_label(group: &AgyGroup, bucket: &AgyBucket) -> String {
    if bucket.window.is_none()
        && let Some(name) = bucket.name.as_deref().filter(|n| !n.trim().is_empty())
    {
        return name.trim().to_string();
    }
    let group_name = group.name.as_deref().unwrap_or("").trim();
    let lower = group_name.to_ascii_lowercase();
    if lower.starts_with("gemini") {
        "Gemini".to_string()
    } else if lower.contains("claude") || lower.contains("gpt") {
        "Claude/GPT".to_string()
    } else if !group_name.is_empty() {
        group_name
            .trim_end_matches(" models")
            .trim_end_matches(" Models")
            .to_string()
    } else {
        bucket.id.clone()
    }
}

fn short_window(window: &str) -> &str {
    match window {
        "weekly" => "7d",
        "daily" => "1d",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::InstallStatus;
    use crate::providers::tests::MockRunner;

    #[test]
    fn antigravity_detects_install_and_reports_unsupported_auth() {
        let mut runner = MockRunner::new();
        runner.register_ok("agy", &["--version"], 0, "agy 1.5.22\n");

        let status = AntigravityAdapter.inspect(&runner);
        assert!(matches!(
            status.install,
            InstallStatus::Installed {
                version: Some(ref v),
                ..
            } if v == "agy 1.5.22"
        ));
        assert!(matches!(status.auth, AuthStatus::Unsupported { .. }));
    }

    const CONSUMER_SAMPLE: &str = r#"{"conversation_id":"","status":"SUCCESS","response":"","duration_seconds":0,"num_turns":0,"usage":{"input_tokens":0,"output_tokens":0,"thinking_tokens":0,"cache_read_tokens":0,"total_tokens":0},"command":{"name":"usage","data":{"description":"View your available model quota.","groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.9994,"reset_time":"2026-12-20T14:38:34Z"},{"id":"gemini-5h","window":"5h","remaining_fraction":1,"reset_time":"1970-01-01T00:00:00Z"}]},{"name":"Claude and GPT models","buckets":[{"id":"3p-weekly","window":"weekly","remaining_fraction":1}]}]}}}"#;

    const ENTERPRISE_SAMPLE: &str = r#"{"conversation_id":"","status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"All Models","description":"Separate pools.","buckets":[{"id":"gemini-4-carbon-medium","name":"Gemini 4 Carbon (Medium)","remaining_fraction":1,"reset_time":"1970-01-01T00:00:00Z"}]}]}}}"#;

    fn run_sample(stdout: &str) -> ProviderUsageReport {
        let mut runner = MockRunner::new();
        runner.register_ok("agy", &["usage", "--json"], 0, stdout);
        collect_usage(&runner, "2026-12-14T03:00:00Z")
    }

    fn official(report: &ProviderUsageReport) -> Vec<&UsageMetric> {
        report
            .metrics
            .iter()
            .filter(|m| m.source == UsageSource::Official)
            .collect()
    }

    #[test]
    fn antigravity_parses_consumer_groups_and_buckets() {
        let report = run_sample(CONSUMER_SAMPLE);
        assert_eq!(report.official_state, OfficialUsageState::Available);

        let metrics = official(&report);
        assert_eq!(metrics.len(), 3);
        assert_eq!(metrics[0].name, "gemini-weekly");
        assert_eq!(metrics[0].value, "99.94");
        assert_eq!(metrics[0].unit, "percent_remaining");
        assert_eq!(metrics[0].reset_at.as_deref(), Some("2026-12-20T14:38:34Z"));
        assert_eq!(metrics[0].note.as_deref(), Some("Gemini Models, weekly"));
        assert_eq!(metrics[0].label.as_deref(), Some("Gemini"));
        assert_eq!(metrics[0].window.as_deref(), Some("7d"));
        assert_eq!(metrics[2].label.as_deref(), Some("Claude/GPT"));
        assert_eq!(metrics[1].value, "100");
        assert_eq!(metrics[1].reset_at, None);
        assert_eq!(metrics[2].name, "3p-weekly");
        assert_eq!(metrics[2].reset_at, None);
    }

    #[test]
    fn antigravity_parses_enterprise_buckets_without_window() {
        let report = run_sample(ENTERPRISE_SAMPLE);
        assert_eq!(report.official_state, OfficialUsageState::Available);

        let metrics = official(&report);
        assert_eq!(metrics.len(), 1);
        assert_eq!(metrics[0].name, "gemini-4-carbon-medium");
        assert_eq!(
            metrics[0].note.as_deref(),
            Some("All Models, Gemini 4 Carbon (Medium)")
        );
        assert_eq!(
            metrics[0].label.as_deref(),
            Some("Gemini 4 Carbon (Medium)")
        );
    }

    #[test]
    fn antigravity_reports_unavailable_for_unusable_output() {
        for stdout in [
            "no quota summary is available for this account\n",
            r#"{"status":"ERROR","command":{"data":{"groups":[]}}}"#,
            r#"{"status":"SUCCESS","command":{"data":{"groups":[]}}}"#,
            r#"{"status":"SUCCESS"}"#,
            r#"{"status":"SUCCESS","command":{"data":{"groups":[{"buckets":[{"id":"x","remaining_fraction":7}]}]}}}"#,
        ] {
            let report = run_sample(stdout);
            assert!(
                matches!(
                    report.official_state,
                    OfficialUsageState::Unavailable { .. }
                ),
                "expected unavailable for {stdout}"
            );
            assert!(official(&report).is_empty());
        }
    }

    #[test]
    fn antigravity_reports_unavailable_when_usage_command_fails() {
        let mut runner = MockRunner::new();
        runner.register_ok(
            "agy",
            &["usage", "--json"],
            1,
            "usage is unavailable in GEMINI_API_KEY mode\n",
        );

        let report = collect_usage(&runner, "2026-12-09T21:15:00Z");
        assert!(matches!(
            report.official_state,
            OfficialUsageState::Unavailable { .. }
        ));
        assert!(
            !report
                .metrics
                .iter()
                .any(|m| m.source == UsageSource::Official)
        );
    }
}
