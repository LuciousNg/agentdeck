use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::error::AppError;
use crate::storage::backup::preserved_copies;
use crate::system::paths::AppPaths;

/// Lists AgentDeck-owned files that exist on disk. A `--config` override file is excluded
/// because it was supplied by the user and may live outside AgentDeck's directories.
pub fn existing_local_files(paths: &AppPaths) -> Vec<PathBuf> {
    let mut owned: Vec<&Path> = vec![&paths.accounts_file, &paths.usage_history_file];
    if !paths.has_config_override {
        owned.push(&paths.config_file);
    }

    let mut files = Vec::new();
    for path in owned {
        if path.is_file() {
            files.push(path.to_path_buf());
        }
        files.extend(preserved_copies(path));
    }
    files
}

/// Deletes the given files, then removes AgentDeck directories that became empty.
pub fn delete_local_files(paths: &AppPaths, files: &[PathBuf]) -> Result<(), AppError> {
    for file in files {
        match fs::remove_file(file) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(AppError::io(
                    "delete local AgentDeck file",
                    Some(file.clone()),
                    err,
                ));
            }
        }
    }

    for dir in [&paths.data_dir, &paths.config_dir] {
        let is_empty = fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none());
        if is_empty {
            let _ = fs::remove_dir(dir);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn test_paths(override_config: bool) -> AppPaths {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!("agentdeck_local_{nanos}_{seq}"));
        AppPaths {
            config_dir: base.join("cfg"),
            data_dir: base.join("data"),
            config_file: base.join("cfg/config.toml"),
            accounts_file: base.join("data/accounts.toml"),
            usage_history_file: base.join("data/usage_history.toml"),
            has_config_override: override_config,
        }
    }

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            assert!(fs::create_dir_all(parent).is_ok());
        }
        assert!(fs::write(path, "x").is_ok());
    }

    #[test]
    fn lists_and_deletes_owned_files_and_preserved_copies() {
        let paths = test_paths(false);
        touch(&paths.config_file);
        touch(&paths.accounts_file);
        touch(&paths.data_dir.join("accounts.toml.bak"));
        touch(&paths.data_dir.join("accounts.toml.bak.1"));

        let files = existing_local_files(&paths);
        assert_eq!(files.len(), 4);

        assert!(delete_local_files(&paths, &files).is_ok());
        assert!(existing_local_files(&paths).is_empty());
        assert!(!paths.data_dir.exists());
        assert!(!paths.config_dir.exists());
        if let Some(base) = paths.config_dir.parent() {
            let _ = fs::remove_dir_all(base);
        }
    }

    #[test]
    fn config_override_file_is_never_listed() {
        let paths = test_paths(true);
        touch(&paths.config_file);

        assert!(existing_local_files(&paths).is_empty());
        if let Some(base) = paths.config_dir.parent() {
            let _ = fs::remove_dir_all(base);
        }
    }
}
