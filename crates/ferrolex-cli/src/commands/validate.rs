//! `ferrolex validate`

use std::path::Path;

use ferrolex_hunspell::{ImportError, SourceFile};
use serde_json::json;

use crate::args::{OutputFormat, ValidateCommand};
use crate::error::CliError;
use crate::output::{RunOutcome, print_json};
use crate::sources::{import_hunspell_files, import_options, load_artifact};

pub(crate) fn validate(command: &ValidateCommand) -> Result<RunOutcome, CliError> {
    match command {
        ValidateCommand::Hunspell {
            tolerant,
            aff_path,
            dic_path,
            output_format,
        } => validate_hunspell(*tolerant, aff_path, dic_path, *output_format),
        ValidateCommand::Compiled {
            path,
            output_format,
        } => validate_compiled(path, *output_format),
    }
}

pub(crate) fn validate_hunspell(
    tolerant: bool,
    aff_path: &Path,
    dic_path: &Path,
    output_format: OutputFormat,
) -> Result<RunOutcome, CliError> {
    match import_hunspell_files(aff_path, dic_path, import_options(tolerant)) {
        Ok(_) => {
            print_validation_result(dic_path, true, output_format);
            Ok(RunOutcome::Success)
        }
        Err(CliError::ImportHunspell {
            source,
            is_tolerable,
            ..
        }) => {
            print_import_error(&source, aff_path, dic_path, is_tolerable, output_format);
            print_validation_result(dic_path, false, output_format);
            Ok(RunOutcome::Misspelled)
        }
        Err(error) => Err(error),
    }
}

fn print_import_error(
    error: &ImportError,
    aff_path: &Path,
    dic_path: &Path,
    is_tolerable: bool,
    output_format: OutputFormat,
) {
    let path = match error.file() {
        SourceFile::Dictionary => dic_path,
        _ => aff_path,
    }
    .display();
    match output_format {
        OutputFormat::Text => {
            let line = error
                .line()
                .map_or_else(String::new, |line| format!(":{line}"));
            println!("{path}{line}: {}", error.message());
            if is_tolerable {
                println!("hint: `--tolerant` accepts the files");
            }
        }
        OutputFormat::Json => print_json(json!({
            "type": "diagnostic",
            "command": "validate",
            "path": path.to_string(),
            "line": error.line(),
            "message": error.message(),
            "tolerable": is_tolerable,
        })),
    }
}

pub(crate) fn print_validation_result(path: &Path, valid: bool, output_format: OutputFormat) {
    match output_format {
        OutputFormat::Text if valid => println!("valid: {}", path.display()),
        OutputFormat::Text => {}
        OutputFormat::Json => print_json(json!({
            "type": "validation",
            "path": path.display().to_string(),
            "status": if valid { "valid" } else { "invalid" },
        })),
    }
}

pub(crate) fn validate_compiled(
    path: &Path,
    output_format: OutputFormat,
) -> Result<RunOutcome, CliError> {
    load_artifact(path)?
        .validate()
        .map_err(|source| CliError::ValidateArtifact {
            path: path.to_path_buf(),
            source,
        })?;
    print_validation_result(path, true, output_format);
    Ok(RunOutcome::Success)
}
