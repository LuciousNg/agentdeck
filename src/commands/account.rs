use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::account::AccountProfile;
use crate::account::home::{
    ensure_profile_home, has_contents, home_env_var, move_profile_home, profile_home,
};
use crate::cli::{AccountAction, ShellKind};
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
                            print_profile_text(profile, &paths.data_dir);
                        }
                    }
                }
                OutputFormat::Json => {
                    let items: Vec<ProfileJson<'_>> = profiles
                        .into_iter()
                        .map(|p| ProfileJson::new(p, &paths.data_dir))
                        .collect();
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
            if home_env_var(provider).is_some() {
                println!(
                    "Run 'agentdeck account env {} {}' to use this profile's isolated configuration directory.",
                    added.provider, added.alias
                );
            }
            Ok(())
        }
        AccountAction::Rename {
            provider,
            old_alias,
            new_alias,
        } => {
            logger.debug("account", "renaming account profile");
            let mut store = load_accounts(&paths.accounts_file)?;
            let old_home = store
                .find(provider, &old_alias)
                .and_then(|p| profile_home(&paths.data_dir, provider, &p.alias));
            let renamed = store.rename(provider, &old_alias, new_alias)?.clone();
            let new_home = profile_home(&paths.data_dir, provider, &renamed.alias);

            let moved = match (&old_home, &new_home) {
                (Some(from), Some(to)) => move_profile_home(from, to)?.map(|to| (from.clone(), to)),
                _ => None,
            };
            if let Err(err) = save_accounts(&paths.accounts_file, &store) {
                if let Some((from, to)) = &moved {
                    let _ = move_profile_home(to, from);
                }
                return Err(err);
            }

            println!(
                "Renamed {} profile '{}' -> '{}'",
                renamed.provider, old_alias, renamed.alias
            );
            if let Some((_, to)) = moved {
                println!(
                    "Moved profile configuration directory to '{}'",
                    to.display()
                );
            }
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
            if let Some(home) = profile_home(&paths.data_dir, provider, &removed.alias)
                && has_contents(&home)
            {
                println!(
                    "Kept profile configuration directory '{}' because it holds provider-managed login data; delete it yourself to discard that login.",
                    home.display()
                );
            }
            Ok(())
        }
        AccountAction::Env {
            provider,
            alias,
            shell,
        } => {
            logger.debug("account", "printing profile environment");
            let store = load_accounts(&paths.accounts_file)?;
            let profile =
                store
                    .find(provider, &alias)
                    .ok_or_else(|| AppError::AccountNotFound {
                        provider: provider.to_string(),
                        alias: alias.clone(),
                    })?;

            let (Some(var), Some(home)) = (
                home_env_var(provider),
                profile_home(&paths.data_dir, provider, &profile.alias),
            ) else {
                return Err(AppError::UnsupportedCapability {
                    provider: provider.to_string(),
                    capability: "isolated profile configuration".to_string(),
                    guidance: switch_guidance(provider).to_string(),
                });
            };

            ensure_profile_home(&home)?;
            let shell = shell.unwrap_or_else(ShellKind::platform_default);
            println!("{}", env_assignment(shell, var, &home));
            eprintln!("{}", apply_hint(shell, provider, &profile.alias));
            eprintln!(
                "Then run '{}' in that shell to sign this profile in.",
                login_command(provider)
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

            Err(AppError::UnsupportedCapability {
                provider: provider.to_string(),
                capability: "account switching".to_string(),
                guidance: switch_guidance(provider).to_string(),
            })
        }
    }
}

fn switch_guidance(provider: ProviderId) -> &'static str {
    match provider.switch_support() {
        SwitchSupport::Unsupported { guidance } | SwitchSupport::Partial { guidance } => guidance,
    }
}

fn login_command(provider: ProviderId) -> &'static str {
    match provider {
        ProviderId::Claude => "claude auth login",
        ProviderId::Codex => "codex login",
        ProviderId::Antigravity => "agy",
        ProviderId::Gemini => "gemini",
    }
}

/// Shell statement that sets `var` to `path` for the current shell session.
fn env_assignment(shell: ShellKind, var: &str, path: &Path) -> String {
    let value = path.display().to_string();
    match shell {
        ShellKind::Powershell => format!("$env:{var} = '{}'", value.replace('\'', "''")),
        ShellKind::Posix => format!("export {var}='{}'", value.replace('\'', r"'\''")),
        ShellKind::Cmd => format!("set \"{var}={value}\""),
    }
}

fn apply_hint(shell: ShellKind, provider: ProviderId, alias: &str) -> String {
    match shell {
        ShellKind::Powershell => format!(
            "Apply it in the current shell: agentdeck account env {provider} {alias} | Invoke-Expression"
        ),
        ShellKind::Posix => format!(
            "Apply it in the current shell: eval \"$(agentdeck account env {provider} {alias} --shell posix)\""
        ),
        ShellKind::Cmd => format!(
            "Apply it in the current shell: for /f \"delims=\" %i in ('agentdeck account env {provider} {alias} --shell cmd') do %i"
        ),
    }
}

fn print_profile_text(profile: &AccountProfile, data_dir: &Path) {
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
    if let Some(home) = profile_home(data_dir, profile.provider, &profile.alias) {
        parts.push(format!("config_dir={}", home.display()));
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
    config_dir: Option<PathBuf>,
    created_at: &'a str,
    updated_at: &'a str,
}

impl<'a> ProfileJson<'a> {
    fn new(profile: &'a AccountProfile, data_dir: &Path) -> Self {
        Self {
            provider: profile.provider,
            alias: &profile.alias,
            display_label: profile.display_label.as_deref(),
            provider_account_reference: profile.provider_account_reference.as_deref(),
            is_active: profile.is_active,
            config_dir: profile_home(data_dir, profile.provider, &profile.alias),
            created_at: &profile.created_at,
            updated_at: &profile.updated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_assignment_quotes_paths_per_shell() {
        let path = Path::new("/home/o'neil/profiles/claude/work");
        assert_eq!(
            env_assignment(ShellKind::Powershell, "CLAUDE_CONFIG_DIR", path),
            "$env:CLAUDE_CONFIG_DIR = '/home/o''neil/profiles/claude/work'"
        );
        assert_eq!(
            env_assignment(ShellKind::Posix, "CODEX_HOME", path),
            r"export CODEX_HOME='/home/o'\''neil/profiles/claude/work'"
        );
        assert_eq!(
            env_assignment(
                ShellKind::Cmd,
                "CODEX_HOME",
                Path::new(r"C:\data\codex\work")
            ),
            r#"set "CODEX_HOME=C:\data\codex\work""#
        );
    }
}
