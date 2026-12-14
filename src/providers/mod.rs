pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod exec;
pub mod gemini;
pub mod pty;
pub mod usage;

use std::fmt;
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

use crate::providers::exec::{CommandRunner, DEFAULT_COMMAND_TIMEOUT};

/// Supported AI coding providers in AgentDeck.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    Codex,
    #[value(alias = "cc")]
    Claude,
    #[value(alias = "agy")]
    Antigravity,
    Gemini,
}

impl ProviderId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Antigravity => "antigravity",
            Self::Gemini => "gemini",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Codex => "OpenAI Codex",
            Self::Claude => "Anthropic Claude Code",
            Self::Antigravity => "Google Antigravity",
            Self::Gemini => "Google Gemini CLI",
        }
    }

    /// Short name for compact displays.
    pub fn short_name(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::Antigravity => "Antigravity",
            Self::Gemini => "Gemini CLI",
        }
    }

    /// Name of the provider's CLI executable on `PATH`.
    pub fn executable(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Antigravity => "agy",
            Self::Gemini => "gemini",
        }
    }

    /// Documented account-switching capability for this provider.
    pub fn switch_support(self) -> SwitchSupport {
        match self {
            Self::Codex => SwitchSupport::Partial {
                guidance: "OpenAI Codex has no native account-switch command; run 'agentdeck account env codex <alias>' to point CODEX_HOME at the profile's own directory in the current shell, then 'codex login' once",
            },
            Self::Claude => SwitchSupport::Partial {
                guidance: "Anthropic Claude Code has no native 'switch' subcommand; run 'agentdeck account env claude <alias>' to point CLAUDE_CONFIG_DIR at the profile's own directory in the current shell, then 'claude auth login' once",
            },
            Self::Antigravity => SwitchSupport::Unsupported {
                guidance: "Google Antigravity does not provide non-interactive account switching; use '/logout' inside agy and re-authenticate on next launch",
            },
            Self::Gemini => SwitchSupport::Unsupported {
                guidance: "Google Gemini CLI does not provide native non-interactive account switching; use '/auth' inside a gemini session to change authentication",
            },
        }
    }
}

impl fmt::Display for ProviderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Documented level of account-switching support for a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "level", rename_all = "lowercase")]
pub enum SwitchSupport {
    Unsupported { guidance: &'static str },
    Partial { guidance: &'static str },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum InstallStatus {
    Installed {
        executable: PathBuf,
        version: Option<String>,
    },
    NotInstalled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AuthStatus {
    Authenticated {
        #[serde(skip_serializing_if = "Option::is_none")]
        method: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    Unauthenticated {
        #[serde(skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    Unsupported {
        reason: &'static str,
    },
    Unavailable {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProviderStatus {
    pub provider: ProviderId,
    pub display_name: &'static str,
    pub install: InstallStatus,
    pub auth: AuthStatus,
    pub switch_support: SwitchSupport,
}

/// Independent integration boundary for each supported provider.
pub trait ProviderAdapter {
    fn id(&self) -> ProviderId;
    fn inspect(&self, runner: &dyn CommandRunner) -> ProviderStatus;
}

/// Inspects all requested providers independently so one missing/failing provider never blocks others.
pub fn inspect_all(runner: &dyn CommandRunner, filter: Option<ProviderId>) -> Vec<ProviderStatus> {
    let adapters: [&dyn ProviderAdapter; 4] = [
        &codex::CodexAdapter,
        &claude::ClaudeAdapter,
        &antigravity::AntigravityAdapter,
        &gemini::GeminiAdapter,
    ];

    adapters
        .into_iter()
        .filter(|adapter| filter.is_none_or(|target| adapter.id() == target))
        .map(|adapter| adapter.inspect(runner))
        .collect()
}

pub(crate) fn detect_cli_installation(
    runner: &dyn CommandRunner,
    executable_name: &str,
) -> InstallStatus {
    let Some(executable) = runner.find_executable(executable_name) else {
        return InstallStatus::NotInstalled;
    };

    let version = probe_version(runner, &executable);
    InstallStatus::Installed {
        executable,
        version,
    }
}

fn probe_version(runner: &dyn CommandRunner, executable: &Path) -> Option<String> {
    let output = runner
        .run(executable, &["--version"], DEFAULT_COMMAND_TIMEOUT)
        .ok()?;
    if !output.success {
        return None;
    }

    first_non_empty_line(&output.stdout).or_else(|| first_non_empty_line(&output.stderr))
}

pub(crate) fn first_non_empty_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(ToOwned::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::exec::{CommandOutput, ExecError, PtyStep};
    use std::collections::HashMap;
    use std::time::Duration;

    pub(crate) struct MockRunner {
        pub executables: HashMap<String, PathBuf>,
        pub outputs: HashMap<(PathBuf, Vec<String>), Result<CommandOutput, ExecError>>,
        /// Stdout returned by `converse` (JSON-RPC servers).
        pub converse_output: Option<String>,
        /// Screen text returned by `run_pty`.
        pub pty_output: Option<String>,
    }

    impl MockRunner {
        pub fn new() -> Self {
            Self {
                executables: HashMap::new(),
                outputs: HashMap::new(),
                converse_output: None,
                pty_output: None,
            }
        }

        pub fn register_ok(&mut self, name: &str, args: &[&str], code: i32, stdout: &str) {
            let path = PathBuf::from(format!("/mock/bin/{name}"));
            self.executables.insert(name.to_string(), path.clone());
            self.outputs.insert(
                (path, args.iter().map(|s| (*s).to_string()).collect()),
                Ok(CommandOutput {
                    status_code: Some(code),
                    success: code == 0,
                    stdout: stdout.to_string(),
                    stderr: String::new(),
                }),
            );
        }
    }

    impl CommandRunner for MockRunner {
        fn find_executable(&self, name: &str) -> Option<PathBuf> {
            self.executables.get(name).cloned()
        }

        fn run(
            &self,
            program: &Path,
            args: &[&str],
            _timeout: Duration,
        ) -> Result<CommandOutput, ExecError> {
            let key = (
                program.to_path_buf(),
                args.iter().map(|s| (*s).to_string()).collect(),
            );
            match self.outputs.get(&key) {
                Some(Ok(out)) => Ok(out.clone()),
                Some(Err(ExecError::Timeout(d))) => Err(ExecError::Timeout(*d)),
                Some(Err(ExecError::Io(e))) => {
                    Err(ExecError::Io(std::io::Error::new(e.kind(), e.to_string())))
                }
                None => Ok(CommandOutput {
                    status_code: Some(1),
                    success: false,
                    stdout: String::new(),
                    stderr: "unexpected mock invocation".to_string(),
                }),
            }
        }

        fn converse(
            &self,
            _program: &Path,
            _args: &[&str],
            _input: &str,
            _done: &dyn Fn(&str) -> bool,
            timeout: Duration,
        ) -> Result<String, ExecError> {
            self.converse_output
                .clone()
                .ok_or(ExecError::Timeout(timeout))
        }

        fn run_pty(
            &self,
            _program: &Path,
            _args: &[&str],
            _cwd: &Path,
            _steps: &[PtyStep],
            timeout: Duration,
        ) -> Result<String, ExecError> {
            self.pty_output.clone().ok_or(ExecError::Timeout(timeout))
        }
    }

    #[test]
    fn provider_switch_support_is_explicit_and_non_empty() {
        for provider in [
            ProviderId::Codex,
            ProviderId::Claude,
            ProviderId::Antigravity,
            ProviderId::Gemini,
        ] {
            match provider.switch_support() {
                SwitchSupport::Unsupported { guidance } | SwitchSupport::Partial { guidance } => {
                    assert!(!guidance.is_empty());
                }
            }
        }
    }

    #[test]
    fn missing_provider_does_not_break_other_providers() {
        let mut runner = MockRunner::new();
        runner.register_ok("codex", &["--version"], 0, "codex 0.1.0\n");
        runner.register_ok(
            "codex",
            &["login", "status"],
            0,
            "Logged in using ChatGPT\n",
        );

        let statuses = inspect_all(&runner, None);
        assert_eq!(statuses.len(), 4);
        assert!(matches!(
            statuses[0].install,
            InstallStatus::Installed { .. }
        ));
        assert!(matches!(statuses[1].install, InstallStatus::NotInstalled));
        assert!(matches!(statuses[2].install, InstallStatus::NotInstalled));
        assert!(matches!(statuses[3].install, InstallStatus::NotInstalled));
    }
}
