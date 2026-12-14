use serde::Serialize;

use crate::cli::ConfigAction;
use crate::error::AppError;
use crate::logging::Logger;
use crate::storage::config::{AppConfig, OutputFormat};
use crate::system::paths::AppPaths;

/// Executes `agentdeck config` subcommands.
pub fn execute(action: ConfigAction, paths: &AppPaths, logger: Logger) -> Result<(), AppError> {
    match action {
        ConfigAction::Path => {
            logger.debug("config", "printing resolved application paths");
            println!("config_dir: {}", paths.config_dir.display());
            println!("data_dir: {}", paths.data_dir.display());
            println!("config_file: {}", paths.config_file.display());
            println!("accounts_file: {}", paths.accounts_file.display());
            println!("usage_history_file: {}", paths.usage_history_file.display());
            Ok(())
        }
        ConfigAction::Init => {
            logger.debug("config", "writing default configuration file");
            AppConfig::write_default(&paths.config_file)?;
            println!(
                "Created default configuration at '{}'",
                paths.config_file.display()
            );
            Ok(())
        }
        ConfigAction::Show => {
            logger.debug("config", "loading active configuration");
            let (cfg, from_file) = AppConfig::load_for_paths(paths)?;
            let source = if from_file { "file" } else { "default" };
            match cfg.output_format {
                OutputFormat::Text => {
                    println!("source: {source}");
                    println!("config_file: {}", paths.config_file.display());
                    println!("output_format: {}", cfg.output_format);
                    println!("refresh_interval_secs: {}", cfg.refresh_interval_secs);
                }
                OutputFormat::Json => {
                    let view = ConfigShowJson {
                        source,
                        config_file: paths.config_file.display().to_string(),
                        output_format: cfg.output_format,
                        refresh_interval_secs: cfg.refresh_interval_secs,
                    };
                    let json = serde_json::to_string(&view)
                        .map_err(|err| AppError::serialize("JSON output", err))?;
                    println!("{json}");
                }
            }
            Ok(())
        }
        ConfigAction::Validate => {
            logger.debug("config", "validating configuration file");
            let (cfg, from_file) = AppConfig::load_for_paths(paths)?;
            if from_file {
                println!(
                    "Configuration is valid ('{}'): output_format={}, refresh_interval_secs={}",
                    paths.config_file.display(),
                    cfg.output_format,
                    cfg.refresh_interval_secs
                );
            } else {
                println!(
                    "No configuration file at '{}'; default configuration is valid",
                    paths.config_file.display()
                );
            }
            Ok(())
        }
    }
}

#[derive(Serialize)]
struct ConfigShowJson {
    source: &'static str,
    config_file: String,
    output_format: OutputFormat,
    refresh_interval_secs: u64,
}
