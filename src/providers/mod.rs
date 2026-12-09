use std::fmt;

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

/// Supported AI coding providers in AgentDeck.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    Codex,
    Claude,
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

    /// Documented account-switching capability for this provider.
    pub fn switch_support(self) -> SwitchSupport {
        match self {
            Self::Codex => SwitchSupport::Unsupported {
                guidance: "OpenAI Codex does not provide a native account-switch command; use 'codex logout' followed by 'codex login', or isolate environments with CODEX_HOME",
            },
            Self::Claude => SwitchSupport::Partial {
                guidance: "Anthropic Claude Code has no native 'switch' subcommand; isolate account profiles with CLAUDE_CONFIG_DIR alongside 'claude auth login' and 'claude auth logout'",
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchSupport {
    Unsupported { guidance: &'static str },
    Partial { guidance: &'static str },
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
