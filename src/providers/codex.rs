use std::env;
use std::path::{Path, PathBuf};

use crate::providers::exec::{CommandRunner, DEFAULT_COMMAND_TIMEOUT};
use crate::providers::usage::{
    OfficialUsageState, ProviderUsageReport, UsageMetric, UsageSource, count_local_metadata_files,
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

pub fn collect_usage(_runner: &dyn CommandRunner, observed_at: &str) -> ProviderUsageReport {
    let mut metrics = Vec::new();
    if let Some(codex_home) = resolve_codex_home()
        && let Some(count) =
            count_local_metadata_files(&codex_home.join("sessions"), &["auth.json"])
    {
        metrics.push(UsageMetric {
            source: UsageSource::LocalSession,
            name: "local_session_files".to_string(),
            value: count.to_string(),
            unit: "files".to_string(),
            reset_at: None,
            note: Some("metadata file count under $CODEX_HOME/sessions".to_string()),
        });
    }

    ProviderUsageReport {
        provider: ProviderId::Codex,
        display_name: ProviderId::Codex.display_name(),
        official_state: OfficialUsageState::Unsupported {
            reason: "OpenAI Codex has no non-interactive usage CLI subcommand (interactive /status only)",
        },
        metrics,
        observed_at: observed_at.to_string(),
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
}
