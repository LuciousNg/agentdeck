use crate::error::AppError;
use crate::logging::Logger;
use crate::providers::exec::SystemCommandRunner;
use crate::providers::{
    AuthStatus, InstallStatus, ProviderId, ProviderStatus, SwitchSupport, inspect_all,
};
use crate::storage::config::{AppConfig, OutputFormat};
use crate::system::paths::AppPaths;

/// Executes `agentdeck status`.
pub fn execute(
    provider_filter: Option<ProviderId>,
    paths: &AppPaths,
    logger: Logger,
) -> Result<(), AppError> {
    logger.debug(
        "status",
        "inspecting provider installations and auth status",
    );
    let (cfg, _) = AppConfig::load_for_paths(paths)?;
    let runner = SystemCommandRunner;
    let statuses = inspect_all(&runner, provider_filter);

    match cfg.output_format {
        OutputFormat::Text => {
            for (idx, status) in statuses.iter().enumerate() {
                if idx > 0 {
                    println!();
                }
                print_status_text(status);
            }
        }
        OutputFormat::Json => {
            let serialized = serde_json::to_string(&statuses).map_err(|err| {
                AppError::ConfigValidation(format!("json serialization error: {err}"))
            })?;
            println!("{serialized}");
        }
    }

    Ok(())
}

fn print_status_text(status: &ProviderStatus) {
    println!("{} ({})", status.display_name, status.provider);
    match &status.install {
        InstallStatus::Installed {
            executable,
            version,
        } => {
            println!("  install: installed ({})", executable.display());
            if let Some(ver) = version {
                println!("  version: {ver}");
            }
        }
        InstallStatus::NotInstalled => {
            println!("  install: not installed");
        }
    }

    match &status.auth {
        AuthStatus::Authenticated { method, detail } => {
            let mut msg = "authenticated".to_string();
            if let Some(m) = method {
                msg.push_str(&format!(" ({m})"));
            }
            if let Some(d) = detail {
                msg.push_str(&format!(" - {d}"));
            }
            println!("  auth: {msg}");
        }
        AuthStatus::Unauthenticated { detail } => {
            if let Some(d) = detail {
                println!("  auth: unauthenticated ({d})");
            } else {
                println!("  auth: unauthenticated");
            }
        }
        AuthStatus::Unsupported { reason } => {
            println!("  auth: unsupported ({reason})");
        }
        AuthStatus::Unavailable { reason } => {
            println!("  auth: unavailable ({reason})");
        }
    }

    match status.switch_support {
        SwitchSupport::Unsupported { .. } => {
            println!("  account_switch: unsupported");
        }
        SwitchSupport::Partial { .. } => {
            println!("  account_switch: partial (isolated config dir)");
        }
    }
}
