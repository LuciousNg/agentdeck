use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::error::AppError;
use crate::providers::ProviderId;
use crate::storage::create_private_dir;

const PROFILES_DIR_NAME: &str = "profiles";

/// Documented environment variable that points a provider CLI at an isolated
/// configuration directory, if the provider supports one.
pub fn home_env_var(provider: ProviderId) -> Option<&'static str> {
    match provider {
        ProviderId::Claude => Some("CLAUDE_CONFIG_DIR"),
        ProviderId::Codex => Some("CODEX_HOME"),
        ProviderId::Antigravity | ProviderId::Gemini => None,
    }
}

/// Root directory holding all per-profile provider configuration directories.
pub fn profiles_root(data_dir: &Path) -> PathBuf {
    data_dir.join(PROFILES_DIR_NAME)
}

/// Isolated configuration directory for one profile, or `None` when the provider
/// has no supported isolation mechanism. Aliases are validated path components.
pub fn profile_home(data_dir: &Path, provider: ProviderId, alias: &str) -> Option<PathBuf> {
    home_env_var(provider)?;
    Some(
        profiles_root(data_dir)
            .join(provider.as_str())
            .join(alias.to_ascii_lowercase()),
    )
}

/// Creates the profile directory with private permissions if it does not exist.
pub fn ensure_profile_home(home: &Path) -> Result<(), AppError> {
    create_private_dir(home, "create profile configuration directory")
}

/// Moves an existing profile directory when its alias changes. Returns the new path if moved.
pub fn move_profile_home(from: &Path, to: &Path) -> Result<Option<PathBuf>, AppError> {
    if from == to || !from.is_dir() {
        return Ok(None);
    }
    if to.exists() {
        return Err(AppError::AccountValidation(format!(
            "profile directory '{}' already exists; move or delete it first",
            to.display()
        )));
    }
    if let Some(parent) = to.parent() {
        create_private_dir(parent, "create profile configuration directory")?;
    }
    fs::rename(from, to).map_err(|err| {
        AppError::io(
            "move profile configuration directory",
            Some(from.to_path_buf()),
            err,
        )
    })?;
    Ok(Some(to.to_path_buf()))
}

/// Returns true if `dir` exists and contains at least one entry.
pub fn has_contents(dir: &Path) -> bool {
    match fs::read_dir(dir) {
        Ok(mut entries) => entries.next().is_some(),
        Err(err) if err.kind() == io::ErrorKind::NotFound => false,
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_data_dir() -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("agentdeck_home_{nanos}_{seq}"))
    }

    #[test]
    fn only_claude_and_codex_have_profile_homes() {
        let data = PathBuf::from("data");
        assert_eq!(
            profile_home(&data, ProviderId::Claude, "Work"),
            Some(data.join("profiles").join("claude").join("work"))
        );
        assert_eq!(
            profile_home(&data, ProviderId::Codex, "work"),
            Some(data.join("profiles").join("codex").join("work"))
        );
        assert_eq!(profile_home(&data, ProviderId::Gemini, "work"), None);
        assert_eq!(profile_home(&data, ProviderId::Antigravity, "work"), None);
    }

    #[test]
    fn move_profile_home_renames_and_refuses_to_overwrite() {
        let data = temp_data_dir();
        let old = profiles_root(&data).join("claude").join("old");
        let new = profiles_root(&data).join("claude").join("new");
        assert!(ensure_profile_home(&old).is_ok());
        assert!(fs::write(old.join("marker"), "x").is_ok());

        assert_eq!(move_profile_home(&old, &new).ok(), Some(Some(new.clone())));
        assert!(new.join("marker").is_file());
        assert!(!old.exists());
        assert!(has_contents(&new));

        assert!(ensure_profile_home(&old).is_ok());
        assert!(fs::write(old.join("marker"), "x").is_ok());
        assert!(matches!(
            move_profile_home(&old, &new),
            Err(AppError::AccountValidation(_))
        ));

        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn missing_profile_home_is_not_moved() {
        let data = temp_data_dir();
        let old = profiles_root(&data).join("codex").join("a");
        let new = profiles_root(&data).join("codex").join("b");
        assert_eq!(move_profile_home(&old, &new).ok(), Some(None));
        assert!(!has_contents(&old));
    }
}
