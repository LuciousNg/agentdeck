use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

use crate::providers::ProviderId;

#[derive(Debug, Parser)]
#[command(
    name = "agentdeck",
    version,
    about = "Personal terminal tool for managing AI coding providers and accounts"
)]
pub struct Cli {
    /// Path to a custom TOML configuration file.
    #[arg(long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,

    /// Enable verbose diagnostic output on stderr.
    #[arg(short, long, global = true)]
    pub verbose: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Inspect and manage AgentDeck configuration.
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Manage AgentDeck account profiles and aliases.
    Account {
        #[command(subcommand)]
        action: AccountAction,
    },
    /// Export and restore AgentDeck metadata backups (excludes provider credentials).
    Backup {
        #[command(subcommand)]
        action: BackupAction,
    },
    /// Inspect installed AI coding providers and supported authentication status.
    Status {
        /// Filter status check to a single provider.
        #[arg(long, value_enum)]
        provider: Option<ProviderId>,
    },
    /// Inspect supported provider usage and local session metadata.
    Usage {
        /// Filter usage check to a single provider.
        #[arg(long, value_enum)]
        provider: Option<ProviderId>,
        /// Record collected metrics into local usage history.
        #[arg(long)]
        record: bool,
        #[command(subcommand)]
        action: Option<UsageAction>,
    },
    /// Manage AgentDeck's own local files.
    Data {
        #[command(subcommand)]
        action: DataAction,
    },
    /// Launch the compact interactive terminal interface.
    Tui,
}

#[derive(Debug, Subcommand)]
pub enum DataAction {
    /// Delete AgentDeck configuration, account metadata, usage history, and restore copies.
    /// Provider files and credentials are never touched.
    Delete {
        /// Delete without asking; without this flag the files are only listed.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum UsageAction {
    /// View recorded usage snapshots from local history.
    History {
        /// Filter history entries by provider.
        #[arg(long, value_enum)]
        provider: Option<ProviderId>,
        /// Maximum number of recent entries to display.
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
}

#[derive(Debug, Subcommand)]
pub enum ConfigAction {
    /// Print resolved AgentDeck configuration and data paths.
    Path,
    /// Create a default configuration file if it does not exist.
    Init,
    /// Display the active configuration values.
    Show,
    /// Load and validate the active configuration file.
    Validate,
}

#[derive(Debug, Subcommand)]
pub enum AccountAction {
    /// List AgentDeck-managed account profiles.
    List {
        /// Filter profiles by provider.
        #[arg(long, value_enum)]
        provider: Option<ProviderId>,
    },
    /// Add a new AgentDeck-managed account profile.
    Add {
        /// Target provider.
        #[arg(value_enum)]
        provider: ProviderId,
        /// Short unique alias for this profile.
        alias: String,
        /// Optional human-readable label.
        #[arg(long)]
        label: Option<String>,
        /// Optional non-secret provider account reference.
        #[arg(long)]
        reference: Option<String>,
    },
    /// Rename an existing AgentDeck account profile alias.
    Rename {
        /// Target provider.
        #[arg(value_enum)]
        provider: ProviderId,
        /// Existing profile alias.
        old_alias: String,
        /// New profile alias.
        new_alias: String,
    },
    /// Remove an AgentDeck account profile.
    Remove {
        /// Target provider.
        #[arg(value_enum)]
        provider: ProviderId,
        /// Profile alias to remove.
        alias: String,
    },
    /// Print shell commands that point a provider CLI at this profile's isolated
    /// configuration directory (Claude Code and Codex only).
    Env {
        /// Target provider.
        #[arg(value_enum)]
        provider: ProviderId,
        /// Profile alias.
        alias: String,
        /// Shell syntax to print; defaults to PowerShell on Windows and POSIX sh elsewhere.
        #[arg(long, value_enum)]
        shell: Option<ShellKind>,
    },
    /// Attempt to switch the active account for a provider (reports unsupported capabilities honestly).
    Switch {
        /// Target provider.
        #[arg(value_enum)]
        provider: ProviderId,
        /// Profile alias to switch to.
        alias: String,
    },
}

/// Shell syntax for `account env` output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ShellKind {
    Powershell,
    Posix,
    Cmd,
}

impl ShellKind {
    pub fn platform_default() -> Self {
        if cfg!(target_os = "windows") {
            Self::Powershell
        } else {
            Self::Posix
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum BackupAction {
    /// Export AgentDeck configuration and account metadata to a TOML backup file.
    Export {
        /// Destination backup file path.
        path: PathBuf,
    },
    /// Validate and restore AgentDeck configuration and account metadata from a backup file.
    Restore {
        /// Source backup file path.
        path: PathBuf,
        /// Preview what would be imported without modifying local files.
        #[arg(long)]
        dry_run: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_config_validate_with_override() {
        let parsed = Cli::try_parse_from([
            "agentdeck",
            "--verbose",
            "--config",
            "custom.toml",
            "config",
            "validate",
        ]);
        assert!(parsed.is_ok());
        if let Ok(cli) = parsed {
            assert!(cli.verbose);
            assert_eq!(cli.config, Some(PathBuf::from("custom.toml")));
            assert!(matches!(
                cli.command,
                Commands::Config {
                    action: ConfigAction::Validate
                }
            ));
        }
    }

    #[test]
    fn parses_config_show() {
        let parsed = Cli::try_parse_from(["agentdeck", "config", "show"]);
        assert!(matches!(
            parsed,
            Ok(Cli {
                command: Commands::Config {
                    action: ConfigAction::Show
                },
                ..
            })
        ));
    }

    #[test]
    fn parses_account_and_backup_commands() {
        let add = Cli::try_parse_from([
            "agentdeck",
            "account",
            "add",
            "codex",
            "work",
            "--label",
            "Work Profile",
        ]);
        assert!(matches!(
            add,
            Ok(Cli {
                command: Commands::Account {
                    action: AccountAction::Add {
                        provider: ProviderId::Codex,
                        ..
                    }
                },
                ..
            })
        ));

        let restore =
            Cli::try_parse_from(["agentdeck", "backup", "restore", "backup.toml", "--dry-run"]);
        assert!(matches!(
            restore,
            Ok(Cli {
                command: Commands::Backup {
                    action: BackupAction::Restore { dry_run: true, .. }
                },
                ..
            })
        ));

        let status = Cli::try_parse_from(["agentdeck", "status", "--provider", "claude"]);
        assert!(matches!(
            status,
            Ok(Cli {
                command: Commands::Status {
                    provider: Some(ProviderId::Claude)
                },
                ..
            })
        ));

        let usage = Cli::try_parse_from(["agentdeck", "usage", "--record"]);
        assert!(matches!(
            usage,
            Ok(Cli {
                command: Commands::Usage {
                    record: true,
                    action: None,
                    ..
                },
                ..
            })
        ));

        let tui = Cli::try_parse_from(["agentdeck", "tui"]);
        assert!(matches!(
            tui,
            Ok(Cli {
                command: Commands::Tui,
                ..
            })
        ));
    }
}
