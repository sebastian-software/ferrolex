//! Public umbrella crate for ferrolex.
//!
//! The workspace keeps focused crates for import, compilation, suggestions,
//! and integration adapters. This package is the one-product release boundary
//! and exposes the supported product crates through one version-locked API.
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

#![forbid(unsafe_code)]

pub use ferrolex_core::*;

/// Verified dictionary catalogs and caller-controlled installers.
pub use ferrolex_dictionaries as dictionaries;
/// Spell checking with Hunspell dictionaries.
pub use ferrolex_hunspell as hunspell;
/// Suggestions from word lists and combined dictionaries.
pub use ferrolex_suggest as suggest;

pub use ferrolex_dictionaries::{
    DictionaryArchive, DictionaryInstaller, DictionarySource, FetchError, Fetcher,
    InstalledDictionary, LIBREOFFICE_CATALOG, LIBREOFFICE_REVISION, LibreOfficeDictionary,
    ManifestError, UreqFetcher, VerifiedDictionary, VerifiedFile, find_locale,
};
pub use ferrolex_hunspell::{
    AcceptedPiece, AffixKind, AppliedAffix, Derivation, Explanation, HunspellDictionary,
    ImportError, ImportOptions, Rejection, SourceFile, import, import_with_options,
};
pub use ferrolex_suggest::{SuggestOptions, Suggester};

/// Returns the options that are needed to load a dictionary from the catalog.
///
/// They are the default options unless the dictionary's files are slightly
/// malformed.
#[must_use]
pub fn catalog_import_options(dictionary: LibreOfficeDictionary) -> ImportOptions {
    if dictionary.requires_tolerant_import() {
        ImportOptions::tolerant()
    } else {
        ImportOptions::default()
    }
}
