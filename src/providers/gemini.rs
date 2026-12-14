use crate::providers::exec::CommandRunner;
use crate::providers::usage::{
    OfficialUsageState, ProviderUsageReport, UsageMetric, UsageSource, count_local_metadata_files,
    user_home_dir,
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

pub fn collect_usage(_runner: &dyn CommandRunner, observed_at: &str) -> ProviderUsageReport {
    let mut metrics = Vec::new();
    if let Some(home) = user_home_dir()
        && let Some(count) = count_local_metadata_files(
            &home.join(".gemini"),
            &["oauth_creds.json", "antigravity-cli"],
        )
    {
        metrics.push(UsageMetric {
            source: UsageSource::LocalSession,
            name: "local_state_files".to_string(),
            value: count.to_string(),
            unit: "files".to_string(),
            reset_at: None,
            note: Some(
                "non-credential file count under ~/.gemini, excluding antigravity-cli".to_string(),
            ),
        });
    }

    ProviderUsageReport {
        provider: ProviderId::Gemini,
        display_name: ProviderId::Gemini.display_name(),
        official_state: OfficialUsageState::Unsupported {
            reason: "Google Gemini CLI has no non-interactive usage CLI subcommand (interactive /stats only)",
        },
        metrics,
        observed_at: observed_at.to_string(),
    }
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
}
