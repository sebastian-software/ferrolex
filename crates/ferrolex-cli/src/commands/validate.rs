//! `ferrolex validate`

use std::path::Path;

use ferrolex_hunspell::SourceFile;
use serde_json::json;

use crate::args::{OutputFormat, ValidateCommand, ValidationTarget};
use crate::error::CliError;
use crate::output::{RunOutcome, print_line};
use crate::sources::{Purpose, import_hunspell_files, import_options, load_artifact};

pub(crate) fn validate(command: &ValidateCommand) -> Result<RunOutcome, CliError> {
    match command.target() {
        ValidationTarget::Hunspell { aff_path, dic_path } => {
            validate_hunspell(command.tolerant, aff_path, dic_path, command.format)
        }
        ValidationTarget::Compiled(path) => validate_compiled(path, command.format),
    }
}

fn validate_hunspell(
    tolerant: bool,
    aff_path: &Path,
    dic_path: &Path,
    output_format: OutputFormat,
) -> Result<RunOutcome, CliError> {
    match import_hunspell_files(
        aff_path,
        dic_path,
        import_options(tolerant),
        Purpose::Recognition,
    ) {
        Ok(_) => {
            print_validation_result(dic_path, true, output_format)?;
            Ok(RunOutcome::Success)
        }
        Err(CliError::Hunspell {
            source,
            is_tolerable,
            ..
        }) => {
            let path = match source.file() {
                SourceFile::Dictionary => dic_path,
                _ => aff_path,
            };
            Problem {
                path,
                line: source.line(),
                message: source.message(),
                is_tolerable,
            }
            .print(output_format)?;
            print_validation_result(dic_path, false, output_format)?;
            Ok(RunOutcome::Misspelled)
        }
        Err(error) => Err(error),
    }
}

/// Why a dictionary is not valid.
struct Problem<'error> {
    path: &'error Path,
    line: Option<usize>,
    message: &'error str,
    /// Whether `--tolerant` helps.
    is_tolerable: bool,
}

impl Problem<'_> {
    fn print(&self, output_format: OutputFormat) -> Result<(), CliError> {
        let Self {
            line,
            message,
            is_tolerable,
            ..
        } = self;
        let path = self.path.display();
        match output_format {
            OutputFormat::Text => {
                let line = line.map_or_else(String::new, |line| format!(":{line}"));
                print_line(format_args!("{path}{line}: {message}"))?;
                if *is_tolerable {
                    print_line("hint: `--tolerant` accepts the files")?;
                }
                Ok(())
            }
            OutputFormat::Json => print_line(json!({
                "type": "diagnostic",
                "command": "validate",
                "path": path.to_string(),
                "line": line,
                "message": message,
                "tolerable": is_tolerable,
            })),
        }
    }
}

fn print_validation_result(
    path: &Path,
    valid: bool,
    output_format: OutputFormat,
) -> Result<(), CliError> {
    match output_format {
        OutputFormat::Text if valid => print_line(format_args!("valid: {}", path.display())),
        OutputFormat::Text => Ok(()),
        OutputFormat::Json => print_line(json!({
            "type": "validation",
            "path": path.display().to_string(),
            "status": if valid { "valid" } else { "invalid" },
        })),
    }
}

fn validate_compiled(path: &Path, output_format: OutputFormat) -> Result<RunOutcome, CliError> {
    let message = match load_artifact(path) {
        Ok(dictionary) => dictionary.validate().err().map(|error| error.to_string()),
        Err(CliError::CompiledWordList { source, .. }) => Some(source.to_string()),
        Err(error) => return Err(error),
    };
    if let Some(message) = &message {
        Problem {
            path,
            line: None,
            message,
            is_tolerable: false,
        }
        .print(output_format)?;
    }
    print_validation_result(path, message.is_none(), output_format)?;
    Ok(if message.is_none() {
        RunOutcome::Success
    } else {
        RunOutcome::Misspelled
    })
}
