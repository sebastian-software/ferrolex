//! A catalog of reviewed dictionaries and a cache for their files.
//!
//! This crate contains no dictionaries and cannot download any. The catalog has the license,
//! the checksums, and the download addresses of every dictionary:
//!
//! ```
//! use ferrolex_dictionaries::find_locale;
//!
//! let polish = find_locale("pl_PL").expect("the catalog has a Polish dictionary");
//! assert!(polish.license_spdx_expression().contains("Apache-2.0"));
//! assert!(polish.archive().url().ends_with("/pl_PL.zip"));
//! ```
//!
//! A [`DictionaryCache`] finds dictionaries in a directory and stores them there. It only
//! accepts files that are the same as in the catalog:
//!
//! ```no_run
//! use ferrolex_dictionaries::{DictionaryCache, find_locale};
//!
//! let files = std::path::Path::new("unpacked");
//! let polish = find_locale("pl_PL").expect("the catalog has a Polish dictionary");
//! let cache = DictionaryCache::new(".ferrolex-dictionaries");
//! let installed = cache.store(
//!     polish,
//!     &std::fs::read(files.join(polish.aff_file_name()))?,
//!     &std::fs::read(files.join(polish.dic_file_name()))?,
//! )?;
//! println!("{}", installed.aff_path().display());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![forbid(unsafe_code)]

mod archives;
mod cache;
mod cache_file;
mod catalog;
mod sources;
#[cfg(test)]
mod tests;

pub use cache::{CacheError, DictionaryCache, InstalledDictionary, MAX_FILE_BYTES};
pub use catalog::{
    CATALOG, CatalogDictionary, DictionaryArchive, DictionarySource, LIBREOFFICE_REVISION,
    WORDS_RELEASE, find_locale,
};

// Keep the original public names available to existing consumers.
pub use catalog::{CATALOG as LIBREOFFICE_CATALOG, CatalogDictionary as LibreOfficeDictionary};
