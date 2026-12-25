//! Errors of the importer.

use std::fmt;

/// The file an [`ImportError`] refers to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum SourceFile {
    /// The affix file (`.aff`).
    Affix,
    /// The dictionary file (`.dic`).
    Dictionary,
}

/// The reason why a Hunspell dictionary could not be loaded.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImportError {
    file: SourceFile,
    line: Option<usize>,
    message: String,
}

impl ImportError {
    pub(crate) fn new(file: SourceFile, line: Option<usize>, message: impl Into<String>) -> Self {
        Self {
            file,
            line,
            message: message.into(),
        }
    }

    /// The file that contains the problem.
    #[must_use]
    pub const fn file(&self) -> SourceFile {
        self.file
    }

    /// The one-based line, if it is known.
    #[must_use]
    pub const fn line(&self) -> Option<usize> {
        self.line
    }

    /// The description without the position.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = match self.file {
            SourceFile::Affix => "affix file",
            SourceFile::Dictionary => "dictionary file",
        };
        match self.line {
            Some(line) => write!(formatter, "{file}, line {line}: {}", self.message),
            None => write!(formatter, "{file}: {}", self.message),
        }
    }
}

impl std::error::Error for ImportError {}
