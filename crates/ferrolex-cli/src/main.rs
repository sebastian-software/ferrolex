//! Reference and diagnostic command-line interface for ferrolex.
//!
//! The CLI is a supporting interface for the engine and managed dictionary
//! workflow; library consumers should use the public Rust crates directly.

#![forbid(unsafe_code)]

mod archive;
mod args;
mod commands;
mod error;
mod help;
mod online;
mod output;
mod sources;
#[cfg(test)]
mod tests;
mod user_dictionary;

use std::env;
use std::io;
use std::process::ExitCode;

use args::{Command, parse_arguments};
use commands::analyze::analyze;
use commands::check::check;
use commands::compile::{compile, inspect_artifact};
use commands::dictionary::dictionary;
use commands::explain::explain;
use commands::suggest::suggest;
use commands::validate::validate;
use error::CliError;
use output::{RunOutcome, print_line};

const RUNTIME_ERROR_EXIT_CODE: u8 = 3;

fn main() -> ExitCode {
    if online::run_background_work() {
        return ExitCode::SUCCESS;
    }
    let result = parse_arguments(env::args()).and_then(|command| {
        let result = run(&command);
        online::finish(&command, result.is_ok());
        result
    });
    match result {
        Ok(outcome) => outcome.exit_code(),
        // The reader has seen enough, for example `head`: no reason to complain.
        Err(CliError::WriteOutput(source)) if source.kind() == io::ErrorKind::BrokenPipe => {
            ExitCode::from(RUNTIME_ERROR_EXIT_CODE)
        }
        Err(error) => {
            eprintln!("error: {error}");
            if error.is_usage() {
                eprintln!("{}", help::USAGE);
                ExitCode::from(2)
            } else {
                ExitCode::from(RUNTIME_ERROR_EXIT_CODE)
            }
        }
    }
}

fn run(command: &Command) -> Result<RunOutcome, CliError> {
    match command {
        Command::Help(help) => {
            print_line(format_args!("{help}{}", help::EXIT_CODES))?;
            Ok(RunOutcome::Success)
        }
        Command::Version => {
            print_line(concat!("ferrolex ", env!("CARGO_PKG_VERSION")))?;
            Ok(RunOutcome::Success)
        }
        Command::Check(command) => check(command),
        Command::Suggest(command) => suggest(command),
        Command::Explain(command) => explain(command),
        Command::Analyze(command) => analyze(command),
        Command::Compile(command) => compile(command),
        Command::Inspect(path) => inspect_artifact(path),
        Command::Validate(command) => validate(command),
        Command::Dictionary(command) => dictionary(command),
        Command::Telemetry(action) => online::telemetry(*action),
    }
}
