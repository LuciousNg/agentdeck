pub mod account;
pub mod backup;
pub mod config;
pub mod status;

use crate::cli::Commands;
use crate::error::AppError;
use crate::logging::Logger;
use crate::system::paths::AppPaths;

/// Dispatches the parsed CLI command.
pub fn run(command: Commands, paths: &AppPaths, logger: Logger) -> Result<(), AppError> {
    match command {
        Commands::Config { action } => config::execute(action, paths, logger),
        Commands::Account { action } => account::execute(action, paths, logger),
        Commands::Backup { action } => backup::execute(action, paths, logger),
        Commands::Status { provider } => status::execute(provider, paths, logger),
    }
}
