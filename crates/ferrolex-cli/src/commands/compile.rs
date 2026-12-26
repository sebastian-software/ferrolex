//! `ferrolex compile` and `ferrolex inspect`

use std::fs::{self, OpenOptions};
use std::io::Write as _;

use ferrolex_compiler::{
    compile_frequency_word_list, compile_words, inspect_compiled_artifact, is_frequency_word_list,
};
use ferrolex_core::{Normalization, WordList};

use crate::args::{CompileCommand, InspectCommand};
use crate::error::CliError;
use crate::output::{RunOutcome, print_line};
use crate::sources::read_compiled_artifact;

pub(crate) fn compile(command: &CompileCommand) -> Result<RunOutcome, CliError> {
    let source_path = &command.dictionary;
    let output_path = &command.output;
    eprintln!("reading word list from {}...", source_path.display());
    let text = fs::read_to_string(source_path).map_err(CliError::read(source_path))?;
    let (compiled, description) = if is_frequency_word_list(&text) {
        eprintln!("building frequency-annotated word-list artifact...");
        (
            compile_frequency_word_list(&text).map_err(|source| CliError::FrequencyList {
                path: source_path.clone(),
                source,
            })?,
            "frequency-annotated words".to_owned(),
        )
    } else {
        let dictionary = WordList::from_text(Normalization::Exact, &text).map_err(|source| {
            CliError::WordList {
                path: source_path.clone(),
                source,
            }
        })?;
        eprintln!("building word-list artifact...");
        (
            compile_words(dictionary.words()).map_err(CliError::Compile)?,
            format!("{} words", dictionary.len()),
        )
    };
    let write_error = |source| CliError::write(output_path)(source);
    // Check the same open file that will receive the bytes, before truncating it.
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(output_path)
        .map_err(write_error)?;
    let mut output = same_file::Handle::from_file(file).map_err(write_error)?;
    if same_file::Handle::from_path(source_path).map_err(write_error)? == output {
        return Err(CliError::usage(format_args!(
            "output `{}` refers to source dictionary `{}`",
            output_path.display(),
            source_path.display()
        )));
    }
    eprintln!("writing compiled artifact to {}...", output_path.display());
    let file = output.as_file_mut();
    if file.metadata().map_err(write_error)?.is_file() {
        file.set_len(0).map_err(write_error)?;
    }
    file.write_all(&compiled).map_err(write_error)?;

    print_line(format_args!(
        "compiled: {} ({description})",
        output_path.display(),
    ))?;
    Ok(RunOutcome::Success)
}

pub(crate) fn inspect(command: &InspectCommand) -> Result<RunOutcome, CliError> {
    let path = &command.path;
    let bytes = read_compiled_artifact(path)?;
    let metadata =
        inspect_compiled_artifact(&bytes).map_err(|source| CliError::CompiledWordList {
            path: path.clone(),
            source,
        })?;
    print_line(format_args!("artifact: {}", path.display()))?;
    print_line("format: FLEXDIC")?;
    print_line(format_args!(
        "format-version: {}",
        metadata.format_version()
    ))?;
    print_line(format_args!("feature-bits: {:#x}", metadata.feature_bits()))?;
    print_line(format_args!("entries: {}", metadata.word_count()))?;
    Ok(RunOutcome::Success)
}
