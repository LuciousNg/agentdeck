use crate::account::home::{has_contents, profiles_root};
use crate::cli::DataAction;
use crate::error::AppError;
use crate::logging::Logger;
use crate::storage::local_data::{delete_local_files, existing_local_files};
use crate::system::paths::AppPaths;

/// Executes `agentdeck data` subcommands.
pub fn execute(action: DataAction, paths: &AppPaths, logger: Logger) -> Result<(), AppError> {
    match action {
        DataAction::Delete { yes } => {
            logger.debug("data", "listing AgentDeck local files");
            let files = existing_local_files(paths);
            let profiles = profiles_root(&paths.data_dir);
            if has_contents(&profiles) {
                println!(
                    "Note: profile configuration directories under '{}' hold provider-managed login data and are never deleted by this command.",
                    profiles.display()
                );
            }
            if files.is_empty() {
                println!("No AgentDeck local files found.");
                return Ok(());
            }

            for file in &files {
                println!("{}", file.display());
            }
            if !yes {
                println!(
                    "Dry run: {} file(s) would be deleted. Run 'agentdeck data delete --yes' to delete them.",
                    files.len()
                );
                return Ok(());
            }

            delete_local_files(paths, &files)?;
            println!(
                "Deleted {} AgentDeck file(s). Provider files and credentials were not touched.",
                files.len()
            );
            Ok(())
        }
    }
}
