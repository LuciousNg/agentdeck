pub mod account;
pub mod backup;
pub mod config;
pub mod data;
pub mod status;
pub mod usage;

use crate::cli::Commands;
use crate::error::AppError;
use crate::logging::Logger;
use crate::system::paths::AppPaths;
use crate::ui;

/// Dispatches the parsed CLI command.
pub fn run(command: Commands, paths: &AppPaths, logger: Logger) -> Result<(), AppError> {
    match command {
        Commands::Config { action } => config::execute(action, paths, logger),
        Commands::Account { action } => account::execute(action, paths, logger),
        Commands::Backup { action } => backup::execute(action, paths, logger),
        Commands::Status { provider } => status::execute(provider, paths, logger),
        Commands::Usage {
            provider,
            record,
            action,
        } => usage::execute(provider, record, action, paths, logger),
        Commands::Data { action } => data::execute(action, paths, logger),
        Commands::Tui => ui::run(paths, logger),
    }
}
