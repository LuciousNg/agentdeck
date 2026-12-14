pub mod home;

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::providers::ProviderId;

const MAX_ALIAS_LEN: usize = 64;
const MAX_LABEL_LEN: usize = 128;
const MAX_REFERENCE_LEN: usize = 128;

/// AgentDeck-managed account profile metadata (never stores provider OAuth tokens).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountProfile {
    pub provider: ProviderId,
    pub alias: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_account_reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_active: Option<bool>,
    pub created_at: String,
    pub updated_at: String,
}

impl AccountProfile {
    /// Validates all fields of the account profile.
    pub fn validate(&self) -> Result<(), AppError> {
        validate_alias(&self.alias)?;
        validate_optional_text(
            "display_label",
            self.display_label.as_deref(),
            MAX_LABEL_LEN,
        )?;
        validate_provider_reference(self.provider_account_reference.as_deref())?;
        validate_utc_timestamp("created_at", &self.created_at)?;
        validate_utc_timestamp("updated_at", &self.updated_at)?;
        Ok(())
    }
}

/// In-memory collection of validated AgentDeck account profiles.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AccountStore {
    profiles: Vec<AccountProfile>,
}

impl AccountStore {
    /// Creates a store from existing profiles after validating uniqueness and fields.
    pub fn from_profiles(mut profiles: Vec<AccountProfile>) -> Result<Self, AppError> {
        profiles.sort_by(|a, b| (a.provider, &a.alias).cmp(&(b.provider, &b.alias)));
        let store = Self { profiles };
        store.validate()?;
        Ok(store)
    }

    pub fn profiles(&self) -> &[AccountProfile] {
        &self.profiles
    }

    pub fn validate(&self) -> Result<(), AppError> {
        let mut seen = HashSet::new();
        for profile in &self.profiles {
            profile.validate()?;
            let key = (profile.provider, profile.alias.to_ascii_lowercase());
            if !seen.insert(key) {
                return Err(AppError::AccountAlreadyExists {
                    provider: profile.provider.to_string(),
                    alias: profile.alias.clone(),
                });
            }
        }
        Ok(())
    }

    pub fn list(&self, provider_filter: Option<ProviderId>) -> Vec<&AccountProfile> {
        self.profiles
            .iter()
            .filter(|p| provider_filter.is_none_or(|provider| p.provider == provider))
            .collect()
    }

    pub fn find(&self, provider: ProviderId, alias: &str) -> Option<&AccountProfile> {
        self.profiles
            .iter()
            .find(|p| p.provider == provider && p.alias.eq_ignore_ascii_case(alias))
    }

    pub fn add(
        &mut self,
        provider: ProviderId,
        alias: String,
        display_label: Option<String>,
        provider_account_reference: Option<String>,
    ) -> Result<&AccountProfile, AppError> {
        validate_alias(&alias)?;
        validate_optional_text("display_label", display_label.as_deref(), MAX_LABEL_LEN)?;
        validate_provider_reference(provider_account_reference.as_deref())?;

        if self.find(provider, &alias).is_some() {
            return Err(AppError::AccountAlreadyExists {
                provider: provider.to_string(),
                alias,
            });
        }

        let now = now_utc_iso8601();
        let alias_key = alias.clone();
        let profile = AccountProfile {
            provider,
            alias,
            display_label,
            provider_account_reference,
            is_active: None,
            created_at: now.clone(),
            updated_at: now,
        };
        profile.validate()?;

        self.profiles.push(profile);
        self.profiles
            .sort_by(|a, b| (a.provider, &a.alias).cmp(&(b.provider, &b.alias)));

        self.find(provider, &alias_key).ok_or_else(|| {
            AppError::AccountValidation("failed to locate newly added profile".to_string())
        })
    }

    pub fn rename(
        &mut self,
        provider: ProviderId,
        old_alias: &str,
        new_alias: String,
    ) -> Result<&AccountProfile, AppError> {
        validate_alias(&new_alias)?;

        let idx = self
            .profiles
            .iter()
            .position(|p| p.provider == provider && p.alias.eq_ignore_ascii_case(old_alias))
            .ok_or_else(|| AppError::AccountNotFound {
                provider: provider.to_string(),
                alias: old_alias.to_string(),
            })?;

        let collision = self.profiles.iter().enumerate().any(|(i, p)| {
            i != idx && p.provider == provider && p.alias.eq_ignore_ascii_case(&new_alias)
        });
        if collision {
            return Err(AppError::AccountAlreadyExists {
                provider: provider.to_string(),
                alias: new_alias,
            });
        }

        let alias_key = new_alias.clone();
        self.profiles[idx].alias = new_alias;
        self.profiles[idx].updated_at = now_utc_iso8601();
        self.profiles
            .sort_by(|a, b| (a.provider, &a.alias).cmp(&(b.provider, &b.alias)));

        self.find(provider, &alias_key).ok_or_else(|| {
            AppError::AccountValidation("failed to locate renamed profile".to_string())
        })
    }

    pub fn remove(
        &mut self,
        provider: ProviderId,
        alias: &str,
    ) -> Result<AccountProfile, AppError> {
        let idx = self
            .profiles
            .iter()
            .position(|p| p.provider == provider && p.alias.eq_ignore_ascii_case(alias))
            .ok_or_else(|| AppError::AccountNotFound {
                provider: provider.to_string(),
                alias: alias.to_string(),
            })?;

        Ok(self.profiles.remove(idx))
    }
}

pub fn validate_alias(alias: &str) -> Result<(), AppError> {
    if alias.is_empty() || alias.len() > MAX_ALIAS_LEN {
        return Err(AppError::AccountValidation(format!(
            "alias must be between 1 and {MAX_ALIAS_LEN} characters"
        )));
    }

    let mut chars = alias.chars();
    let Some(first) = chars.next() else {
        return Err(AppError::AccountValidation(
            "alias must not be empty".to_string(),
        ));
    };
    if !first.is_ascii_alphanumeric() {
        return Err(AppError::AccountValidation(
            "alias must start with an ASCII letter or digit".to_string(),
        ));
    }

    if !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
        return Err(AppError::AccountValidation(
            "alias may only contain ASCII letters, digits, '-', '_', and '.'".to_string(),
        ));
    }

    Ok(())
}

fn validate_optional_text(
    field: &str,
    value: Option<&str>,
    max_len: usize,
) -> Result<(), AppError> {
    let Some(text) = value else {
        return Ok(());
    };

    if text.trim().is_empty() {
        return Err(AppError::AccountValidation(format!(
            "{field} must not be empty or whitespace-only"
        )));
    }
    if text.len() > max_len {
        return Err(AppError::AccountValidation(format!(
            "{field} must not exceed {max_len} bytes"
        )));
    }
    if text.chars().any(char::is_control) {
        return Err(AppError::AccountValidation(format!(
            "{field} must not contain control characters"
        )));
    }

    Ok(())
}

fn validate_provider_reference(value: Option<&str>) -> Result<(), AppError> {
    validate_optional_text("provider_account_reference", value, MAX_REFERENCE_LEN)?;
    if let Some(reference) = value {
        let lower = reference.to_ascii_lowercase();
        let forbidden_prefixes = ["sk-", "aiza", "ghp_", "bearer "];
        if forbidden_prefixes
            .iter()
            .any(|prefix| lower.starts_with(prefix))
        {
            return Err(AppError::AccountValidation(
                "provider_account_reference must be a non-secret identifier, not an API key or token"
                    .to_string(),
            ));
        }
    }
    Ok(())
}

fn validate_utc_timestamp(field: &str, ts: &str) -> Result<(), AppError> {
    let bytes = ts.as_bytes();
    let valid = bytes.len() == 20
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes[16] == b':'
        && bytes[19] == b'Z'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| matches!(i, 4 | 7 | 10 | 13 | 16 | 19) || b.is_ascii_digit());

    if !valid {
        return Err(AppError::AccountValidation(format!(
            "{field} must be a UTC ISO-8601 timestamp (YYYY-MM-DDTHH:MM:SSZ)"
        )));
    }

    Ok(())
}

/// Returns the current UTC timestamp formatted as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn now_utc_iso8601() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_utc(secs)
}

pub(crate) fn format_unix_utc(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let sod = unix_secs % 86_400;
    let hour = sod / 3_600;
    let minute = (sod % 3_600) / 60;
    let second = sod % 60;

    // Howard Hinnant's civil-from-days algorithm in UTC.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if month <= 2 { 1 } else { 0 };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_list_rename_remove_roundtrip() {
        let mut store = AccountStore::default();
        let added = store.add(
            ProviderId::Codex,
            "work".to_string(),
            Some("Work Profile".to_string()),
            Some("org_work".to_string()),
        );
        assert!(added.is_ok());
        assert_eq!(store.list(None).len(), 1);
        assert_eq!(store.list(Some(ProviderId::Claude)).len(), 0);

        let renamed = store.rename(ProviderId::Codex, "work", "personal".to_string());
        assert!(renamed.is_ok());
        assert!(store.find(ProviderId::Codex, "work").is_none());
        assert!(store.find(ProviderId::Codex, "personal").is_some());

        let removed = store.remove(ProviderId::Codex, "personal");
        assert!(removed.is_ok());
        assert!(store.list(None).is_empty());
    }

    #[test]
    fn duplicate_alias_is_rejected_case_insensitively() {
        let mut store = AccountStore::default();
        assert!(
            store
                .add(ProviderId::Claude, "Work".to_string(), None, None)
                .is_ok()
        );
        let dup = store.add(ProviderId::Claude, "work".to_string(), None, None);
        assert!(matches!(dup, Err(AppError::AccountAlreadyExists { .. })));
    }

    #[test]
    fn invalid_alias_and_secret_reference_are_rejected() {
        assert!(matches!(
            validate_alias("-bad"),
            Err(AppError::AccountValidation(_))
        ));
        assert!(matches!(
            validate_alias("a/b"),
            Err(AppError::AccountValidation(_))
        ));

        let mut store = AccountStore::default();
        let secret_ref = store.add(
            ProviderId::Codex,
            "work".to_string(),
            None,
            Some("sk-secret-value".to_string()),
        );
        assert!(matches!(secret_ref, Err(AppError::AccountValidation(_))));
    }

    #[test]
    fn unix_epoch_formats_to_expected_utc() {
        assert_eq!(format_unix_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_utc(1_765_281_600), "2025-12-09T12:00:00Z");
    }
}
