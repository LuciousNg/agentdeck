use std::env;
use std::path::{Path, PathBuf};

use crate::error::AppError;

const APP_DIR_NAME: &str = "agentdeck";
const CONFIG_FILE_NAME: &str = "config.toml";

/// Platform-aware configuration and data directories for AgentDeck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub config_file: PathBuf,
}

impl AppPaths {
    /// Resolves application paths for the current operating system.
    pub fn resolve(config_override: Option<&Path>) -> Result<Self, AppError> {
        let config_dir = resolve_config_dir()?;
        let data_dir = resolve_data_dir()?;
        let config_file = match config_override {
            Some(path) => path.to_path_buf(),
            None => config_dir.join(CONFIG_FILE_NAME),
        };

        Ok(Self {
            config_dir,
            data_dir,
            config_file,
        })
    }
}

#[cfg(target_os = "windows")]
fn resolve_config_dir() -> Result<PathBuf, AppError> {
    non_empty_env_path("APPDATA")
        .map(|base| base.join(APP_DIR_NAME))
        .ok_or_else(|| {
            AppError::PathResolution(
                "APPDATA environment variable is not set on Windows".to_string(),
            )
        })
}

#[cfg(target_os = "windows")]
fn resolve_data_dir() -> Result<PathBuf, AppError> {
    non_empty_env_path("LOCALAPPDATA")
        .or_else(|| non_empty_env_path("APPDATA"))
        .map(|base| base.join(APP_DIR_NAME))
        .ok_or_else(|| {
            AppError::PathResolution(
                "LOCALAPPDATA and APPDATA environment variables are not set on Windows".to_string(),
            )
        })
}

#[cfg(not(target_os = "windows"))]
fn resolve_config_dir() -> Result<PathBuf, AppError> {
    if let Some(xdg) = non_empty_env_path("XDG_CONFIG_HOME") {
        return Ok(xdg.join(APP_DIR_NAME));
    }

    non_empty_env_path("HOME")
        .map(|home| home.join(".config").join(APP_DIR_NAME))
        .ok_or_else(|| {
            AppError::PathResolution("neither XDG_CONFIG_HOME nor HOME is set".to_string())
        })
}

#[cfg(not(target_os = "windows"))]
fn resolve_data_dir() -> Result<PathBuf, AppError> {
    if let Some(xdg) = non_empty_env_path("XDG_DATA_HOME") {
        return Ok(xdg.join(APP_DIR_NAME));
    }

    non_empty_env_path("HOME")
        .map(|home| home.join(".local").join("share").join(APP_DIR_NAME))
        .ok_or_else(|| {
            AppError::PathResolution("neither XDG_DATA_HOME nor HOME is set".to_string())
        })
}

fn non_empty_env_path(key: &str) -> Option<PathBuf> {
    env::var_os(key).and_then(|val| {
        if val.is_empty() {
            None
        } else {
            Some(PathBuf::from(val))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_respects_config_override() {
        let override_path = Path::new("custom/agentdeck.toml");
        if let Ok(paths) = AppPaths::resolve(Some(override_path)) {
            assert_eq!(paths.config_file, override_path);
        }
    }
}
