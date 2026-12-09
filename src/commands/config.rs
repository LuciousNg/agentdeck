use std::fmt::Write as _;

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
                    let config_file = escape_json_str(&paths.config_file.display().to_string());
                    println!(
                        "{{\"source\":\"{source}\",\"config_file\":\"{config_file}\",\"output_format\":\"{}\",\"refresh_interval_secs\":{}}}",
                        cfg.output_format, cfg.refresh_interval_secs
                    );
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

fn escape_json_str(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::escape_json_str;

    #[test]
    fn json_escaping_handles_windows_paths_and_quotes() {
        assert_eq!(
            escape_json_str(r#"C:\Users\dev\"agentdeck"\config.toml"#),
            r#"C:\\Users\\dev\\\"agentdeck\"\\config.toml"#
        );
    }
}
