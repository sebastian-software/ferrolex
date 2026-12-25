//! Errors that the user sees.

use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;

use ferralk::WalkError;
use ferralk::ferralk_glob::PatternError;
use ferrolex_code::{AnalyzerConfigError, ProjectConfigError};
use ferrolex_compiler::{
    CompileError, FrequencyListError, LoadError, MAX_COMPILED_ARTIFACT_BYTES, ValidationError,
};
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
    ArtifactTooLarge {
        path: PathBuf,
        actual: u64,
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
    InvalidDictionary(ferrolex_core::WordListError),
    LoadArtifact {
        path: PathBuf,
        source: LoadError,
    },
    ValidateArtifact {
        path: PathBuf,
        source: ValidationError,
    },
    WriteUserDictionary {
        path: PathBuf,
        source: io::Error,
    },
    InvalidUserWord(ferrolex_core::WordListError),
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
    WriteOutput(io::Error),
}

impl CliError {
    pub(crate) const fn is_usage(&self) -> bool {
        matches!(self, Self::Usage(_))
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
            Self::ArtifactTooLarge { path, actual } => write!(
                formatter,
                "compiled artifact `{}` is {actual} bytes and exceeds the {} MiB runtime limit",
                path.display(),
                MAX_COMPILED_ARTIFACT_BYTES / (1024 * 1024)
            ),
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
            Self::ValidateArtifact { path, source } => {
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
            Self::FetchDictionary(source) => {
                write!(formatter, "could not fetch dictionary: {source}")
            }
            Self::WriteOutput(source) => {
                write!(formatter, "could not write the output: {source}")
            }
        }
    }
}

impl Error for CliError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Usage(_) | Self::ArtifactTooLarge { .. } => None,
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
            Self::ValidateArtifact { source, .. } => Some(source),
            Self::ProjectConfig { source, .. } => Some(source),
            Self::ApplyProjectConfig { source, .. } => Some(source),
            Self::DictionaryManifest(source) => Some(source),
            Self::FetchDictionary(source) => Some(source),
            Self::InvalidDictionary(source) | Self::InvalidUserWord(source) => Some(source),
        }
    }
}
