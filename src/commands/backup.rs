use crate::cli::BackupAction;
use crate::error::AppError;
use crate::logging::Logger;
use crate::storage::backup::{export_backup, inspect_backup, restore_backup};
use crate::system::paths::AppPaths;

/// Executes `agentdeck backup` subcommands.
pub fn execute(action: BackupAction, paths: &AppPaths, logger: Logger) -> Result<(), AppError> {
    match action {
        BackupAction::Export { path } => {
            logger.debug("backup", "exporting AgentDeck metadata backup");
            let summary = export_backup(paths, &path)?;
            println!(
                "Exported backup to '{}' (config_included={}, accounts={})",
                path.display(),
                summary.has_config,
                summary.account_count
            );
            println!(
                "Note: backup excludes provider credentials and usage history; account labels and metadata may still be sensitive."
            );
            Ok(())
        }
        BackupAction::Restore { path, dry_run } => {
            logger.debug("backup", "inspecting AgentDeck metadata backup");
            let bundle = inspect_backup(&path)?;
            println!(
                "Backup preview ('{}'): backup_version={}, created_at={}, config_included={}, accounts={}",
                path.display(),
                bundle.backup_version,
                bundle.created_at,
                bundle.config.is_some(),
                bundle.accounts.len()
            );

            if dry_run {
                println!("Dry run complete; no local files were modified.");
                return Ok(());
            }

            let outcome = restore_backup(paths, &bundle)?;
            println!(
                "Restored metadata (config_restored={}, accounts={})",
                outcome.restored_config, outcome.account_count
            );
            if !outcome.preserved_backups.is_empty() {
                let preserved: Vec<String> = outcome
                    .preserved_backups
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect();
                println!("Preserved previous files: {}", preserved.join(", "));
            }
            Ok(())
        }
    }
}
