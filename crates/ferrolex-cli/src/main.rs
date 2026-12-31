//! Reference and diagnostic command-line interface for ferrolex.
//!
//! The CLI is a supporting interface for the engine and managed dictionary
//! workflow; library consumers should use the public Rust crates directly.

#![forbid(unsafe_code)]

mod archive;
mod args;
mod commands;
mod error;
mod online;
mod output;
mod parallel;
mod sources;
mod user_dictionary;

use std::io;
use std::process::ExitCode;

use clap::Parser as _;

use args::{Cli, Command};
use commands::analyze::analyze;
use commands::check::check;
use commands::compile::{compile, inspect};
use commands::dictionary::dictionary;
use commands::explain::explain;
use commands::suggest::suggest;
use commands::validate::validate;
use error::CliError;
use output::RunOutcome;

const USAGE_ERROR_EXIT_CODE: u8 = 2;
const RUNTIME_ERROR_EXIT_CODE: u8 = 3;

fn main() -> ExitCode {
    if online::run_background_work() {
        return ExitCode::SUCCESS;
    }
    let result = Cli::try_parse()
        .map_err(CliError::from)
        .and_then(|Cli { command }| {
            let result = run(&command);
            online::finish(&command, result.is_ok());
            result
        });
    match result {
        Ok(outcome) => outcome.exit_code(),
        Err(error) => fail(error),
    }
}

fn run(command: &Command) -> Result<RunOutcome, CliError> {
    match command {
        Command::Check(command) => check(command),
        Command::Suggest(command) => suggest(command),
        Command::Explain(command) => explain(command),
        Command::Analyze(command) => analyze(command),
        Command::Compile(command) => compile(command),
        Command::Inspect(command) => inspect(command),
        Command::Validate(command) => validate(command),
        Command::Dictionary(command) => dictionary(command),
        Command::Telemetry(command) => online::telemetry(command.to_action()),
    }
}

/// Tells the user why there is no result.
fn fail(error: CliError) -> ExitCode {
    match error {
        CliError::Usage(message) => match message.print() {
            Ok(()) if message.use_stderr() => ExitCode::from(USAGE_ERROR_EXIT_CODE),
            Ok(()) => ExitCode::SUCCESS,
            Err(source) => fail(CliError::WriteOutput(source)),
        },
        // The reader has seen enough, for example `head`: no reason to complain.
        CliError::WriteOutput(source) if source.kind() == io::ErrorKind::BrokenPipe => {
            ExitCode::from(RUNTIME_ERROR_EXIT_CODE)
        }
        error => {
            eprintln!("error: {}", error.report());
            if let Some(hint) = error.hint() {
                eprintln!("hint: {hint}");
            }
            ExitCode::from(RUNTIME_ERROR_EXIT_CODE)
        }
    }
}
