use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

use crate::providers::ProviderId;

/// Cheat sheet printed under `agentdeck help` / `agentdeck -h`.
const QUICK_REFERENCE: &str = "\
Quick reference:
  Quota
    agentdeck                        check quota of every installed provider
    agentdeck u <provider>           one provider (usage, quota)
    agentdeck u -H [-n 10]           quota history
    agentdeck u --json               JSON output
  Interface
    agentdeck ui                     interactive view (tui)
  Providers
    agentdeck st [provider]          install and sign-in status (status)
  Accounts
    agentdeck account list           list profiles
    agentdeck account add <p> <alias> [--label <text>]
    agentdeck account rename <p> <old> <new>
    agentdeck account remove <p> <alias>
    agentdeck account env <p> <alias>    use this profile in the current shell
  Data
    agentdeck backup export|restore <file>
    agentdeck config path|init|show|validate
    agentdeck data delete [--yes]

Providers: codex, claude (cc), antigravity (agy), gemini
More: agentdeck help <command>";

#[derive(Debug, Parser)]
#[command(
    name = "agentdeck",
    version,
    about = "Personal terminal tool for managing AI coding providers and accounts",
    after_help = QUICK_REFERENCE
)]
pub struct Cli {
    /// Path to a custom TOML configuration file.
    #[arg(long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,

    /// Enable verbose diagnostic output on stderr.
    #[arg(short, long, global = true)]
    pub verbose: bool,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

impl Cli {
    /// The command to run; plain `agentdeck` checks quota.
    pub fn command_or_default(self) -> Commands {
        self.command
            .unwrap_or(Commands::Usage(UsageArgs::default()))
    }
}

/// Options of `agentdeck usage`.
#[derive(Debug, Default, Clone, clap::Args)]
pub struct UsageArgs {
    /// Only check this provider: codex, claude (cc), antigravity (agy), gemini.
    #[arg(value_enum, value_name = "PROVIDER")]
    pub provider: Option<ProviderId>,
    #[arg(
        long = "provider",
        value_enum,
        hide = true,
        conflicts_with = "provider"
    )]
    pub provider_flag: Option<ProviderId>,
    /// Show recorded quota history instead of the current cards.
    #[arg(short = 'H', long)]
    pub history: bool,
    /// Number of history entries to show (with --history).
    #[arg(short = 'n', long, default_value_t = 20, value_name = "N")]
    pub limit: usize,
    /// Print JSON instead of text.
    #[arg(long)]
    pub json: bool,
}

impl UsageArgs {
    pub fn provider(&self) -> Option<ProviderId> {
        self.provider.or(self.provider_flag)
    }
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Inspect and manage AgentDeck configuration.
    #[command(display_order = 6)]
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Manage AgentDeck account profiles and aliases.
    #[command(display_order = 4)]
    Account {
        #[command(subcommand)]
        action: AccountAction,
    },
    /// Export and restore AgentDeck metadata backups (excludes provider credentials).
    #[command(display_order = 5)]
    Backup {
        #[command(subcommand)]
        action: BackupAction,
    },
    /// Inspect installed AI coding providers and supported authentication status.
    #[command(visible_alias = "st", display_order = 3)]
    Status {
        /// Only inspect this provider.
        #[arg(value_enum, value_name = "PROVIDER")]
        provider: Option<ProviderId>,
        #[arg(
            long = "provider",
            value_enum,
            hide = true,
            conflicts_with = "provider"
        )]
        provider_flag: Option<ProviderId>,
    },
    /// Check remaining quota now (default command) by asking each provider CLI.
    #[command(visible_aliases = ["u", "quota"], display_order = 1)]
    Usage(UsageArgs),
    /// Manage AgentDeck's own local files.
    #[command(display_order = 7)]
    Data {
        #[command(subcommand)]
        action: DataAction,
    },
    /// Launch the compact interactive terminal interface.
    #[command(visible_alias = "ui", display_order = 2)]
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
                Some(Commands::Config {
                    action: ConfigAction::Validate
                })
            ));
        }
    }

    #[test]
    fn parses_config_show() {
        let parsed = Cli::try_parse_from(["agentdeck", "config", "show"]);
        assert!(matches!(
            parsed,
            Ok(Cli {
                command: Some(Commands::Config {
                    action: ConfigAction::Show
                }),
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
                command: Some(Commands::Account {
                    action: AccountAction::Add {
                        provider: ProviderId::Codex,
                        ..
                    }
                }),
                ..
            })
        ));

        let restore =
            Cli::try_parse_from(["agentdeck", "backup", "restore", "backup.toml", "--dry-run"]);
        assert!(matches!(
            restore,
            Ok(Cli {
                command: Some(Commands::Backup {
                    action: BackupAction::Restore { dry_run: true, .. }
                }),
                ..
            })
        ));

        for args in [
            &["agentdeck", "status", "claude"][..],
            &["agentdeck", "status", "--provider", "claude"],
            &["agentdeck", "st", "cc"],
        ] {
            let status = Cli::try_parse_from(args).map(Cli::command_or_default);
            assert!(
                matches!(
                    status,
                    Ok(Commands::Status {
                        provider: Some(ProviderId::Claude),
                        ..
                    } | Commands::Status {
                        provider_flag: Some(ProviderId::Claude),
                        ..
                    })
                ),
                "{args:?}"
            );
        }

        let usage = Cli::try_parse_from(["agentdeck", "usage", "agy", "-H", "-n", "5"])
            .map(Cli::command_or_default);
        assert!(matches!(
            usage,
            Ok(Commands::Usage(UsageArgs {
                provider: Some(ProviderId::Antigravity),
                history: true,
                limit: 5,
                ..
            }))
        ));
        assert!(Cli::try_parse_from(["agentdeck", "usage", "history"]).is_err());
        assert!(
            Cli::try_parse_from(["agentdeck", "usage", "codex", "--provider", "codex"]).is_err()
        );

        let bare = Cli::try_parse_from(["agentdeck"]).map(Cli::command_or_default);
        assert!(matches!(
            bare,
            Ok(Commands::Usage(UsageArgs {
                provider: None,
                history: false,
                ..
            }))
        ));

        let help = Cli::command().render_help().to_string();
        assert!(help.contains("Quick reference:"), "{help}");
        assert!(help.find("usage").unwrap_or(usize::MAX) < help.find("config").unwrap_or(0));

        for args in [&["agentdeck", "tui"][..], &["agentdeck", "ui"]] {
            let tui = Cli::try_parse_from(args).map(Cli::command_or_default);
            assert!(matches!(tui, Ok(Commands::Tui)), "{args:?}");
        }
    }
}
