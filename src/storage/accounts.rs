use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::account::{AccountProfile, AccountStore};
use crate::error::AppError;
use crate::storage::write_private_file;

pub const ACCOUNTS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AccountsFile {
    schema_version: u32,
    #[serde(default)]
    accounts: Vec<AccountProfile>,
}

/// Loads validated account profiles from `path`, returning an empty store if missing.
pub fn load_accounts(path: &Path) -> Result<AccountStore, AppError> {
    let content = match fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(AccountStore::default()),
        Err(err) => {
            return Err(AppError::io(
                "read accounts metadata file",
                Some(path.to_path_buf()),
                err,
            ));
        }
    };

    let file: AccountsFile =
        toml::from_str(&content).map_err(|source| AppError::MetadataParse {
            file: "accounts",
            path: path.to_path_buf(),
            source: Box::new(source),
        })?;

    if file.schema_version != ACCOUNTS_SCHEMA_VERSION {
        return Err(AppError::AccountValidation(format!(
            "unsupported accounts schema_version {}; expected {ACCOUNTS_SCHEMA_VERSION}",
            file.schema_version
        )));
    }

    AccountStore::from_profiles(file.accounts)
}

/// Validates and persists `store` to `path` as TOML.
pub fn save_accounts(path: &Path, store: &AccountStore) -> Result<(), AppError> {
    store.validate()?;
    let payload = AccountsFile {
        schema_version: ACCOUNTS_SCHEMA_VERSION,
        accounts: store.profiles().to_vec(),
    };
    let content = toml::to_string_pretty(&payload)
        .map_err(|err| AppError::serialize("accounts metadata", err))?;
    write_private_file(path, &content, "write accounts metadata file")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ProviderId;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_accounts_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("agentdeck_accounts_{name}_{nanos}_{seq}.toml"))
    }

    #[test]
    fn missing_accounts_file_returns_empty_store() {
        let path = temp_accounts_path("missing");
        let store = load_accounts(&path);
        assert_eq!(store.ok(), Some(AccountStore::default()));
    }

    #[test]
    fn save_and_load_accounts_roundtrip() {
        let path = temp_accounts_path("roundtrip");
        let mut store = AccountStore::default();
        assert!(
            store
                .add(
                    ProviderId::Codex,
                    "work".to_string(),
                    Some("Work".to_string()),
                    None
                )
                .is_ok()
        );

        assert!(save_accounts(&path, &store).is_ok());
        let loaded = load_accounts(&path);
        assert_eq!(loaded.ok(), Some(store));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn unsupported_schema_version_is_rejected() {
        let path = temp_accounts_path("bad_version");
        assert!(fs::write(&path, "schema_version = 99\naccounts = []\n").is_ok());

        let res = load_accounts(&path);
        assert!(matches!(res, Err(AppError::AccountValidation(_))));

        let _ = fs::remove_file(&path);
    }
}
