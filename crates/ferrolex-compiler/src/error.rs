//! Errors for word lists and their compiled form.

use std::error::Error;
use std::fmt;

use crate::MAX_COMPILED_ARTIFACT_BYTES;

/// Reports a failure while compiling a textual word collection.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum CompileError {
    /// A supplied entry was empty.
    EmptyWord {
        /// One-based position in the supplied input.
        position: usize,
    },
    /// The output would have more than [`MAX_COMPILED_ARTIFACT_BYTES`].
    DictionaryTooLarge,
}

/// A malformed line in the tab-separated frequency word-list format.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum FrequencyListError {
    /// A non-comment row was not exactly `word<TAB>unsigned-frequency`.
    InvalidEntry {
        /// One-based line number of the malformed row.
        line: usize,
    },
    /// The frequency field was not an unsigned decimal integer.
    InvalidFrequency {
        /// One-based line number of the malformed row.
        line: usize,
    },
    /// The parsed entries cannot fit into the native artifact.
    Compile(CompileError),
}

impl fmt::Display for FrequencyListError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEntry { line } => write!(
                formatter,
                "frequency word list line {line} must be `word<TAB>unsigned-frequency`"
            ),
            Self::InvalidFrequency { line } => {
                write!(
                    formatter,
                    "frequency word list line {line} has an invalid frequency"
                )
            }
            Self::Compile(source) => source.fmt(formatter),
        }
    }
}

impl Error for FrequencyListError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            // The message is already the one of this error.
            Self::Compile(error) => error.source(),
            Self::InvalidEntry { .. } | Self::InvalidFrequency { .. } => None,
        }
    }
}

impl fmt::Display for CompileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyWord { position } => write!(formatter, "word {position} is empty"),
            Self::DictionaryTooLarge => write!(
                formatter,
                "the compiled dictionary would exceed the {} MiB runtime limit",
                MAX_COMPILED_ARTIFACT_BYTES / (1024 * 1024)
            ),
        }
    }
}

impl Error for CompileError {}

/// Reports an invalid fixed header or failed fast integrity check.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum LoadError {
    /// The supplied artifact exceeds the runtime's fixed allocation limit.
    ArtifactTooLarge {
        /// Actual backing byte length.
        actual: usize,
    },
    /// The input does not contain the fixed header.
    TruncatedHeader {
        /// Actual byte length of the input.
        actual: usize,
    },
    /// The fixed magic marker does not identify a ferrolex dictionary.
    InvalidMagic,
    /// The file uses a format version this library does not support.
    UnsupportedVersion {
        /// Version declared in the input.
        found: u16,
    },
    /// The declared header size is not the fixed size of this version.
    InvalidHeaderSize {
        /// Header size declared in the input.
        found: u16,
    },
    /// Reserved header feature bits are not supported by this reader.
    UnsupportedFeatures {
        /// Feature bit set declared in the input.
        found: u32,
    },
    /// The header's file length does not match the backing bytes.
    FileLengthMismatch {
        /// Length declared in the input header.
        declared: u64,
        /// Actual backing byte length.
        actual: usize,
    },
    /// A section offset or length cannot be safely used for lookup.
    InvalidLayout {
        /// Layout invariant that failed.
        reason: LayoutError,
    },
    /// The fixed checksum does not match the backing bytes.
    ChecksumMismatch {
        /// Checksum declared in the header.
        declared: u64,
        /// Checksum calculated from the backing bytes.
        actual: u64,
    },
}

impl fmt::Display for LoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ArtifactTooLarge { actual } => write!(
                formatter,
                "compiled dictionary is {actual} bytes and exceeds the {} MiB runtime limit",
                MAX_COMPILED_ARTIFACT_BYTES / (1024 * 1024)
            ),
            Self::TruncatedHeader { actual } => {
                write!(
                    formatter,
                    "compiled dictionary header is truncated ({actual} bytes)"
                )
            }
            Self::InvalidMagic => write!(formatter, "compiled dictionary magic is invalid"),
            Self::UnsupportedVersion { found } => {
                write!(
                    formatter,
                    "compiled dictionary version {found} is unsupported"
                )
            }
            Self::InvalidHeaderSize { found } => {
                write!(
                    formatter,
                    "compiled dictionary header size {found} is invalid"
                )
            }
            Self::UnsupportedFeatures { found } => {
                write!(
                    formatter,
                    "compiled dictionary uses unsupported feature bits {found:#x}"
                )
            }
            Self::FileLengthMismatch { declared, actual } => write!(
                formatter,
                "compiled dictionary declares {declared} bytes but has {actual} bytes"
            ),
            Self::InvalidLayout { reason } => {
                write!(formatter, "compiled dictionary layout is invalid: {reason}")
            }
            Self::ChecksumMismatch { declared, actual } => write!(
                formatter,
                "compiled dictionary checksum {declared:#x} does not match {actual:#x}"
            ),
        }
    }
}

impl Error for LoadError {}

/// Describes a failed cheap layout invariant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum LayoutError {
    /// A section is not eight-byte aligned.
    UnalignedSection,
    /// The index cannot contain the declared number of fixed-size entries.
    IndexOutsideFile,
    /// The data section is not wholly inside the backing bytes.
    DataOutsideFile,
    /// A section offset does not fit in the process address space.
    OffsetDoesNotFit,
}

impl fmt::Display for LayoutError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::UnalignedSection => "a section is not 8-byte aligned",
            Self::IndexOutsideFile => "the index is outside the file",
            Self::DataOutsideFile => "the data section is outside the file",
            Self::OffsetDoesNotFit => "an offset does not fit this platform",
        })
    }
}

/// Reports corruption found by complete structural validation.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ValidationError {
    /// A fixed-size index entry could not be read from the declared index.
    TruncatedIndex {
        /// Zero-based index entry number.
        entry: usize,
    },
    /// An index entry points outside the declared data section.
    WordOutsideData {
        /// Zero-based index entry number.
        entry: usize,
    },
    /// An indexed word is empty.
    EmptyWord {
        /// Zero-based index entry number.
        entry: usize,
    },
    /// An indexed word does not contain UTF-8.
    InvalidUtf8 {
        /// Zero-based index entry number.
        entry: usize,
    },
    /// Indexed words are not strictly sorted in UTF-8 byte order.
    UnsortedWords {
        /// Zero-based index entry number that is not greater than its predecessor.
        entry: usize,
    },
    /// The file has bytes that belong to no section.
    UnexpectedBytes {
        /// Where they start in the file.
        offset: usize,
    },
}

impl fmt::Display for ValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TruncatedIndex { entry } => write!(formatter, "index entry {entry} is truncated"),
            Self::WordOutsideData { entry } => write!(formatter, "word {entry} lies outside data"),
            Self::EmptyWord { entry } => write!(formatter, "word {entry} is empty"),
            Self::InvalidUtf8 { entry } => write!(formatter, "word {entry} is not valid UTF-8"),
            Self::UnsortedWords { entry } => {
                write!(formatter, "word {entry} is not strictly sorted")
            }
            Self::UnexpectedBytes { offset } => {
                write!(
                    formatter,
                    "the file has unexpected bytes at offset {offset}"
                )
            }
        }
    }
}

impl Error for ValidationError {}
