//! Spell checking with Hunspell dictionaries and word lists.
//!
//! [`import`] loads a Hunspell dictionary:
//!
//! ```
//! use ferrolex::import;
//!
//! let dictionary = import(b"SET UTF-8\n", b"1\nferrolex\n")?;
//! assert!(dictionary.contains("ferrolex"));
//! assert_eq!(dictionary.suggest("ferolex").words, ["ferrolex"]);
//! # Ok::<(), ferrolex::ImportError>(())
//! ```
//!
//! A [`Checker`] combines several dictionaries, and a [`Suggester`] finds
//! suggestions in all of them:
//!
//! ```
//! use ferrolex::{Checker, SuggestOptions, Suggester, WordList, import};
//!
//! let checker = Checker::builder()
//!     .dictionary(import(b"SET UTF-8\n", b"1\nword\n")?)
//!     .dictionary(WordList::new(["ferrolex"])?)
//!     .build();
//! let suggester = Suggester::new(&checker, SuggestOptions::default());
//! assert_eq!(suggester.suggest("wrod").words, ["word"]);
//! assert_eq!(suggester.suggest("ferolex").words, ["ferrolex"]);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! The crate contains no dictionaries. The module [`dictionaries`] knows where to get
//! reviewed ones.
//!
//! ferrolex consists of several crates. This one has everything that most programs need from
//! them. Source code is checked by
//! [`ferrolex-code`](https://docs.rs/ferrolex-code), other text by
//! [`ferrolex-text`](https://docs.rs/ferrolex-text), and
//! [`ferrolex-compiler`](https://docs.rs/ferrolex-compiler) turns large word lists into files
//! that load faster.

#![forbid(unsafe_code)]

/// The catalog of reviewed dictionaries and a cache for their files.
pub use ferrolex_dictionaries as dictionaries;

pub use ferrolex_core::{
    Candidate, CandidateSource, Checker, CheckerBuilder, Completeness,
    DEFAULT_SUGGESTION_TIME_LIMIT, Dictionary, Normalization, SuggestionSource, Suggestions,
    UserDictionary, UserDictionaryError, UserWordError, WordList, WordListError,
    contains_normalized,
};
pub use ferrolex_hunspell::{
    AcceptedPiece, AffixKind, AppliedAffix, Derivation, Explanation, HunspellDictionary,
    ImportError, ImportOptions, Rejection, SourceFile, import, import_with_options,
};
pub use ferrolex_suggest::{LearnedRanker, SuggestOptions, Suggester};

use dictionaries::CatalogDictionary;

/// Returns the options that are needed to load a dictionary from the catalog.
///
/// They are the default options unless the dictionary's files are slightly
/// malformed.
#[must_use]
pub fn catalog_import_options(dictionary: CatalogDictionary) -> ImportOptions {
    if dictionary.requires_tolerant_import() {
        ImportOptions::tolerant()
    } else {
        ImportOptions::default()
    }
}
