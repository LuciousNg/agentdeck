use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;

use crate::providers::exec::{CommandRunner, PtyStep};
use crate::providers::usage::{
    OfficialUsageState, ProviderUsageReport, UsageMetric, UsageSource, user_home_dir,
};
use crate::providers::{
    AuthStatus, ProviderAdapter, ProviderId, ProviderStatus, detect_cli_installation,
};
const EXECUTABLE: &str = "gemini";

#[derive(Debug, Default, Clone, Copy)]
pub struct GeminiAdapter;

impl ProviderAdapter for GeminiAdapter {
    fn id(&self) -> ProviderId {
        ProviderId::Gemini
    }

    fn inspect(&self, runner: &dyn CommandRunner) -> ProviderStatus {
        let install = detect_cli_installation(runner, EXECUTABLE);
        let auth = AuthStatus::Unsupported {
            reason: "Google Gemini CLI does not provide a dedicated non-interactive auth status command",
        };

        ProviderStatus {
            provider: ProviderId::Gemini,
            display_name: ProviderId::Gemini.display_name(),
            install,
            auth,
            switch_support: ProviderId::Gemini.switch_support(),
        }
    }
}

/// Gemini CLI prints quota only inside its interactive session: the `/model` dialog shows a
/// "Model usage" table (`Pro  ▬▬▬▬▬▬  42%  resets in 3h`) when signed in with Google.
pub const PTY_ARGS: &[&str] = &["--skip-trust"];
pub const PTY_STEPS: &[PtyStep] = &[
    PtyStep::WaitFor("Type your message"),
    PtyStep::Sleep(Duration::from_millis(600)),
    PtyStep::Send("/model"),
    PtyStep::Sleep(Duration::from_millis(700)),
    PtyStep::Send("\r"),
    PtyStep::WaitFor("Select Model"),
    // The dialog fetches quota after it opens.
    PtyStep::Sleep(Duration::from_millis(3000)),
];
const PTY_TIMEOUT: Duration = Duration::from_secs(45);
const BAR_CHAR: char = '\u{25AC}';

pub fn collect_usage(runner: &dyn CommandRunner, observed_at: &str) -> ProviderUsageReport {
    let mut metrics = Vec::new();
    let official_state = match (runner.find_executable(EXECUTABLE), selected_auth_type()) {
        (None, _) => OfficialUsageState::Unavailable {
            reason: "gemini CLI is not installed".to_string(),
        },
        (Some(_), Some(auth)) if auth == "gemini-api-key" => OfficialUsageState::Unsupported {
            reason: "Gemini CLI shows quota only when signed in with Google; this login uses an API key",
        },
        (Some(_), Some(auth)) if auth == "vertex-ai" => OfficialUsageState::Unsupported {
            reason: "Gemini CLI shows quota only when signed in with Google; this login uses Vertex AI",
        },
        (Some(executable), _) => {
            let cwd = probe_dir();
            match runner.run_pty(&executable, PTY_ARGS, &cwd, PTY_STEPS, PTY_TIMEOUT) {
                Err(err) => OfficialUsageState::Unavailable {
                    reason: format!("gemini /model: {err}"),
                },
                Ok(screen) => {
                    metrics = parse_model_usage(&screen);
                    if metrics.is_empty() {
                        OfficialUsageState::Unavailable {
                            reason: "gemini /model showed no quota table (sign in with Google to see quota)"
                                .to_string(),
                        }
                    } else {
                        OfficialUsageState::Available
                    }
                }
            }
        }
    };

    ProviderUsageReport {
        provider: ProviderId::Gemini,
        display_name: ProviderId::Gemini.display_name(),
        official_state,
        metrics,
        observed_at: observed_at.to_string(),
    }
}

/// `security.auth.selectedType` from `~/.gemini/settings.json`, e.g. `oauth-personal`.
fn selected_auth_type() -> Option<String> {
    let path = user_home_dir()?.join(".gemini").join("settings.json");
    let settings: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    settings
        .pointer("/security/auth/selectedType")
        .or_else(|| settings.get("selectedAuthType"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// An empty working directory, so the probe session never reads a real project.
fn probe_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("agentdeck-gemini-probe");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Reads rows of the "Model usage" table: `name  ▬▬▬▬  42%  resets in 3h 2m`.
fn parse_model_usage(screen: &str) -> Vec<UsageMetric> {
    screen
        .lines()
        .filter_map(|raw| {
            let line = raw.trim_matches(|c: char| c == '│' || c == '║' || c.is_whitespace());
            let first_bar = line.find(BAR_CHAR)?;
            let name = line[..first_bar].trim().trim_start_matches(['●', '>', ' ']);
            let after = line[first_bar..].trim_start_matches(BAR_CHAR).trim_start();
            let (pct, reset) = after.split_once('%')?;
            let used: f64 = pct.trim().parse().ok()?;
            // The footer's context meter reads "NN% used"; quota rows never do.
            if name.is_empty() || reset.trim_start().starts_with("used") {
                return None;
            }
            let reset = reset.trim();
            Some(UsageMetric::quota(
                UsageSource::Official,
                format!("gemini-{}", name.to_ascii_lowercase().replace(' ', "-")),
                name.to_string(),
                None,
                100.0 - used,
                (!reset.is_empty()).then(|| reset.to_string()),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::InstallStatus;
    use crate::providers::tests::MockRunner;

    #[test]
    fn gemini_detects_install_and_reports_unsupported_auth() {
        let mut runner = MockRunner::new();
        runner.register_ok("gemini", &["--version"], 0, "0.10.0\n");

        let status = GeminiAdapter.inspect(&runner);
        assert!(matches!(
            status.install,
            InstallStatus::Installed {
                version: Some(ref v),
                ..
            } if v == "0.10.0"
        ));
        assert!(matches!(status.auth, AuthStatus::Unsupported { .. }));
    }

    #[test]
    fn gemini_parses_model_usage_table_from_screen() {
        let screen = "\
│  Select Model                                                         │
│  ● 1. Auto                                                            │
│  Model usage                                                          │
│  Pro         ▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬  42%  resets in 3h 12m            │
│  Flash       ▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬  0%                                │
│  Flash Lite  ▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬▬  100% resets in 20h               │
│  (Press Esc to close)                                                 │";
        let metrics = parse_model_usage(screen);
        assert_eq!(metrics.len(), 3, "{metrics:?}");
        assert_eq!(metrics[0].label.as_deref(), Some("Pro"));
        assert_eq!(metrics[0].value, "58");
        assert_eq!(metrics[0].reset_at.as_deref(), Some("resets in 3h 12m"));
        assert_eq!(metrics[1].value, "100");
        assert_eq!(metrics[1].reset_at, None);
        assert_eq!(metrics[2].name, "gemini-flash-lite");
        assert_eq!(metrics[2].value, "0");
    }

    #[test]
    fn gemini_ignores_screens_without_quota() {
        assert!(parse_model_usage("│ Select Model │\n│ ● 1. gemini-2.5-pro │").is_empty());
    }

    /// Drives the real `gemini` binary through `/model`. Run with
    /// `cargo test gemini_live_pty -- --ignored --nocapture`.
    #[test]
    #[ignore = "starts the real gemini CLI"]
    fn gemini_live_pty() {
        use crate::providers::exec::SystemCommandRunner;
        let runner = SystemCommandRunner;
        let exe = runner.find_executable(EXECUTABLE).expect("gemini on PATH");
        let screen = runner
            .run_pty(&exe, PTY_ARGS, &probe_dir(), PTY_STEPS, PTY_TIMEOUT)
            .expect("pty session");
        println!("{screen}");
        assert!(screen.contains("Select Model"));
        println!("parsed: {:?}", parse_model_usage(&screen));
    }
}
