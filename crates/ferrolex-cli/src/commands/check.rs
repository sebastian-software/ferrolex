//! `ferrolex check`

use std::fs;
use std::io::{self, Read as _};
use std::path::Path;

use ferrolex_core::{Checker, contains_normalized};
use ferrolex_text::check_text;
use serde_json::json;

use crate::args::{CheckCommand, CheckInput, CheckTarget, OutputFormat};
use crate::error::CliError;
use crate::output::{LineIndex, Report, RunOutcome, print_line};
use crate::sources::load_dictionaries;

pub(crate) fn check(command: &CheckCommand) -> Result<RunOutcome, CliError> {
    let checker = load_dictionaries(&command.sources, "check")?;

    match &command.target {
        CheckTarget::Word(word) => check_word(&checker, word, command.output_format),
        CheckTarget::Inputs(inputs) => check_inputs(&checker, inputs, command.output_format),
    }
}

pub(crate) fn check_word(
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

pub(crate) fn check_inputs(
    checker: &Checker,
    inputs: &[CheckInput],
    output_format: OutputFormat,
) -> Result<RunOutcome, CliError> {
    let mut outcome = RunOutcome::Success;
    let mut report = Report::new(output_format);

    for input in inputs {
        let input_outcome = match input {
            CheckInput::File(path) => check_file(checker, path, &mut report)?,
            CheckInput::Stdin => check_stdin(checker, &mut report)?,
        };
        if input_outcome == RunOutcome::Misspelled {
            outcome = RunOutcome::Misspelled;
        }
    }

    Ok(outcome)
}

fn check_file(checker: &Checker, path: &Path, report: &mut Report) -> Result<RunOutcome, CliError> {
    let text = fs::read_to_string(path).map_err(|source| CliError::ReadInput {
        path: path.to_path_buf(),
        source,
    })?;
    check_source(checker, path, &text, report)
}

fn check_stdin(checker: &Checker, report: &mut Report) -> Result<RunOutcome, CliError> {
    let path = Path::new("-");
    let mut text = String::new();
    io::stdin()
        .read_to_string(&mut text)
        .map_err(|source| CliError::ReadInput {
            path: path.to_path_buf(),
            source,
        })?;
    check_source(checker, path, &text, report)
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
