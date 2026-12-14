use std::env;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::providers::exec::{CommandRunner, DEFAULT_COMMAND_TIMEOUT};
use crate::providers::usage::{
    OfficialUsageState, ProviderUsageReport, UsageMetric, UsageSource, count_local_metadata_files,
    user_home_dir,
};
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

pub fn collect_usage(_runner: &dyn CommandRunner, observed_at: &str) -> ProviderUsageReport {
    let mut metrics = Vec::new();
    if let Some(claude_dir) = resolve_claude_projects_root()
        && let Some(count) =
            count_local_metadata_files(&claude_dir.join("projects"), &[".credentials.json"])
    {
        metrics.push(UsageMetric {
            source: UsageSource::LocalSession,
            name: "local_project_files".to_string(),
            value: count.to_string(),
            unit: "files".to_string(),
            reset_at: None,
            note: Some("metadata file count under Claude projects directory".to_string()),
        });
    }

    ProviderUsageReport {
        provider: ProviderId::Claude,
        display_name: ProviderId::Claude.display_name(),
        official_state: OfficialUsageState::Unsupported {
            reason: "Anthropic Claude Code has no non-interactive usage CLI subcommand (interactive /usage only)",
        },
        metrics,
        observed_at: observed_at.to_string(),
    }
}

fn resolve_claude_projects_root() -> Option<PathBuf> {
    if let Some(custom) = env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(custom));
    }
    user_home_dir().map(|home| home.join(".claude"))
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
}
