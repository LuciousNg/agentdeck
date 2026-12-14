mod account;
mod cli;
mod commands;
mod error;
mod logging;
mod providers;
mod storage;
mod system;
mod ui;

use std::process::ExitCode;

use clap::Parser;

use crate::cli::Cli;
use crate::error::AppError;
use crate::logging::Logger;
use crate::system::paths::AppPaths;

fn run() -> Result<(), AppError> {
    let cli = Cli::parse();
    let logger = Logger::new(cli.verbose);

    logger.debug("startup", "resolving platform paths");
    let paths = AppPaths::resolve(cli.config.as_deref())?;

    commands::run(cli.command_or_default(), &paths, logger)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
