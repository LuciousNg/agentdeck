use crate::providers::exec::CommandRunner;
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
