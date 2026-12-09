use crate::providers::exec::CommandRunner;
use crate::providers::{
    AuthStatus, ProviderAdapter, ProviderId, ProviderStatus, detect_cli_installation,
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
}
