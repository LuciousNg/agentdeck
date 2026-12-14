use serde::Serialize;

use crate::account::AccountProfile;
use crate::cli::AccountAction;
use crate::error::AppError;
use crate::logging::Logger;
use crate::providers::{ProviderId, SwitchSupport};
use crate::storage::accounts::{load_accounts, save_accounts};
use crate::storage::config::{AppConfig, OutputFormat};
use crate::system::paths::AppPaths;

/// Executes `agentdeck account` subcommands.
pub fn execute(action: AccountAction, paths: &AppPaths, logger: Logger) -> Result<(), AppError> {
    match action {
        AccountAction::List { provider } => {
            logger.debug("account", "listing account profiles");
            let (cfg, _) = AppConfig::load_for_paths(paths)?;
            let store = load_accounts(&paths.accounts_file)?;
            let profiles = store.list(provider);

            match cfg.output_format {
                OutputFormat::Text => {
                    if profiles.is_empty() {
                        println!("No account profiles configured.");
                    } else {
                        for profile in profiles {
                            print_profile_text(profile);
                        }
                    }
                }
                OutputFormat::Json => {
                    let items: Vec<ProfileJson<'_>> =
                        profiles.into_iter().map(ProfileJson::from).collect();
                    let json = serde_json::to_string(&items)
                        .map_err(|err| AppError::serialize("JSON output", err))?;
                    println!("{json}");
                }
            }
            Ok(())
        }
        AccountAction::Add {
            provider,
            alias,
            label,
            reference,
        } => {
            logger.debug("account", "adding account profile");
            let mut store = load_accounts(&paths.accounts_file)?;
            let added = store.add(provider, alias, label, reference)?.clone();
            save_accounts(&paths.accounts_file, &store)?;
            println!(
                "Added account profile '{}' for {} ({})",
                added.alias,
                added.provider.display_name(),
                added.provider
            );
            Ok(())
        }
        AccountAction::Rename {
            provider,
            old_alias,
            new_alias,
        } => {
            logger.debug("account", "renaming account profile");
            let mut store = load_accounts(&paths.accounts_file)?;
            let renamed = store.rename(provider, &old_alias, new_alias)?.clone();
            save_accounts(&paths.accounts_file, &store)?;
            println!(
                "Renamed {} profile '{}' -> '{}'",
                renamed.provider, old_alias, renamed.alias
            );
            Ok(())
        }
        AccountAction::Remove { provider, alias } => {
            logger.debug("account", "removing account profile");
            let mut store = load_accounts(&paths.accounts_file)?;
            let removed = store.remove(provider, &alias)?;
            save_accounts(&paths.accounts_file, &store)?;
            println!(
                "Removed account profile '{}' for {}",
                removed.alias, removed.provider
            );
            Ok(())
        }
        AccountAction::Switch { provider, alias } => {
            logger.debug("account", "checking provider account switching support");
            let store = load_accounts(&paths.accounts_file)?;
            if store.find(provider, &alias).is_none() {
                return Err(AppError::AccountNotFound {
                    provider: provider.to_string(),
                    alias,
                });
            }

            let guidance = match provider.switch_support() {
                SwitchSupport::Unsupported { guidance } | SwitchSupport::Partial { guidance } => {
                    guidance
                }
            };

            Err(AppError::UnsupportedCapability {
                provider: provider.to_string(),
                capability: "account switching".to_string(),
                guidance: guidance.to_string(),
            })
        }
    }
}

fn print_profile_text(profile: &AccountProfile) {
    let mut parts = vec![format!("{} / {}", profile.provider, profile.alias)];
    if let Some(label) = &profile.display_label {
        parts.push(format!("label={label}"));
    }
    if let Some(reference) = &profile.provider_account_reference {
        parts.push(format!("ref={reference}"));
    }
    if let Some(active) = profile.is_active {
        parts.push(format!("active={active}"));
    }
    println!("{}", parts.join(" | "));
}

/// JSON view of a profile that always emits every field, using `null` for missing values.
#[derive(Serialize)]
struct ProfileJson<'a> {
    provider: ProviderId,
    alias: &'a str,
    display_label: Option<&'a str>,
    provider_account_reference: Option<&'a str>,
    is_active: Option<bool>,
    created_at: &'a str,
    updated_at: &'a str,
}

impl<'a> From<&'a AccountProfile> for ProfileJson<'a> {
    fn from(profile: &'a AccountProfile) -> Self {
        Self {
            provider: profile.provider,
            alias: &profile.alias,
            display_label: profile.display_label.as_deref(),
            provider_account_reference: profile.provider_account_reference.as_deref(),
            is_active: profile.is_active,
            created_at: &profile.created_at,
            updated_at: &profile.updated_at,
        }
    }
}
