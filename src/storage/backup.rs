use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::account::{AccountProfile, AccountStore, now_utc_iso8601};
use crate::error::AppError;
use crate::storage::accounts::{load_accounts, save_accounts};
use crate::storage::config::AppConfig;
use crate::storage::write_private_file;
use crate::system::paths::AppPaths;

pub const BACKUP_FORMAT_VERSION: u32 = 1;

/// Portable TOML backup of AgentDeck configuration and account metadata.
/// Excludes all credentials and the usage history, which can be re-collected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupBundle {
    pub backup_version: u32,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<AppConfig>,
    #[serde(default)]
    pub accounts: Vec<AccountProfile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupExportSummary {
    pub has_config: bool,
    pub account_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreOutcome {
    pub restored_config: bool,
    pub account_count: usize,
    pub preserved_backups: Vec<PathBuf>,
}

/// Exports AgentDeck configuration and account profile metadata to `dest`.
pub fn export_backup(paths: &AppPaths, dest: &Path) -> Result<BackupExportSummary, AppError> {
    let config = match AppConfig::load_strict(&paths.config_file) {
        Ok(cfg) => Some(cfg),
        Err(AppError::ConfigNotFound(_)) => None,
        Err(err) => return Err(err),
    };

    let store = load_accounts(&paths.accounts_file)?;
    let accounts = store.profiles().to_vec();
    let summary = BackupExportSummary {
        has_config: config.is_some(),
        account_count: accounts.len(),
    };

    let bundle = BackupBundle {
        backup_version: BACKUP_FORMAT_VERSION,
        created_at: now_utc_iso8601(),
        config,
        accounts,
    };

    let content =
        toml::to_string_pretty(&bundle).map_err(|err| AppError::serialize("backup", err))?;
    write_private_file(dest, &content, "write backup file")?;

    Ok(summary)
}

/// Loads and validates a backup bundle from `src` without modifying local AgentDeck state.
pub fn inspect_backup(src: &Path) -> Result<BackupBundle, AppError> {
    let content = fs::read_to_string(src)
        .map_err(|err| AppError::io("read backup file", Some(src.to_path_buf()), err))?;

    let bundle: BackupBundle =
        toml::from_str(&content).map_err(|source| AppError::BackupParse {
            path: src.to_path_buf(),
            source: Box::new(source),
        })?;

    if bundle.backup_version != BACKUP_FORMAT_VERSION {
        return Err(AppError::BackupValidation(format!(
            "unsupported backup_version {}; expected {BACKUP_FORMAT_VERSION}",
            bundle.backup_version
        )));
    }

    if let Some(cfg) = &bundle.config {
        cfg.validate()?;
    }

    AccountStore::from_profiles(bundle.accounts.clone())?;
    Ok(bundle)
}

/// Applies a validated `BackupBundle` to `paths`, preserving `.bak` copies of existing files.
pub fn restore_backup(paths: &AppPaths, bundle: &BackupBundle) -> Result<RestoreOutcome, AppError> {
    let store = AccountStore::from_profiles(bundle.accounts.clone())?;
    let mut preserved_backups = Vec::new();

    if let Some(cfg) = &bundle.config {
        cfg.validate()?;
        if let Some(bak) = preserve_existing_file(&paths.config_file)? {
            preserved_backups.push(bak);
        }
        let cfg_toml =
            toml::to_string_pretty(cfg).map_err(|err| AppError::serialize("configuration", err))?;
        write_private_file(&paths.config_file, &cfg_toml, "restore configuration file")?;
    }

    if let Some(bak) = preserve_existing_file(&paths.accounts_file)? {
        preserved_backups.push(bak);
    }
    save_accounts(&paths.accounts_file, &store)?;

    Ok(RestoreOutcome {
        restored_config: bundle.config.is_some(),
        account_count: store.profiles().len(),
        preserved_backups,
    })
}

const MAX_PRESERVED_COPIES: u32 = 1000;

/// Copies an existing file to the first free `<name>.bak`, `<name>.bak.1`, ... path,
/// so earlier preserved copies are never overwritten.
fn preserve_existing_file(path: &Path) -> Result<Option<PathBuf>, AppError> {
    if !path.is_file() {
        return Ok(None);
    }

    let bak_path = (0..MAX_PRESERVED_COPIES)
        .map(|n| preserved_copy_path(path, n))
        .find(|candidate| !candidate.exists())
        .ok_or_else(|| {
            AppError::BackupValidation(format!(
                "too many preserved copies next to '{}'; remove old .bak files",
                path.display()
            ))
        })?;

    fs::copy(path, &bak_path).map_err(|err| {
        AppError::io(
            "preserve existing file before restore",
            Some(path.to_path_buf()),
            err,
        )
    })?;
    Ok(Some(bak_path))
}

fn preserved_copy_path(path: &Path, n: u32) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".bak");
    if n > 0 {
        name.push(format!(".{n}"));
    }
    PathBuf::from(name)
}

/// Lists preserved restore copies (`<name>.bak`, `<name>.bak.N`) that exist next to `path`.
pub(crate) fn preserved_copies(path: &Path) -> Vec<PathBuf> {
    (0..MAX_PRESERVED_COPIES)
        .map(|n| preserved_copy_path(path, n))
        .filter(|candidate| candidate.is_file())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ProviderId;
    use crate::storage::config::OutputFormat;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("agentdeck_bak_{name}_{nanos}_{seq}"));
        assert!(fs::create_dir_all(&dir).is_ok());
        dir
    }

    fn test_paths(base: &Path) -> AppPaths {
        AppPaths {
            config_dir: base.join("cfg"),
            data_dir: base.join("data"),
            config_file: base.join("cfg/config.toml"),
            accounts_file: base.join("data/accounts.toml"),
            usage_history_file: base.join("data/usage_history.toml"),
            has_config_override: false,
        }
    }

    #[test]
    fn export_inspect_and_restore_roundtrip_preserves_existing_bak() {
        let base = temp_dir("roundtrip");
        let paths = test_paths(&base);
        let backup_path = base.join("backup.toml");

        let cfg = AppConfig {
            output_format: OutputFormat::Json,
            refresh_interval_secs: 30,
        };
        let cfg_toml = toml::to_string_pretty(&cfg).expect("serialize cfg");
        assert!(write_private_file(&paths.config_file, &cfg_toml, "write cfg").is_ok());

        let mut store = AccountStore::default();
        assert!(
            store
                .add(ProviderId::Claude, "work".to_string(), None, None)
                .is_ok()
        );
        assert!(save_accounts(&paths.accounts_file, &store).is_ok());

        let summary = export_backup(&paths, &backup_path);
        assert_eq!(
            summary.ok(),
            Some(BackupExportSummary {
                has_config: true,
                account_count: 1,
            })
        );

        let bundle = inspect_backup(&backup_path).expect("inspect backup");
        let outcome = restore_backup(&paths, &bundle).expect("restore backup");
        assert!(outcome.restored_config);
        assert_eq!(outcome.account_count, 1);
        assert_eq!(outcome.preserved_backups.len(), 2);
        assert!(base.join("cfg/config.toml.bak").is_file());
        assert!(base.join("data/accounts.toml.bak").is_file());

        let second = restore_backup(&paths, &bundle).expect("restore backup again");
        assert!(base.join("cfg/config.toml.bak.1").is_file());
        assert!(base.join("data/accounts.toml.bak.1").is_file());
        assert_eq!(second.preserved_backups.len(), 2);
        assert_eq!(preserved_copies(&paths.accounts_file).len(), 2);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn inspect_rejects_unsupported_backup_version() {
        let base = temp_dir("bad_ver");
        let backup_path = base.join("bad.toml");
        assert!(
            fs::write(
                &backup_path,
                "backup_version = 2\ncreated_at = \"2026-12-09T00:00:00Z\"\naccounts = []\n"
            )
            .is_ok()
        );

        let res = inspect_backup(&backup_path);
        assert!(matches!(res, Err(AppError::BackupValidation(_))));

        let _ = fs::remove_dir_all(&base);
    }
}
