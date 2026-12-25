//! Errors that the user sees.

use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;

use app_tracking::cli::TelemetryCommandError;
use ferralk::WalkError;
use ferralk::ferralk_glob::PatternError;
use ferrolex_code::{AnalyzerConfigError, ProjectConfigError};
use ferrolex_compiler::{CompileError, FrequencyListError, LoadError};
use ferrolex_core::{UserWordError, WordListError};
use ferrolex_dictionaries::{FetchError, ManifestError};
use ferrolex_hunspell::ImportError;

#[derive(Debug)]
pub(crate) enum CliError {
    Usage(String),
    ReadDictionary {
        path: PathBuf,
        source: io::Error,
    },
    ReadInput {
        path: PathBuf,
        source: io::Error,
    },
    WalkInput(WalkError),
    InvalidGlob {
        pattern: String,
        source: PatternError,
    },
    ImportHunspell {
        aff_path: PathBuf,
        source: ImportError,
        /// Whether `--tolerant` helps.
        is_tolerable: bool,
    },
    WriteArtifact {
        path: PathBuf,
        source: io::Error,
    },
    CompileDictionary(CompileError),
    CompileFrequencyList(FrequencyListError),
    InvalidDictionary(WordListError),
    LoadArtifact {
        path: PathBuf,
        source: LoadError,
    },
    WriteUserDictionary {
        path: PathBuf,
        source: io::Error,
    },
    InvalidUserWord(UserWordError),
    ReadProjectConfig {
        path: PathBuf,
        source: io::Error,
    },
    ProjectConfig {
        path: PathBuf,
        source: ProjectConfigError,
    },
    ApplyProjectConfig {
        path: PathBuf,
        source: AnalyzerConfigError,
    },
    DictionaryManifest(ManifestError),
    FetchDictionary(FetchError),
    Telemetry(TelemetryCommandError),
    WriteOutput(io::Error),
}

impl CliError {
    pub(crate) const fn is_usage(&self) -> bool {
        matches!(
            self,
            Self::Usage(_) | Self::Telemetry(TelemetryCommandError::Usage(_))
        )
    }
}

impl fmt::Display for CliError {
    #[expect(
        clippy::too_many_lines,
        reason = "each error variant keeps its path-aware diagnostic adjacent to its definition"
    )]
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) => formatter.write_str(message),
            Self::ReadDictionary { path, source } => {
                write!(
                    formatter,
                    "could not read dictionary `{}`: {source}",
                    path.display()
                )
            }
            Self::ReadInput { path, source } => {
                write!(
                    formatter,
                    "could not read input `{}`: {source}",
                    path.display()
                )
            }
            Self::WalkInput(source) => {
                write!(
                    formatter,
                    "could not read input `{}`",
                    source.path().display()
                )?;
                source
                    .source()
                    .map_or(Ok(()), |cause| write!(formatter, ": {cause}"))
            }
            Self::InvalidGlob { pattern, source } => {
                write!(formatter, "invalid glob `{pattern}`: {source}")
            }
            Self::ImportHunspell {
                aff_path,
                source,
                is_tolerable,
            } => {
                write!(
                    formatter,
                    "could not load Hunspell dictionary `{}`: {source}",
                    aff_path.display()
                )?;
                if *is_tolerable {
                    formatter.write_str("; `--tolerant` accepts it")?;
                }
                Ok(())
            }
            Self::WriteArtifact { path, source } => {
                write!(
                    formatter,
                    "could not write artifact `{}`: {source}",
                    path.display()
                )
            }
            Self::CompileDictionary(source) => {
                write!(formatter, "could not compile dictionary: {source}")
            }
            Self::CompileFrequencyList(source) => {
                write!(formatter, "could not compile frequency word list: {source}")
            }
            Self::InvalidDictionary(source) => {
                write!(formatter, "invalid dictionary: {source}")
            }
            Self::LoadArtifact { path, source } => {
                write!(
                    formatter,
                    "invalid compiled artifact `{}`: {source}",
                    path.display()
                )
            }
            Self::WriteUserDictionary { path, source } => {
                write!(
                    formatter,
                    "could not atomically write user dictionary `{}`: {source}",
                    path.display()
                )
            }
            Self::InvalidUserWord(source) => {
                write!(formatter, "invalid user dictionary word: {source}")
            }
            Self::ReadProjectConfig { path, source } => {
                write!(
                    formatter,
                    "could not read project config `{}`: {source}",
                    path.display()
                )
            }
            Self::ProjectConfig { path, source } => {
                write!(
                    formatter,
                    "invalid project config `{}`: {source}",
                    path.display()
                )
            }
            Self::ApplyProjectConfig { path, source } => {
                write!(
                    formatter,
                    "could not apply project config `{}`: {source}",
                    path.display()
                )
            }
            Self::DictionaryManifest(source) => {
                write!(formatter, "invalid dictionary review manifest: {source}")
            }
            Self::FetchDictionary(FetchError::Transport(reason)) => {
                write!(formatter, "could not download the dictionary: {reason}")
            }
            Self::FetchDictionary(source) => {
                write!(formatter, "could not install the dictionary: {source}")
            }
            Self::Telemetry(source) => source.fmt(formatter),
            Self::WriteOutput(source) => {
                write!(formatter, "could not write the output: {source}")
            }
        }
    }
}

impl Error for CliError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Usage(_) => None,
            Self::ReadDictionary { source, .. }
            | Self::ReadInput { source, .. }
            | Self::WriteArtifact { source, .. }
            | Self::WriteUserDictionary { source, .. }
            | Self::ReadProjectConfig { source, .. }
            | Self::WriteOutput(source) => Some(source),
            Self::WalkInput(source) => Some(source),
            Self::InvalidGlob { source, .. } => Some(source),
            Self::CompileDictionary(source) => Some(source),
            Self::CompileFrequencyList(source) => Some(source),
            Self::ImportHunspell { source, .. } => Some(source),
            Self::LoadArtifact { source, .. } => Some(source),
            Self::ProjectConfig { source, .. } => Some(source),
            Self::ApplyProjectConfig { source, .. } => Some(source),
            Self::DictionaryManifest(source) => Some(source),
            Self::FetchDictionary(source) => Some(source),
            Self::Telemetry(source) => source.source(),
            Self::InvalidDictionary(source) => Some(source),
            Self::InvalidUserWord(source) => Some(source),
        }
    }
}
