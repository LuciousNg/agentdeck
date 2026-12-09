use std::path::Path;

use serde_json::Value;

use crate::providers::exec::{CommandRunner, DEFAULT_COMMAND_TIMEOUT};
use crate::providers::usage::{
    OfficialUsageState, ProviderUsageReport, UsageMetric, UsageSource, user_home_dir,
};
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

    if let Some(home) = user_home_dir() {
        let settings_path = home
            .join(".gemini")
            .join("antigravity-cli")
            .join("settings.json");
        if settings_path.is_file() {
            metrics.push(UsageMetric {
                source: UsageSource::LocalSession,
                name: "settings_file".to_string(),
                value: "1".to_string(),
                unit: "present".to_string(),
                reset_at: None,
                note: Some("antigravity-cli settings.json detected".to_string()),
            });
        }
    }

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
    let output = match runner.run(executable, &["usage", "--json"], DEFAULT_COMMAND_TIMEOUT) {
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

    let parsed: Value = match serde_json::from_str(&output.stdout) {
        Ok(val) => val,
        Err(err) => {
            return OfficialUsageState::Unavailable {
                reason: format!("failed to parse agy usage --json output: {err}"),
            };
        }
    };

    let extracted = extract_agy_metrics(&parsed);
    if extracted.is_empty() {
        return OfficialUsageState::Unavailable {
            reason: "agy usage --json returned no recognized quota entries".to_string(),
        };
    }

    metrics.extend(extracted);
    OfficialUsageState::Available
}

fn extract_agy_metrics(value: &Value) -> Vec<UsageMetric> {
    let items: Option<&Vec<Value>> = match value {
        Value::Array(arr) => Some(arr),
        Value::Object(map) => ["models", "quotas", "usage", "items"]
            .iter()
            .find_map(|key| map.get(*key).and_then(Value::as_array)),
        _ => None,
    };

    let Some(entries) = items else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for entry in entries {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let name = ["model", "name", "id"]
            .iter()
            .find_map(|k| obj.get(*k).and_then(Value::as_str))
            .map(ToOwned::to_owned);
        let Some(name) = name else {
            continue;
        };

        let percent_val = [
            "remainingPercentage",
            "remaining_percentage",
            "remainingPercent",
            "remaining_percent",
        ]
        .iter()
        .find_map(|k| obj.get(*k).and_then(value_to_string));

        let (val_str, unit) = if let Some(v) = percent_val {
            (v, "percent".to_string())
        } else if let Some(v) = ["remaining", "quota"]
            .iter()
            .find_map(|k| obj.get(*k).and_then(value_to_string))
        {
            (v, "units".to_string())
        } else {
            continue;
        };

        let reset_at = ["resetAt", "reset_at", "resetsAt", "resetsIn", "reset_in"]
            .iter()
            .find_map(|k| obj.get(*k).and_then(value_to_string));

        out.push(UsageMetric {
            source: UsageSource::Official,
            name,
            value: val_str,
            unit,
            reset_at,
            note: None,
        });
    }

    out
}

fn value_to_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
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

    #[test]
    fn antigravity_collects_official_usage_json() {
        let mut runner = MockRunner::new();
        runner.register_ok(
            "agy",
            &["usage", "--json"],
            0,
            r#"{"models":[{"model":"gemini-2.5-pro","remainingPercentage":78,"resetAt":"2026-12-09T22:00:00Z"}]}"#,
        );

        let report = collect_usage(&runner, "2026-12-09T21:15:00Z");
        assert_eq!(report.official_state, OfficialUsageState::Available);
        assert!(report.metrics.iter().any(|m| {
            m.source == UsageSource::Official
                && m.name == "gemini-2.5-pro"
                && m.value == "78"
                && m.unit == "percent"
                && m.reset_at.as_deref() == Some("2026-12-09T22:00:00Z")
        }));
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
