use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::AppError;

const MIN_REFRESH_INTERVAL_SECS: u64 = 5;
const MAX_REFRESH_INTERVAL_SECS: u64 = 86_400;

/// Supported CLI output formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    #[default]
    Text,
    Json,
}

/// Non-secret user preferences and application configuration stored in TOML.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppConfig {
    pub output_format: OutputFormat,
    pub refresh_interval_secs: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            output_format: OutputFormat::Text,
            refresh_interval_secs: 60,
        }
    }
}

impl AppConfig {
    /// Loads configuration from `path` if it exists, otherwise returns defaults.
    pub fn load_or_default(path: &Path) -> Result<(Self, bool), AppError> {
        if !path.exists() {
            let cfg = Self::default();
            cfg.validate()?;
            return Ok((cfg, false));
        }

        let cfg = Self::load_strict(path)?;
        Ok((cfg, true))
    }

    /// Loads and validates configuration from an existing file at `path`.
    pub fn load_strict(path: &Path) -> Result<Self, AppError> {
        let content = fs::read_to_string(path)
            .map_err(|err| AppError::io("read configuration file", Some(path.to_path_buf()), err))?;

        let cfg: Self = toml::from_str(&content).map_err(|source| AppError::ConfigParse {
            path: path.to_path_buf(),
            source,
        })?;

        cfg.validate()?;
        Ok(cfg)
    }

    /// Validates configuration constraints.
    pub fn validate(&self) -> Result<(), AppError> {
        if self.refresh_interval_secs < MIN_REFRESH_INTERVAL_SECS
            || self.refresh_interval_secs > MAX_REFRESH_INTERVAL_SECS
        {
            return Err(AppError::ConfigValidation(format!(
                "refresh_interval_secs must be between {MIN_REFRESH_INTERVAL_SECS} and {MAX_REFRESH_INTERVAL_SECS}, got {}",
                self.refresh_interval_secs
            )));
        }

        Ok(())
    }

    /// Writes the default configuration file to `path` if it does not already exist.
    pub fn write_default(path: &Path) -> Result<(), AppError> {
        if path.exists() {
            return Err(AppError::ConfigAlreadyExists(path.to_path_buf()));
        }

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                AppError::io(
                    "create configuration directory",
                    Some(parent.to_path_buf()),
                    err,
                )
            })?;
        }

        let content =
            toml::to_string_pretty(&Self::default()).map_err(AppError::ConfigSerialize)?;

        fs::write(path, content).map_err(|err| {
            AppError::io("write configuration file", Some(path.to_path_buf()), err)
        })?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file_path(name: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("agentdeck_test_{name}_{nanos}.toml"))
    }

    #[test]
    fn default_config_is_valid() {
        let cfg = AppConfig::default();
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn invalid_refresh_interval_fails_validation() {
        let cfg = AppConfig {
            output_format: OutputFormat::Text,
            refresh_interval_secs: 1,
        };
        assert!(matches!(cfg.validate(), Err(AppError::ConfigValidation(_))));
    }

    #[test]
    fn write_and_load_roundtrip() {
        let path = temp_file_path("roundtrip");
        let write_res = AppConfig::write_default(&path);
        assert!(write_res.is_ok());

        let loaded = AppConfig::load_strict(&path);
        assert!(loaded.is_ok());
        assert_eq!(loaded.ok(), Some(AppConfig::default()));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn unknown_field_is_rejected() {
        let path = temp_file_path("unknown_field");
        let write_res = fs::write(&path, "unknown_key = true\n");
        assert!(write_res.is_ok());

        let loaded = AppConfig::load_strict(&path);
        assert!(matches!(loaded, Err(AppError::ConfigParse { .. })));

        let _ = fs::remove_file(&path);
    }
}
