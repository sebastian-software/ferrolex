//! Core dictionary interfaces for ferrolex.
//!
//! This crate deliberately has no dependency on any dictionary file format.
//! Importers and compiled dictionary loaders implement [`Dictionary`] at their
//! respective boundaries.
//!
//! ```
//! use ferrolex_core::{Dictionary, WordList};
//!
//! let dictionary = WordList::new(["word"])?;
//! assert!(dictionary.contains("word"));
//! # Ok::<(), ferrolex_core::WordListError>(())
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod candidate_index;
mod candidate_source;
mod composition;
mod lexicon;
mod overlay;
mod suggestion;

pub use candidate_index::CandidateIndex;
pub use candidate_source::CandidateSource;
pub use composition::{Checker, CheckerBuilder};
pub use lexicon::{Dictionary, Normalization, WordList, WordListError, contains_normalized};
pub use overlay::{UserDictionary, UserDictionaryError, UserWordError};
pub use suggestion::{Completeness, DEFAULT_SUGGESTION_TIME_LIMIT, SuggestionSource, Suggestions};
