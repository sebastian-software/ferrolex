//! Errors that the user sees.

use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};

use app_tracking::cli::TelemetryCommandError;
use clap::error::ErrorKind;
use ferralk::WalkError;
use ferralk::ferralk_glob::PatternError;
use ferrolex_code::{IgnorePatternError, ProjectConfigError};
use ferrolex_compiler::{CompileError, FrequencyListError, LoadError};
use ferrolex_core::{UserWordError, WordListError};
use ferrolex_dictionaries::CacheError;
use ferrolex_hunspell::ImportError;

/// The messages do not contain the cause, see [`CliError::report`].
#[derive(Debug, thiserror::Error)]
pub(crate) enum CliError {
    /// The user asked for help or the version, or the command line is not valid.
    #[error(transparent)]
    Usage(#[from] clap::Error),
    #[error("could not read `{}`", path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("could not write `{}`", path.display())]
    Write { path: PathBuf, source: io::Error },
    #[error("could not write the output")]
    WriteOutput(#[source] io::Error),
    #[error("could not find all files")]
    Walk(#[source] WalkError),
    #[error("invalid pattern `{pattern}`")]
    Pattern {
        pattern: String,
        source: PatternError,
    },
    #[error("invalid word list `{}`", path.display())]
    WordList {
        path: PathBuf,
        source: WordListError,
    },
    #[error("invalid word list `{}`", path.display())]
    FrequencyList {
        path: PathBuf,
        source: FrequencyListError,
    },
    #[error("invalid compiled word list `{}`", path.display())]
    CompiledWordList { path: PathBuf, source: LoadError },
    #[error("invalid Hunspell dictionary `{}`", path.display())]
    Hunspell {
        path: PathBuf,
        source: ImportError,
        /// Whether `--tolerant` helps.
        is_tolerable: bool,
    },
    #[error("could not compile the word list")]
    Compile(#[source] CompileError),
    #[error("could not add the word")]
    UserWord(#[source] UserWordError),
    #[error("invalid project configuration `{}`", path.display())]
    ProjectConfig {
        path: PathBuf,
        source: ProjectConfigError,
    },
    #[error("invalid project configuration `{}`", path.display())]
    IgnorePattern {
        path: PathBuf,
        source: IgnorePatternError,
    },
    /// The text says why and what else the user can do.
    #[error("could not download the dictionary: {0}")]
    Download(String),
    #[error("could not unpack the dictionary")]
    Unpack(#[source] io::Error),
    #[error("could not use the dictionary cache")]
    Cache(#[source] CacheError),
    /// Its message already contains the cause.
    #[error("{0}")]
    Telemetry(TelemetryCommandError),
}

impl CliError {
    /// The command line is valid by itself, but not in this situation.
    pub(crate) fn usage(message: impl std::fmt::Display) -> Self {
        clap::Error::raw(
            ErrorKind::MissingRequiredArgument,
            format_args!("{message}\n"),
        )
        .into()
    }

    /// Adds the path to an error of the file system.
    pub(crate) fn read(path: &Path) -> impl FnOnce(io::Error) -> Self {
        let path = path.to_path_buf();
        move |source| Self::Read { path, source }
    }

    /// Adds the path to an error of the file system.
    pub(crate) fn write(path: &Path) -> impl FnOnce(io::Error) -> Self {
        let path = path.to_path_buf();
        move |source| Self::Write { path, source }
    }

    /// Describes the error with all its causes.
    pub(crate) fn report(&self) -> String {
        let mut report = self.to_string();
        let mut cause = self.source();
        while let Some(error) = cause {
            report.push_str(": ");
            report.push_str(&error.to_string());
            cause = error.source();
        }
        report
    }

    /// What the user can do about it.
    pub(crate) const fn hint(&self) -> Option<&'static str> {
        match self {
            Self::Cache(CacheError::Conflict { .. }) => {
                Some("use `dictionary install --replace` to overwrite existing dictionary files")
            }
            Self::Hunspell {
                is_tolerable: true, ..
            } => Some("`--tolerant` accepts the files"),
            _ => None,
        }
    }
}
