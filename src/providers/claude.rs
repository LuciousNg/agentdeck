use std::path::Path;

use serde::Deserialize;

use crate::providers::exec::{CommandRunner, DEFAULT_COMMAND_TIMEOUT, USAGE_COMMAND_TIMEOUT};
use crate::providers::usage::{OfficialUsageState, ProviderUsageReport, UsageMetric, UsageSource};
use crate::providers::{
    AuthStatus, InstallStatus, ProviderAdapter, ProviderId, ProviderStatus,
    detect_cli_installation, first_non_empty_line,
};

const EXECUTABLE: &str = "claude";

#[derive(Debug, Default, Clone, Copy)]
pub struct ClaudeAdapter;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaudeAuthJson {
    #[serde(default)]
    logged_in: Option<bool>,
    #[serde(default)]
    auth_method: Option<String>,
    #[serde(default)]
    api_provider: Option<String>,
}

impl ProviderAdapter for ClaudeAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::Claude
    }

    fn inspect(&self, runner: &dyn CommandRunner) -> ProviderStatus {
        let install = detect_cli_installation(runner, EXECUTABLE);
        let auth = match &install {
            InstallStatus::Installed { executable, .. } => check_auth(runner, executable),
            InstallStatus::NotInstalled => AuthStatus::Unavailable {
                reason: "claude CLI is not installed".to_string(),
            },
        };

        ProviderStatus {
            provider: ProviderId::Claude,
            display_name: ProviderId::Claude.display_name(),
            install,
            auth,
            switch_support: ProviderId::Claude.switch_support(),
        }
    }
}

/// Arguments for Claude Code's `/usage` slash command in print mode. It runs locally
/// (`num_turns: 0`, no model call) and prints the same text as the interactive command.
pub const USAGE_ARGS: &[&str] = &[
    "-p",
    "/usage",
    "--output-format",
    "json",
    "--no-session-persistence",
];

pub fn collect_usage(runner: &dyn CommandRunner, observed_at: &str) -> ProviderUsageReport {
    let mut metrics = Vec::new();
    let official_state = match runner.find_executable(EXECUTABLE) {
        None => OfficialUsageState::Unavailable {
            reason: "claude CLI is not installed".to_string(),
        },
        Some(executable) => match runner.run(&executable, USAGE_ARGS, USAGE_COMMAND_TIMEOUT) {
            Err(err) => OfficialUsageState::Unavailable {
                reason: err.to_string(),
            },
            Ok(output) => match parse_usage_output(&output.stdout) {
                Ok(parsed) => {
                    metrics = parsed;
                    OfficialUsageState::Available
                }
                Err(reason) => OfficialUsageState::Unavailable {
                    reason: if output.success {
                        reason
                    } else {
                        first_non_empty_line(&output.stderr).unwrap_or(reason)
                    },
                },
            },
        },
    };

    ProviderUsageReport {
        provider: ProviderId::Claude,
        display_name: ProviderId::Claude.display_name(),
        official_state,
        metrics,
        observed_at: observed_at.to_string(),
    }
}

#[derive(Debug, Deserialize)]
struct ClaudePrintResult {
    #[serde(default)]
    result: Option<String>,
    #[serde(default)]
    is_error: Option<bool>,
    #[serde(default)]
    num_turns: Option<u64>,
}

/// Parses the `--output-format json` envelope (or plain text) printed for `/usage`.
fn parse_usage_output(stdout: &str) -> Result<Vec<UsageMetric>, String> {
    let text = match serde_json::from_str::<ClaudePrintResult>(stdout.trim()) {
        Ok(envelope) => {
            if envelope.num_turns.unwrap_or(0) > 0 {
                return Err(
                    "this claude version sent /usage to the model instead of running it; update Claude Code"
                        .to_string(),
                );
            }
            let text = envelope.result.unwrap_or_default();
            if envelope.is_error == Some(true) {
                return Err(first_non_empty_line(&text)
                    .unwrap_or_else(|| "claude /usage reported an error".to_string()));
            }
            text
        }
        Err(_) => stdout.to_string(),
    };

    let metrics: Vec<UsageMetric> = text.lines().filter_map(parse_usage_line).collect();
    if metrics.is_empty() {
        return Err(first_non_empty_line(&text)
            .map(|line| format!("no quota in claude /usage: {line}"))
            .unwrap_or_else(|| "claude /usage printed nothing".to_string()));
    }
    Ok(metrics)
}

/// `Current session: 44% used · 4h 41m of 5h · resets Dec 14, 12:30pm (Asia/Ho_Chi_Minh)`
/// `Current week (all models): 45% used · day 2 of 7 · resets Dec 19, 8pm (Asia/Ho_Chi_Minh)`
fn parse_usage_line(line: &str) -> Option<UsageMetric> {
    let line = line.trim();
    let (head, body) = line.split_once(':')?;
    let head = head.trim();
    let scope = head.strip_prefix("Current ")?;

    let mut used = None;
    let mut reset = None;
    for part in body.split('·').map(str::trim) {
        if let Some(pct) = part.strip_suffix("% used") {
            used = pct.trim().parse::<f64>().ok();
        } else if let Some(pct) = part.strip_suffix("% left") {
            used = pct.trim().parse::<f64>().ok().map(|left| 100.0 - left);
        } else if let Some(when) = part
            .strip_prefix("resets ")
            .or(part.strip_prefix("Resets "))
        {
            reset = Some(when.trim().to_string());
        }
    }
    let used = used?;

    let (name, label, window) = match scope.split_once('(') {
        None if scope.eq_ignore_ascii_case("session") => {
            ("session".to_string(), "Session".to_string(), "5h")
        }
        None => (slug(scope), capitalize(scope), ""),
        Some((period, models)) => {
            let models = models.trim_end_matches(')').trim();
            let window = if period.trim().eq_ignore_ascii_case("week") {
                "7d"
            } else {
                ""
            };
            let label = if models.eq_ignore_ascii_case("all models") {
                "All models".to_string()
            } else {
                capitalize(models)
            };
            (format!("{}-{}", slug(period), slug(models)), label, window)
        }
    };

    Some(UsageMetric::quota(
        UsageSource::Official,
        name,
        label,
        (!window.is_empty()).then_some(window),
        100.0 - used,
        reset,
    ))
}

fn slug(text: &str) -> String {
    text.trim()
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn capitalize(text: &str) -> String {
    let text = text.trim();
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

fn check_auth(runner: &dyn CommandRunner, executable: &Path) -> AuthStatus {
    let output = match runner.run(executable, &["auth", "status"], DEFAULT_COMMAND_TIMEOUT) {
        Ok(out) => out,
        Err(err) => {
            return AuthStatus::Unavailable {
                reason: err.to_string(),
            };
        }
    };

    if let Ok(parsed) = serde_json::from_str::<ClaudeAuthJson>(&output.stdout) {
        let is_logged_in = parsed.logged_in.unwrap_or(output.success);
        let method = parsed.auth_method.or(parsed.api_provider);
        if is_logged_in {
            return AuthStatus::Authenticated {
                method,
                detail: None,
            };
        }
        return AuthStatus::Unauthenticated { detail: method };
    }

    if output.success {
        AuthStatus::Authenticated {
            method: None,
            detail: first_non_empty_line(&output.stdout),
        }
    } else {
        AuthStatus::Unauthenticated {
            detail: first_non_empty_line(&output.stderr)
                .or_else(|| first_non_empty_line(&output.stdout)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::tests::MockRunner;

    #[test]
    fn claude_parses_json_auth_status_without_leaking_extra_fields() {
        let mut runner = MockRunner::new();
        runner.register_ok("claude", &["--version"], 0, "2.1.318 (Claude Code)\n");
        runner.register_ok(
            "claude",
            &["auth", "status"],
            0,
            r#"{"loggedIn":true,"authMethod":"claude.ai","email":"user@example.com"}"#,
        );

        let status = ClaudeAdapter.inspect(&runner);
        assert_eq!(
            status.auth,
            AuthStatus::Authenticated {
                method: Some("claude.ai".to_string()),
                detail: None,
            }
        );

        runner.register_ok(
            "claude",
            &["auth", "status"],
            1,
            r#"{"loggedIn":false,"authMethod":"none"}"#,
        );
        let status = ClaudeAdapter.inspect(&runner);
        assert!(matches!(status.auth, AuthStatus::Unauthenticated { .. }));
    }

    const PRO_USAGE: &str = "You are currently using your subscription to power your Claude Code usage\n\nCurrent session: 44% used · 4h 41m of 5h · resets Dec 14, 12:30pm (Asia/Ho_Chi_Minh)\nCurrent week (all models): 45% used · day 2 of 7 · resets Dec 19, 8pm (Asia/Ho_Chi_Minh)\nCurrent week (Sonnet only): 10% used · resets Dec 19, 8pm (Asia/Ho_Chi_Minh)\n\nWhat's contributing to your usage?\nLast 24h · 60 requests · 3 sessions\n  24%  Turn off MCP servers you don't use · 29k tokens per request";

    fn usage_report(stdout: &str) -> ProviderUsageReport {
        let mut runner = MockRunner::new();
        runner.register_ok("claude", USAGE_ARGS, 0, stdout);
        collect_usage(&runner, "2026-12-14T03:00:00Z")
    }

    #[test]
    fn claude_parses_usage_slash_command_json() {
        let envelope = serde_json::json!({
            "type": "result", "is_error": false, "num_turns": 0,
            "local_command": "usage", "result": PRO_USAGE,
        })
        .to_string();
        let report = usage_report(&envelope);
        assert_eq!(report.official_state, OfficialUsageState::Available);
        assert_eq!(report.metrics.len(), 3, "{:?}", report.metrics);

        let session = &report.metrics[0];
        assert_eq!(session.name, "session");
        assert_eq!(session.value, "56");
        assert_eq!(session.label.as_deref(), Some("Session"));
        assert_eq!(session.window.as_deref(), Some("5h"));
        assert_eq!(
            session.reset_at.as_deref(),
            Some("Dec 14, 12:30pm (Asia/Ho_Chi_Minh)")
        );

        assert_eq!(report.metrics[1].name, "week-all-models");
        assert_eq!(report.metrics[1].value, "55");
        assert_eq!(report.metrics[1].window.as_deref(), Some("7d"));
        assert_eq!(report.metrics[2].label.as_deref(), Some("Sonnet only"));
        assert_eq!(report.metrics[2].value, "90");
    }

    #[test]
    fn claude_usage_accepts_plain_text_and_rejects_model_turns() {
        assert_eq!(usage_report(PRO_USAGE).metrics.len(), 3);

        let api_key = r#"{"is_error":false,"num_turns":0,"result":"You are using an API key. /usage is only available for subscription plans."}"#;
        let report = usage_report(api_key);
        assert!(matches!(
            report.official_state,
            OfficialUsageState::Unavailable { ref reason } if reason.contains("API key")
        ));

        let model_turn = r#"{"is_error":false,"num_turns":1,"result":"Current session: 1% used"}"#;
        let report = usage_report(model_turn);
        assert!(report.metrics.is_empty());
    }
}
