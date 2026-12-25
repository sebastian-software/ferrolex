//! A deterministic, bounds-checked compiled dictionary format.
//!
//! This is a supporting storage and deployment crate, not a separate product
//! boundary.
//!
//! The format is designed to be suitable for a memory-mapped backing store:
//! all fields are little-endian integers, sections are offset-addressed and
//! eight-byte aligned, and lookup performs no allocation. The format holds exact
//! words with optional frequencies. Hunspell dictionaries are not compiled.
//!
//! ```
//! use ferrolex_compiler::{compile_words, CompiledDictionary};
//! use ferrolex_core::Dictionary;
//!
//! let bytes = compile_words(["ferrolex"])?;
//! let dictionary = CompiledDictionary::load(bytes)?;
//! assert!(dictionary.contains("ferrolex"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod compile;
mod dictionary;
mod error;
mod format;
#[cfg(test)]
mod tests;
mod word_list;

pub use compile::{compile_frequency_word_list, compile_words};
pub use dictionary::CompiledDictionary;
pub use error::{CompileError, FrequencyListError, LayoutError, LoadError, ValidationError};
pub use format::{
    CompiledArtifactMetadata, MAX_COMPILED_ARTIFACT_BYTES, inspect_compiled_artifact,
};
pub use word_list::{is_frequency_word_list, parse_frequency_word_list};
