use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::providers::exec::{CommandRunner, DEFAULT_COMMAND_TIMEOUT, USAGE_COMMAND_TIMEOUT};
use crate::providers::usage::{
    OfficialUsageState, ProviderUsageReport, UsageMetric, UsageSource, now_unix, unix_to_rfc3339,
    user_home_dir,
};
use crate::providers::{
    AuthStatus, InstallStatus, ProviderAdapter, ProviderId, ProviderStatus,
    detect_cli_installation, first_non_empty_line,
};

const EXECUTABLE: &str = "codex";

#[derive(Debug, Default, Clone, Copy)]
pub struct CodexAdapter;

impl ProviderAdapter for CodexAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::Codex
    }

    fn inspect(&self, runner: &dyn CommandRunner) -> ProviderStatus {
        let install = detect_cli_installation(runner, EXECUTABLE);
        let auth = match &install {
            InstallStatus::Installed { executable, .. } => check_auth(runner, executable),
            InstallStatus::NotInstalled => AuthStatus::Unavailable {
                reason: "codex CLI is not installed".to_string(),
            },
        };

        ProviderStatus {
            provider: ProviderId::Codex,
            display_name: ProviderId::Codex.display_name(),
            install,
            auth,
            switch_support: ProviderId::Codex.switch_support(),
        }
    }
}

/// `codex app-server` speaks line-delimited JSON-RPC (without the `jsonrpc` field). The
/// `account/rateLimits/read` request returns the same 5h / weekly windows as `/status`.
pub const APP_SERVER_ARGS: &[&str] = &["app-server"];
const RATE_LIMITS_REQUEST_ID: u64 = 2;

fn app_server_input() -> String {
    let init = serde_json::json!({
        "method": "initialize",
        "id": 1,
        "params": {"clientInfo": {
            "name": "agentdeck",
            "title": "AgentDeck",
            "version": env!("CARGO_PKG_VERSION"),
        }},
    });
    let initialized = serde_json::json!({"method": "initialized"});
    let read =
        serde_json::json!({"method": "account/rateLimits/read", "id": RATE_LIMITS_REQUEST_ID});
    format!("{init}\n{initialized}\n{read}\n")
}

pub fn collect_usage(runner: &dyn CommandRunner, observed_at: &str) -> ProviderUsageReport {
    let mut metrics = Vec::new();
    let official_state = match runner.find_executable(EXECUTABLE) {
        None => OfficialUsageState::Unavailable {
            reason: "codex CLI is not installed".to_string(),
        },
        Some(executable) => match read_rate_limits(runner, &executable) {
            Ok(found) => {
                metrics = found;
                OfficialUsageState::Available
            }
            Err(reason) => OfficialUsageState::Unavailable { reason },
        },
    };

    // When the live request fails, fall back to the limits Codex logged in its latest session.
    if metrics.is_empty()
        && let Some(sessions) = resolve_codex_home().map(|home| home.join("sessions"))
        && let Some(found) = latest_rollout_limits(&sessions)
    {
        metrics = found;
    }

    ProviderUsageReport {
        provider: ProviderId::Codex,
        display_name: ProviderId::Codex.display_name(),
        official_state,
        metrics,
        observed_at: observed_at.to_string(),
    }
}

fn read_rate_limits(
    runner: &dyn CommandRunner,
    executable: &Path,
) -> Result<Vec<UsageMetric>, String> {
    let input = app_server_input();
    let done = |out: &str| find_response(out, RATE_LIMITS_REQUEST_ID).is_some();
    let stdout = runner
        .converse(
            executable,
            APP_SERVER_ARGS,
            &input,
            &done,
            USAGE_COMMAND_TIMEOUT,
        )
        .map_err(|err| format!("codex app-server: {err}"))?;
    let response = find_response(&stdout, RATE_LIMITS_REQUEST_ID)
        .ok_or_else(|| "codex app-server did not answer account/rateLimits/read".to_string())?;

    if let Some(error) = response.get("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("request failed");
        return Err(format!("codex app-server: {message}"));
    }
    let result = response.get("result").unwrap_or(&Value::Null);
    let limits = result
        .get("rateLimits")
        .or_else(|| result.get("rate_limits"))
        .unwrap_or(result);
    let metrics = windows_to_metrics(limits, UsageSource::Official);
    if metrics.is_empty() {
        return Err("codex reported no rate limits (API key login has no plan limits)".to_string());
    }
    Ok(metrics)
}

fn find_response(stdout: &str, id: u64) -> Option<Value> {
    stdout
        .lines()
        .filter(|line| line.trim_start().starts_with('{'))
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|msg| msg.get("id").and_then(Value::as_u64) == Some(id))
}

/// Reads `primary` / `secondary` windows in either the app-server (camelCase) or
/// rollout-log (snake_case) shape.
fn windows_to_metrics(limits: &Value, source: UsageSource) -> Vec<UsageMetric> {
    let field = |obj: &Value, camel: &str, snake: &str| -> Option<f64> {
        obj.get(camel)
            .or_else(|| obj.get(snake))
            .and_then(Value::as_f64)
    };
    ["primary", "secondary"]
        .iter()
        .filter_map(|key| {
            let window = limits.get(*key).filter(|w| w.is_object())?;
            let used = field(window, "usedPercent", "used_percent")?;
            let minutes = field(window, "windowDurationMins", "window_minutes");
            let reset = field(window, "resetsAt", "resets_at")
                .and_then(|secs| unix_to_rfc3339(secs as i64))
                .or_else(|| {
                    field(window, "resetsInSeconds", "resets_in_seconds")
                        .and_then(|secs| unix_to_rfc3339(now_unix() + secs as i64))
                });
            let (label, span) = match minutes.map(|m| m as i64) {
                Some(300) => ("Session".to_string(), Some("5h".to_string())),
                Some(10_080) => ("Weekly".to_string(), Some("7d".to_string())),
                Some(m) if m > 0 && m % 1_440 == 0 => {
                    ("Limit".to_string(), Some(format!("{}d", m / 1_440)))
                }
                Some(m) if m > 0 && m % 60 == 0 => {
                    ("Limit".to_string(), Some(format!("{}h", m / 60)))
                }
                _ if *key == "primary" => ("Session".to_string(), None),
                _ => ("Weekly".to_string(), None),
            };
            Some(UsageMetric::quota(
                source,
                format!("codex-{key}"),
                label,
                span.as_deref(),
                100.0 - used,
                reset,
            ))
        })
        .collect()
}

/// Newest `rollout-*.jsonl` under `sessions`, scanned from the end for its last rate-limit event.
fn latest_rollout_limits(sessions: &Path) -> Option<Vec<UsageMetric>> {
    let mut files = Vec::new();
    collect_rollouts(sessions, &mut files, 0);
    files.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));

    files.iter().take(5).find_map(|(_, path)| {
        let content = fs::read_to_string(path).ok()?;
        content
            .lines()
            .rev()
            .filter(|line| line.contains("rate_limits"))
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find_map(|event| {
                let limits = find_key(&event, "rate_limits")?;
                let mut metrics = windows_to_metrics(limits, UsageSource::LocalSession);
                for metric in &mut metrics {
                    metric.note = Some("last value logged by a local codex session".to_string());
                }
                (!metrics.is_empty()).then_some(metrics)
            })
    })
}

fn collect_rollouts(dir: &Path, out: &mut Vec<(std::time::SystemTime, PathBuf)>, depth: usize) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rollouts(&path, out, depth + 1);
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("rollout-")
            && name.ends_with(".jsonl")
            && let Ok(modified) = entry.metadata().and_then(|m| m.modified())
        {
            out.push((modified, path));
        }
    }
}

fn find_key<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map
            .get(key)
            .filter(|v| v.is_object())
            .or_else(|| map.values().find_map(|v| find_key(v, key))),
        Value::Array(items) => items.iter().find_map(|v| find_key(v, key)),
        _ => None,
    }
}

fn resolve_codex_home() -> Option<PathBuf> {
    if let Some(custom) = env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(custom));
    }
    user_home_dir().map(|home| home.join(".codex"))
}

fn check_auth(runner: &dyn CommandRunner, executable: &Path) -> AuthStatus {
    match runner.run(executable, &["login", "status"], DEFAULT_COMMAND_TIMEOUT) {
        Ok(output) if output.success => {
            let combined = format!("{}\n{}", output.stdout, output.stderr);
            let lower = combined.to_ascii_lowercase();
            let method = if lower.contains("chatgpt") {
                Some("chatgpt".to_string())
            } else if lower.contains("api key") || lower.contains("api_key") {
                Some("api_key".to_string())
            } else {
                None
            };
            let detail = first_non_empty_line(&output.stdout)
                .or_else(|| first_non_empty_line(&output.stderr));
            AuthStatus::Authenticated { method, detail }
        }
        Ok(output) => {
            let detail = first_non_empty_line(&output.stderr)
                .or_else(|| first_non_empty_line(&output.stdout));
            AuthStatus::Unauthenticated { detail }
        }
        Err(err) => AuthStatus::Unavailable {
            reason: err.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::exec::ExecError;
    use crate::providers::tests::MockRunner;
    use std::path::PathBuf;
    use std::time::Duration;

    #[test]
    fn codex_reports_chatgpt_authenticated_and_unauthenticated() {
        let mut runner = MockRunner::new();
        runner.register_ok("codex", &["--version"], 0, "codex-cli 0.25.0\n");
        runner.register_ok(
            "codex",
            &["login", "status"],
            0,
            "Logged in using ChatGPT\n",
        );

        let status = CodexAdapter.inspect(&runner);
        assert!(matches!(
            status.auth,
            AuthStatus::Authenticated {
                method: Some(ref m),
                ..
            } if m == "chatgpt"
        ));

        runner.register_ok("codex", &["login", "status"], 1, "Not logged in\n");
        let status = CodexAdapter.inspect(&runner);
        assert!(matches!(status.auth, AuthStatus::Unauthenticated { .. }));
    }

    #[test]
    fn codex_handles_timeout_gracefully() {
        let mut runner = MockRunner::new();
        let path = PathBuf::from("/mock/bin/codex");
        runner.register_ok("codex", &["--version"], 0, "codex-cli 0.25.0\n");
        runner.outputs.insert(
            (path, vec!["login".to_string(), "status".to_string()]),
            Err(ExecError::Timeout(Duration::from_secs(5))),
        );

        let status = CodexAdapter.inspect(&runner);
        assert!(matches!(status.auth, AuthStatus::Unavailable { .. }));
    }

    #[test]
    fn codex_reads_rate_limits_from_app_server() {
        let mut runner = MockRunner::new();
        runner.register_ok("codex", &["--version"], 0, "codex-cli 0.80.0\n");
        runner.converse_output = Some(
            [
                r#"{"id":1,"result":{"userAgent":"codex"}}"#,
                r#"{"method":"account/updated","params":{}}"#,
                r#"{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":28,"windowDurationMins":300,"resetsAt":1796544000},"secondary":{"usedPercent":10.5,"windowDurationMins":10080,"resetsAt":1797148800}}}}"#,
            ]
            .join("\n"),
        );

        let report = collect_usage(&runner, "2026-12-14T03:00:00Z");
        assert_eq!(report.official_state, OfficialUsageState::Available);
        assert_eq!(report.metrics.len(), 2);
        assert_eq!(report.metrics[0].label.as_deref(), Some("Session"));
        assert_eq!(report.metrics[0].window.as_deref(), Some("5h"));
        assert_eq!(report.metrics[0].value, "72");
        assert_eq!(
            report.metrics[0].reset_at.as_deref(),
            Some("2026-12-06T08:00:00Z")
        );
        assert_eq!(report.metrics[1].label.as_deref(), Some("Weekly"));
        assert_eq!(report.metrics[1].value, "89.5");

        let input = app_server_input();
        assert!(input.contains("account/rateLimits/read"));
        assert!(!input.contains("jsonrpc"));
    }

    #[test]
    fn codex_reports_app_server_errors() {
        let mut runner = MockRunner::new();
        runner.register_ok("codex", &["--version"], 0, "codex-cli 0.80.0\n");
        runner.converse_output =
            Some(r#"{"id":2,"error":{"code":-32600,"message":"not logged in"}}"#.to_string());
        let report = collect_usage(&runner, "2026-12-14T03:00:00Z");
        assert!(matches!(
            report.official_state,
            OfficialUsageState::Unavailable { ref reason } if reason.contains("not logged in")
        ));
    }

    #[test]
    fn codex_rollout_fallback_reads_latest_rate_limits() {
        let dir = std::env::temp_dir().join(format!("agentdeck_rollout_{}", std::process::id()));
        let day = dir.join("2026").join("12").join("14");
        assert!(fs::create_dir_all(&day).is_ok());
        let line = r#"{"timestamp":"2026-12-14T02:00:00Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":40.0,"window_minutes":300,"resets_at":1796544000},"secondary":{"used_percent":15.0,"window_minutes":10080}}}}"#;
        assert!(
            fs::write(
                day.join("rollout-2026-12-14T02-00-00.jsonl"),
                format!("{{\"type\":\"x\"}}\n{line}\n")
            )
            .is_ok()
        );

        let metrics = latest_rollout_limits(&dir).expect("rollout limits");
        assert_eq!(metrics.len(), 2);
        assert_eq!(metrics[0].value, "60");
        assert_eq!(metrics[0].source, UsageSource::LocalSession);
        assert_eq!(metrics[1].value, "85");
        let _ = fs::remove_dir_all(&dir);
    }
}
