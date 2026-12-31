//! `ferrolex check`

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ferrolex_core::{Checker, contains_normalized};
use ferrolex_text::check_text;
use serde_json::json;

use crate::args::{CheckCommand, OutputFormat};
use crate::error::CliError;
use crate::output::{LineIndex, Report, RunOutcome, print_line};
use crate::sources::{Purpose, load_dictionaries};

pub(crate) fn check(command: &CheckCommand) -> Result<RunOutcome, CliError> {
    let files = &command.target.files;
    if files.iter().filter(|path| is_standard_input(path)).count() > 1 {
        return Err(CliError::usage("the standard input can only be read once"));
    }
    let checker = load_dictionaries(&command.sources, Purpose::Recognition)?;

    match &command.target.word {
        Some(word) => check_word(&checker, word, command.format),
        None => check_files(&checker, files, command.format),
    }
}

fn check_word(
    checker: &Checker,
    word: &str,
    output_format: OutputFormat,
) -> Result<RunOutcome, CliError> {
    let accepted = contains_normalized(checker, word);
    let status = if accepted { "accepted" } else { "misspelled" };
    match output_format {
        OutputFormat::Text => print_line(format_args!("{status}: {word}"))?,
        OutputFormat::Json => print_line(json!({
            "type": "word",
            "command": "check",
            "word": word,
            "status": status,
        }))?,
    }

    Ok(if accepted {
        RunOutcome::Success
    } else {
        RunOutcome::Misspelled
    })
}

fn check_files(
    checker: &Checker,
    paths: &[PathBuf],
    output_format: OutputFormat,
) -> Result<RunOutcome, CliError> {
    let mut outcome = RunOutcome::Success;
    let mut report = Report::new(output_format);

    for path in paths {
        let text = if is_standard_input(path) {
            io::read_to_string(io::stdin())
        } else {
            fs::read_to_string(path)
        }
        .map_err(CliError::read(path))?;
        if check_source(checker, path, &text, &mut report)? == RunOutcome::Misspelled {
            outcome = RunOutcome::Misspelled;
        }
    }

    Ok(outcome)
}

fn is_standard_input(path: &Path) -> bool {
    path.as_os_str() == "-"
}

fn check_source(
    checker: &Checker,
    path: &Path,
    text: &str,
    report: &mut Report,
) -> Result<RunOutcome, CliError> {
    let mut misspelled = false;

    let line_index = LineIndex::new(text);
    for issue in check_text(checker, text) {
        let word = issue.word();
        let (line, column) = line_index.line_and_column(text, issue.range().start);
        match report.format {
            OutputFormat::Text => {
                let path = path.display();
                report.write(format_args!("{path}:{line}:{column}: misspelled: {word}"))?;
            }
            OutputFormat::Json => report.write(json!({
                "type": "finding",
                "kind": "spelling",
                "command": "check",
                "path": path.display().to_string(),
                "line": line,
                "column": column,
                "word": word,
            }))?,
        }
        misspelled = true;
    }
    report.flush()?;

    Ok(if misspelled {
        RunOutcome::Misspelled
    } else {
        RunOutcome::Success
    })
}
