use std::fmt;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::system::paths::AppPaths;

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

impl fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text => f.write_str("text"),
            Self::Json => f.write_str("json"),
        }
    }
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
    /// Loads configuration using `paths`, requiring the file to exist when `--config` was explicitly set.
    pub fn load_for_paths(paths: &AppPaths) -> Result<(Self, bool), AppError> {
        if paths.has_config_override {
            let cfg = Self::load_strict(&paths.config_file)?;
            Ok((cfg, true))
        } else {
            Self::load_or_default(&paths.config_file)
        }
    }

    /// Loads configuration from `path` if it exists, otherwise returns defaults.
    pub fn load_or_default(path: &Path) -> Result<(Self, bool), AppError> {
        match fs::read_to_string(path) {
            Ok(content) => {
                let cfg = Self::parse_and_validate(path, &content)?;
                Ok((cfg, true))
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                let cfg = Self::default();
                cfg.validate()?;
                Ok((cfg, false))
            }
            Err(err) => Err(AppError::io(
                "read configuration file",
                Some(path.to_path_buf()),
                err,
            )),
        }
    }

    /// Loads and validates configuration from an existing file at `path`.
    pub fn load_strict(path: &Path) -> Result<Self, AppError> {
        let content = fs::read_to_string(path).map_err(|err| {
            if err.kind() == io::ErrorKind::NotFound {
                AppError::ConfigNotFound(path.to_path_buf())
            } else {
                AppError::io("read configuration file", Some(path.to_path_buf()), err)
            }
        })?;

        Self::parse_and_validate(path, &content)
    }

    fn parse_and_validate(path: &Path, content: &str) -> Result<Self, AppError> {
        let cfg: Self = toml::from_str(content).map_err(|source| AppError::ConfigParse {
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
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            create_private_dir(parent)?;
        }

        let content =
            toml::to_string_pretty(&Self::default()).map_err(AppError::ConfigSerialize)?;

        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }

        let mut file = options.open(path).map_err(|err| {
            if err.kind() == io::ErrorKind::AlreadyExists {
                AppError::ConfigAlreadyExists(path.to_path_buf())
            } else {
                AppError::io("write configuration file", Some(path.to_path_buf()), err)
            }
        })?;

        file.write_all(content.as_bytes()).map_err(|err| {
            AppError::io("write configuration file", Some(path.to_path_buf()), err)
        })?;

        Ok(())
    }
}

fn create_private_dir(path: &Path) -> Result<(), AppError> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }

    builder.create(path).map_err(|err| {
        AppError::io(
            "create configuration directory",
            Some(path.to_path_buf()),
            err,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_file_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("agentdeck_test_{name}_{nanos}_{seq}.toml"))
    }

    #[test]
    fn default_config_is_valid() {
        let cfg = AppConfig::default();
        assert!(cfg.validate().is_ok());
    }

    #[test]
    fn refresh_interval_bounds_are_enforced() {
        for valid in [MIN_REFRESH_INTERVAL_SECS, MAX_REFRESH_INTERVAL_SECS] {
            let cfg = AppConfig {
                output_format: OutputFormat::Text,
                refresh_interval_secs: valid,
            };
            assert!(cfg.validate().is_ok());
        }

        for invalid in [MIN_REFRESH_INTERVAL_SECS - 1, MAX_REFRESH_INTERVAL_SECS + 1] {
            let cfg = AppConfig {
                output_format: OutputFormat::Text,
                refresh_interval_secs: invalid,
            };
            assert!(matches!(cfg.validate(), Err(AppError::ConfigValidation(_))));
        }
    }

    #[test]
    fn write_and_load_roundtrip() {
        let path = temp_file_path("roundtrip");
        let write_res = AppConfig::write_default(&path);
        assert!(write_res.is_ok());

        let loaded = AppConfig::load_strict(&path);
        assert_eq!(loaded.ok(), Some(AppConfig::default()));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn write_default_fails_when_file_exists() {
        let path = temp_file_path("exists");
        assert!(AppConfig::write_default(&path).is_ok());

        let second = AppConfig::write_default(&path);
        assert!(matches!(second, Err(AppError::ConfigAlreadyExists(_))));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn unknown_field_is_rejected() {
        let path = temp_file_path("unknown_field");
        assert!(fs::write(&path, "unknown_key = true\n").is_ok());

        let loaded = AppConfig::load_strict(&path);
        assert!(matches!(loaded, Err(AppError::ConfigParse { .. })));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn invalid_output_format_is_rejected() {
        let path = temp_file_path("invalid_format");
        assert!(fs::write(&path, "output_format = \"xml\"\n").is_ok());

        let loaded = AppConfig::load_strict(&path);
        assert!(matches!(loaded, Err(AppError::ConfigParse { .. })));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn load_for_paths_requires_file_when_override_is_set() {
        let missing = temp_file_path("missing_override");
        let paths = AppPaths {
            config_dir: PathBuf::from("/tmp/unused"),
            data_dir: PathBuf::from("/tmp/unused"),
            config_file: missing.clone(),
            has_config_override: true,
        };

        let res = AppConfig::load_for_paths(&paths);
        assert!(matches!(res, Err(AppError::ConfigNotFound(p)) if p == missing));
    }

    #[test]
    fn load_for_paths_uses_default_when_no_override_and_missing() {
        let missing = temp_file_path("missing_default");
        let paths = AppPaths {
            config_dir: PathBuf::from("/tmp/unused"),
            data_dir: PathBuf::from("/tmp/unused"),
            config_file: missing,
            has_config_override: false,
        };

        let res = AppConfig::load_for_paths(&paths);
        assert_eq!(res.ok(), Some((AppConfig::default(), false)));
    }
}
