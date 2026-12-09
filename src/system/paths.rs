use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::error::AppError;

const APP_DIR_NAME: &str = "agentdeck";
const CONFIG_FILE_NAME: &str = "config.toml";
const ACCOUNTS_FILE_NAME: &str = "accounts.toml";
const USAGE_HISTORY_FILE_NAME: &str = "usage_history.toml";

/// Platform-aware configuration and data directories for AgentDeck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub config_file: PathBuf,
    pub accounts_file: PathBuf,
    pub usage_history_file: PathBuf,
    pub has_config_override: bool,
}

impl AppPaths {
    /// Resolves application paths for the current operating system.
    pub fn resolve(config_override: Option<&Path>) -> Result<Self, AppError> {
        let config_dir = resolve_config_dir()?;
        let data_dir = resolve_data_dir()?;
        let accounts_file = data_dir.join(ACCOUNTS_FILE_NAME);
        let usage_history_file = data_dir.join(USAGE_HISTORY_FILE_NAME);
        let (config_file, has_config_override) = match config_override {
            Some(path) => {
                if path.as_os_str().is_empty() {
                    return Err(AppError::PathResolution(
                        "--config path must not be empty".to_string(),
                    ));
                }
                (path.to_path_buf(), true)
            }
            None => (config_dir.join(CONFIG_FILE_NAME), false),
        };

        Ok(Self {
            config_dir,
            data_dir,
            config_file,
            accounts_file,
            usage_history_file,
            has_config_override,
        })
    }
}

#[cfg(target_os = "windows")]
fn resolve_config_dir() -> Result<PathBuf, AppError> {
    resolve_windows_config_dir(|key| env::var_os(key))
}

#[cfg(target_os = "windows")]
fn resolve_data_dir() -> Result<PathBuf, AppError> {
    resolve_windows_data_dir(|key| env::var_os(key))
}

#[cfg(not(target_os = "windows"))]
fn resolve_config_dir() -> Result<PathBuf, AppError> {
    resolve_unix_config_dir(|key| env::var_os(key))
}

#[cfg(not(target_os = "windows"))]
fn resolve_data_dir() -> Result<PathBuf, AppError> {
    resolve_unix_data_dir(|key| env::var_os(key))
}

#[cfg(any(target_os = "windows", test))]
fn resolve_windows_config_dir<F>(lookup: F) -> Result<PathBuf, AppError>
where
    F: Fn(&str) -> Option<OsString>,
{
    non_empty_env_path(&lookup, "APPDATA")
        .map(|base| base.join(APP_DIR_NAME))
        .ok_or_else(|| {
            AppError::PathResolution(
                "APPDATA environment variable is not set on Windows".to_string(),
            )
        })
}

#[cfg(any(target_os = "windows", test))]
fn resolve_windows_data_dir<F>(lookup: F) -> Result<PathBuf, AppError>
where
    F: Fn(&str) -> Option<OsString>,
{
    non_empty_env_path(&lookup, "LOCALAPPDATA")
        .or_else(|| non_empty_env_path(&lookup, "APPDATA"))
        .map(|base| base.join(APP_DIR_NAME))
        .ok_or_else(|| {
            AppError::PathResolution(
                "LOCALAPPDATA and APPDATA environment variables are not set on Windows".to_string(),
            )
        })
}

#[cfg(any(not(target_os = "windows"), test))]
fn resolve_unix_config_dir<F>(lookup: F) -> Result<PathBuf, AppError>
where
    F: Fn(&str) -> Option<OsString>,
{
    if let Some(xdg) = non_empty_env_path(&lookup, "XDG_CONFIG_HOME") {
        return Ok(xdg.join(APP_DIR_NAME));
    }

    non_empty_env_path(&lookup, "HOME")
        .map(|home| home.join(".config").join(APP_DIR_NAME))
        .ok_or_else(|| {
            AppError::PathResolution("neither XDG_CONFIG_HOME nor HOME is set".to_string())
        })
}

#[cfg(any(not(target_os = "windows"), test))]
fn resolve_unix_data_dir<F>(lookup: F) -> Result<PathBuf, AppError>
where
    F: Fn(&str) -> Option<OsString>,
{
    if let Some(xdg) = non_empty_env_path(&lookup, "XDG_DATA_HOME") {
        return Ok(xdg.join(APP_DIR_NAME));
    }

    non_empty_env_path(&lookup, "HOME")
        .map(|home| home.join(".local").join("share").join(APP_DIR_NAME))
        .ok_or_else(|| {
            AppError::PathResolution("neither XDG_DATA_HOME nor HOME is set".to_string())
        })
}

fn non_empty_env_path<F>(lookup: &F, key: &str) -> Option<PathBuf>
where
    F: Fn(&str) -> Option<OsString>,
{
    lookup(key).and_then(|val| {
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

    fn fake_env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        move |key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| OsString::from(v))
        }
    }

    #[test]
    fn resolve_respects_config_override() {
        let override_path = Path::new("custom/agentdeck.toml");
        let paths = AppPaths::resolve(Some(override_path));
        assert!(paths.is_ok());
        if let Ok(paths) = paths {
            assert_eq!(paths.config_file, override_path);
            assert!(paths.has_config_override);
        }
    }

    #[test]
    fn resolve_rejects_empty_config_override() {
        let res = AppPaths::resolve(Some(Path::new("")));
        assert!(matches!(res, Err(AppError::PathResolution(_))));
    }

    #[test]
    fn unix_prefers_xdg_over_home() {
        let lookup = fake_env(&[
            ("XDG_CONFIG_HOME", "/tmp/xdg-cfg"),
            ("XDG_DATA_HOME", "/tmp/xdg-data"),
            ("HOME", "/home/tester"),
        ]);
        assert_eq!(
            resolve_unix_config_dir(&lookup).ok(),
            Some(PathBuf::from("/tmp/xdg-cfg/agentdeck"))
        );
        assert_eq!(
            resolve_unix_data_dir(&lookup).ok(),
            Some(PathBuf::from("/tmp/xdg-data/agentdeck"))
        );
    }

    #[test]
    fn unix_falls_back_to_home_and_ignores_empty_xdg() {
        let lookup = fake_env(&[
            ("XDG_CONFIG_HOME", ""),
            ("XDG_DATA_HOME", ""),
            ("HOME", "/home/tester"),
        ]);
        assert_eq!(
            resolve_unix_config_dir(&lookup).ok(),
            Some(PathBuf::from("/home/tester/.config/agentdeck"))
        );
        assert_eq!(
            resolve_unix_data_dir(&lookup).ok(),
            Some(PathBuf::from("/home/tester/.local/share/agentdeck"))
        );
    }

    #[test]
    fn unix_errors_when_both_xdg_and_home_missing() {
        let lookup = fake_env(&[]);
        assert!(matches!(
            resolve_unix_config_dir(&lookup),
            Err(AppError::PathResolution(_))
        ));
        assert!(matches!(
            resolve_unix_data_dir(&lookup),
            Err(AppError::PathResolution(_))
        ));
    }

    #[test]
    fn windows_resolves_appdata_and_localappdata() {
        let lookup = fake_env(&[
            ("APPDATA", r"C:\Users\dev\AppData\Roaming"),
            ("LOCALAPPDATA", r"C:\Users\dev\AppData\Local"),
        ]);
        assert_eq!(
            resolve_windows_config_dir(&lookup).ok(),
            Some(PathBuf::from(r"C:\Users\dev\AppData\Roaming").join("agentdeck"))
        );
        assert_eq!(
            resolve_windows_data_dir(&lookup).ok(),
            Some(PathBuf::from(r"C:\Users\dev\AppData\Local").join("agentdeck"))
        );
    }

    #[test]
    fn windows_data_dir_falls_back_to_appdata() {
        let lookup = fake_env(&[("APPDATA", r"C:\Users\dev\AppData\Roaming")]);
        assert_eq!(
            resolve_windows_data_dir(&lookup).ok(),
            Some(PathBuf::from(r"C:\Users\dev\AppData\Roaming").join("agentdeck"))
        );
    }

    #[test]
    fn windows_errors_when_env_vars_missing() {
        let lookup = fake_env(&[]);
        assert!(matches!(
            resolve_windows_config_dir(&lookup),
            Err(AppError::PathResolution(_))
        ));
        assert!(matches!(
            resolve_windows_data_dir(&lookup),
            Err(AppError::PathResolution(_))
        ));
    }
}
