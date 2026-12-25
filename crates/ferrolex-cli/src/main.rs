//! Reference and diagnostic command-line interface for ferrolex.
//!
//! The CLI is a supporting interface for the engine and managed dictionary
//! workflow; library consumers should use the public Rust crates directly.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::env;
use std::error::Error;
use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Read as _, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};

// ==== Argument model and parsing modules ====
mod args;
mod commands;
mod help;

pub(crate) use args::{
    AnalyzeCommand, CheckCommand, CheckInput, CheckTarget, CliError, Command, CompileCommand,
    DictionaryCommand, DictionarySources, ExplainCommand, LineIndex, OutputFormat, RunOutcome,
    SuggestCommand, ValidateCommand, parse_arguments,
};

// ==== Command implementations, output, and diagnostics ====
pub(crate) use commands::{
    analyze, check, compile, dictionary, explain, inspect_artifact, suggest, validate,
};

// ==== CLI dependencies ====
use std::time::{Duration, SystemTime};

use ferralk::ferralk_glob::{Pattern, PatternError, PatternOptions, path_bytes};
use ferralk::{ErrorPolicy, Verdict, WalkEntry, WalkEntryKind, WalkError, WalkOptions, Walker};
use ferrolex::catalog_import_options;
use ferrolex_code::{
    Analyzer, AnalyzerConfigError, CommentSyntax, DirectiveProblem, Document, ProjectConfig,
    ProjectConfigError,
};
use ferrolex_compiler::{
    CompileError, CompiledDictionary, FrequencyListError, LoadError, MAX_COMPILED_ARTIFACT_BYTES,
    ValidationError, compile_frequency_word_list, compile_words, inspect_compiled_artifact,
    is_frequency_word_list, parse_frequency_word_list,
};
use ferrolex_core::{
    Checker, Completeness, Dictionary, Normalization, UserDictionary, WordList, contains_normalized,
};
use ferrolex_dictionaries::{
    DictionaryInstaller, FetchError as DictionaryFetchError, InstalledDictionary,
    LIBREOFFICE_CATALOG, LibreOfficeDictionary, ManifestError as DictionaryManifestError,
    UreqFetcher, find_locale,
};
use ferrolex_hunspell::{
    AcceptedPiece, AffixKind, Derivation, Explanation, HunspellDictionary, ImportError,
    ImportOptions, Rejection, SourceFile, import_with_options,
};
use ferrolex_suggest::{SuggestOptions, Suggester};
use ferrolex_text::check_text;
use fs2::FileExt as _;
use serde_json::json;

// ==== Runtime constants ====
const RUNTIME_ERROR_EXIT_CODE: u8 = 3;
const MAX_ANALYSIS_SUGGESTION_CACHE_ENTRIES: usize = 4_096;
const STALE_TEMPORARY_FILE_AGE: Duration = Duration::from_hours(1);
static TEMPORARY_FILE_COUNTER: AtomicUsize = AtomicUsize::new(0);

// ==== Entry point and command dispatch ====
fn main() -> ExitCode {
    match run(env::args()) {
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

fn run(arguments: impl IntoIterator<Item = String>) -> Result<RunOutcome, CliError> {
    match parse_arguments(arguments)? {
        Command::Help(help) => {
            println!("{help}{}", help::EXIT_CODES);
            Ok(RunOutcome::Success)
        }
        Command::Version => {
            println!("ferrolex {}", env!("CARGO_PKG_VERSION"));
            Ok(RunOutcome::Success)
        }
        Command::Check(command) => check(&command),
        Command::Suggest(command) => suggest(&command),
        Command::Explain(command) => explain(&command),
        Command::Analyze(command) => analyze(&command),
        Command::Compile(command) => compile(&command),
        Command::Inspect(path) => inspect_artifact(&path),
        Command::Validate(command) => validate(&command),
        Command::Dictionary(command) => dictionary(&command),
    }
}

fn global_user_dictionary_path() -> Result<PathBuf, CliError> {
    if let Some(directory) = env::var_os("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(directory).join("ferrolex/words.txt"));
    }
    env::var_os("HOME")
        .map(|directory| PathBuf::from(directory).join(".config/ferrolex/words.txt"))
        .ok_or_else(|| CliError::Usage("`--global` requires HOME or XDG_CONFIG_HOME".to_owned()))
}

fn load_user_dictionaries() -> Result<Vec<WordList>, CliError> {
    let mut paths = vec![PathBuf::from(".ferrolex/words.txt")];
    if let Ok(global_path) = global_user_dictionary_path()
        && global_path != paths[0]
    {
        paths.push(global_path);
    }

    let mut dictionaries = Vec::new();
    for path in paths {
        match fs::read_to_string(&path) {
            Ok(text) => dictionaries.push(WordList::from_text(Normalization::Nfc, &text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(source) => return Err(CliError::ReadDictionary { path, source }),
        }
    }
    Ok(dictionaries)
}

// ==== Tests ====
#[cfg(test)]
mod tests;
