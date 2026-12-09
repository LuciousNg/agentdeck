use std::path::PathBuf;

use clap::{Parser, Subcommand};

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
}
