//! Node.js binding for the focused ferrolex spell-checking API.
//!
//! A checker combines one word list or Hunspell dictionary with user words that
//! can change at any time.

// napi-rs generates Node-API registration glue with unsafe code. The
// handwritten adapter below remains safe Rust; core crates still forbid it.
#![allow(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ferrolex_core::{Checker, Completeness, Dictionary, Normalization, UserDictionary, WordList};
use ferrolex_dictionaries::{DictionaryInstaller, LIBREOFFICE_CATALOG, UreqFetcher, find_locale};
use ferrolex_hunspell::{HunspellDictionary, ImportOptions, SourceFile, import_with_options};
use ferrolex_suggest::{SuggestOptions, Suggester};
use napi::bindgen_prelude::AsyncTask;
use napi::{Env, Error, Result, Status, Task};
use napi_derive::napi;

/// Unicode normalization applied to word-list, query, and user-word input.
#[napi(string_enum = "camelCase")]
#[derive(Clone, Copy, Debug, Default)]
pub enum NormalizationMode {
    /// Compare UTF-8 strings exactly as supplied.
    #[default]
    Exact,
    /// Canonically normalize Unicode text according to NFC.
    Nfc,
    /// Compatibility-normalize Unicode text according to NFKC.
    Nfkc,
}

impl From<NormalizationMode> for Normalization {
    fn from(mode: NormalizationMode) -> Self {
        match mode {
            NormalizationMode::Exact => Self::Exact,
            NormalizationMode::Nfc => Self::Nfc,
            NormalizationMode::Nfkc => Self::Nfkc,
        }
    }
}

/// Options for creating a checker.
#[napi(object)]
#[derive(Clone, Default)]
pub struct CheckerOptions {
    /// Explicit Unicode normalization policy. Defaults to `exact`.
    pub normalization: Option<NormalizationMode>,
}

/// Options for loading Hunspell files.
#[napi(object)]
#[derive(Clone, Default)]
pub struct HunspellOptions {
    /// Explicit Unicode normalization policy. Defaults to `exact`.
    pub normalization: Option<NormalizationMode>,
    /// Whether to accept files with wrong rule counts or duplicate mappings.
    /// Defaults to `false`.
    pub tolerant: Option<bool>,
}

/// Limits for the search for suggestions.
#[napi(object)]
#[derive(Clone, Default)]
pub struct SuggestionOptions {
    /// Maximum number of returned suggestions. By default, all suggestions of a
    /// Hunspell dictionary are returned, and up to eight from word lists.
    pub max_results: Option<u32>,
    /// Time in milliseconds after which the search in a Hunspell dictionary stops
    /// and returns what it has found. Defaults to 250. `Infinity` turns the limit
    /// off.
    pub time_limit_ms: Option<f64>,
}

impl SuggestionOptions {
    fn resolve(&self) -> Result<SuggestOptions> {
        let defaults = SuggestOptions::default();
        let time_limit = match self.time_limit_ms {
            None => defaults.time_limit,
            Some(f64::INFINITY) => None,
            Some(milliseconds) => Some(
                Duration::try_from_secs_f64(milliseconds / 1000.0).map_err(|_| {
                    Error::new(
                        Status::InvalidArg,
                        "timeLimitMs has to be a positive number or Infinity",
                    )
                })?,
            ),
        };
        Ok(SuggestOptions {
            max_results: self.max_results.map(as_usize),
            time_limit,
        })
    }
}

/// Whether a search for suggestions considered everything.
#[napi(string_enum = "camelCase")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SuggestionCompleteness {
    /// The search came to its end.
    Complete,
    /// The search stopped at the time limit. There may be more or better
    /// suggestions.
    TimeLimitReached,
}

/// Suggestions for a misspelled word.
#[napi(object)]
pub struct SuggestionResult {
    /// The suggested words, the best one first.
    pub suggestions: Vec<String>,
    /// Whether the search considered everything.
    pub completeness: SuggestionCompleteness,
}

/// Spell checker backed by a word list or a Hunspell dictionary.
#[napi]
pub struct SpellChecker {
    /// The dictionary and the user dictionary.
    checker: Checker,
    normalization: Normalization,
    user_dictionary: Arc<UserDictionary>,
}

#[napi]
#[expect(
    clippy::needless_pass_by_value,
    reason = "napi-rs converts JavaScript strings and options into owned Rust values"
)]
impl SpellChecker {
    /// Creates a spell checker from UTF-8, newline-delimited word-list text.
    ///
    /// Blank lines and lines whose first non-whitespace character is `#` are
    /// ignored. Leading and trailing line whitespace is removed; internal
    /// whitespace and inline `#` characters remain part of a word.
    ///
    /// # Errors
    ///
    /// Throws an error when the words take up more than 4 GiB.
    #[napi(constructor)]
    pub fn new(words: String, options: Option<CheckerOptions>) -> Result<Self> {
        let normalization = resolve(options.and_then(|options| options.normalization));
        let words = WordList::from_text(normalization, &words).map_err(node_error)?;
        Ok(Self::with_dictionary(words, normalization))
    }

    /// Creates a checker from Hunspell files.
    ///
    /// # Errors
    ///
    /// Throws an error when a file cannot be read or is malformed.
    #[napi(factory)]
    pub fn from_hunspell(
        aff_path: String,
        dic_path: String,
        options: Option<HunspellOptions>,
    ) -> Result<Self> {
        let options = options.unwrap_or_default();
        let import_options = if options.tolerant.unwrap_or_default() {
            ImportOptions::tolerant()
        } else {
            ImportOptions::default()
        };
        let dictionary = load_hunspell(Path::new(&aff_path), Path::new(&dic_path), import_options)?;
        Ok(Self::with_dictionary(
            dictionary,
            resolve(options.normalization),
        ))
    }

    /// Installs and loads a digest-pinned catalog dictionary.
    ///
    /// Network, verification, and loading work runs outside the JavaScript event
    /// loop. The cache root is always selected by the caller.
    #[napi(ts_return_type = "Promise<SpellChecker>")]
    #[must_use]
    pub fn install(
        locale: String,
        cache_root: String,
        options: Option<CheckerOptions>,
    ) -> AsyncTask<InstallDictionary> {
        AsyncTask::new(InstallDictionary {
            locale,
            cache_root: PathBuf::from(cache_root),
            normalization: resolve(options.and_then(|options| options.normalization)),
        })
    }

    /// Returns whether this checker recognizes a word.
    #[napi]
    #[must_use]
    pub fn check(&self, word: String) -> bool {
        self.checker.contains(&self.normalization.normalize(&word))
    }

    /// Returns suggestions for a misspelled word.
    ///
    /// # Errors
    ///
    /// Throws an error when the time limit is negative or not a number.
    #[napi]
    pub fn suggest(
        &self,
        word: String,
        options: Option<SuggestionOptions>,
    ) -> Result<SuggestionResult> {
        let options = options.unwrap_or_default().resolve()?;
        let result =
            Suggester::new(&self.checker, options).suggest(&self.normalization.normalize(&word));
        Ok(SuggestionResult {
            suggestions: result.words,
            completeness: if result.completeness == Completeness::Complete {
                SuggestionCompleteness::Complete
            } else {
                SuggestionCompleteness::TimeLimitReached
            },
        })
    }

    /// Adds one word to the live user-dictionary overlay.
    ///
    /// Returns whether the word was newly added. Blank lines, comment entries,
    /// and entries containing line breaks are rejected with a JavaScript error.
    ///
    /// # Errors
    ///
    /// Returns an error when the word is empty, a comment entry, or cannot be
    /// represented by the overlay's line-oriented persistence format.
    #[napi]
    pub fn add_user_word(&self, word: String) -> Result<bool> {
        self.user_dictionary.insert(&word).map_err(node_error)
    }

    /// Removes one word from the live user-dictionary overlay.
    ///
    /// Returns whether the word was there.
    #[napi]
    #[must_use]
    pub fn remove_user_word(&self, word: String) -> bool {
        self.user_dictionary.remove(&word)
    }

    /// Returns the current user-dictionary words in deterministic order.
    #[napi]
    #[must_use]
    pub fn user_words(&self) -> Vec<String> {
        self.user_dictionary.snapshot()
    }
}

impl SpellChecker {
    fn with_dictionary(
        dictionary: impl Dictionary + 'static,
        normalization: Normalization,
    ) -> Self {
        let user_dictionary = Arc::new(UserDictionary::new(normalization));
        Self {
            checker: Checker::builder()
                .dictionary(dictionary)
                .shared_dictionary(Arc::clone(&user_dictionary) as Arc<dyn Dictionary>)
                .build(),
            normalization,
            user_dictionary,
        }
    }
}

/// Reviewed source metadata for one managed dictionary.
#[napi(object)]
pub struct CatalogDictionary {
    /// Locale identifier accepted by `SpellChecker.install`.
    pub locale: String,
    /// Pinned upstream revision.
    pub revision: String,
    /// Reviewed SPDX expression for the dictionary data.
    pub license: String,
    /// Immutable upstream license-notice URL.
    pub license_notice_url: String,
}

/// Returns the digest-pinned managed dictionary catalog.
#[napi]
#[must_use]
pub fn dictionary_catalog() -> Vec<CatalogDictionary> {
    LIBREOFFICE_CATALOG
        .into_iter()
        .map(|source| CatalogDictionary {
            locale: source.locale().to_owned(),
            revision: source.revision().to_owned(),
            license: source.license_spdx_expression().to_owned(),
            license_notice_url: source.license_notice_url(),
        })
        .collect()
}

/// Background work for a managed dictionary installation.
pub struct InstallDictionary {
    locale: String,
    cache_root: PathBuf,
    normalization: Normalization,
}

impl Task for InstallDictionary {
    type Output = SpellChecker;
    type JsValue = SpellChecker;

    fn compute(&mut self) -> Result<Self::Output> {
        let source = find_locale(&self.locale).ok_or_else(|| {
            node_error(format!(
                "unsupported managed dictionary locale `{}`",
                self.locale
            ))
        })?;
        let manifest = source.manifest().map_err(node_error)?;
        let installed = DictionaryInstaller::new(UreqFetcher)
            .install(&manifest, &self.cache_root)
            .map_err(node_error)?;
        let options = if source.requires_tolerant_import() {
            ImportOptions::tolerant()
        } else {
            ImportOptions::default()
        };
        let dictionary = load_hunspell(installed.aff_path(), installed.dic_path(), options)?;
        Ok(SpellChecker::with_dictionary(
            dictionary,
            self.normalization,
        ))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

fn resolve(normalization: Option<NormalizationMode>) -> Normalization {
    normalization.map_or(Normalization::Exact, Into::into)
}

fn as_usize(value: u32) -> usize {
    usize::try_from(value).expect("u32 fits usize on supported Node targets")
}

fn load_hunspell(
    aff_path: &Path,
    dic_path: &Path,
    options: ImportOptions,
) -> Result<HunspellDictionary> {
    let read = |path: &Path| {
        fs::read(path)
            .map_err(|error| node_error(format!("could not read {}: {error}", path.display())))
    };
    import_with_options(&read(aff_path)?, &read(dic_path)?, options).map_err(|error| {
        let path = match error.file() {
            SourceFile::Dictionary => dic_path,
            _ => aff_path,
        }
        .display();
        node_error(match error.line() {
            Some(line) => format!("{path}:{line}: {}", error.message()),
            None => format!("{path}: {}", error.message()),
        })
    })
}

fn node_error(error: impl std::fmt::Display) -> Error {
    Error::new(Status::GenericFailure, error.to_string())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{
        CheckerOptions, HunspellOptions, NormalizationMode, SpellChecker, SuggestionCompleteness,
        SuggestionOptions, dictionary_catalog,
    };

    static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

    fn checker(words: &str, options: Option<CheckerOptions>) -> SpellChecker {
        SpellChecker::new(words.to_owned(), options).expect("the list is small")
    }

    #[test]
    fn exposes_word_list_checking_and_suggestions() {
        let checker = checker("ferrolex\nFerris", None);

        assert!(checker.check("ferrolex".to_owned()));
        assert!(!checker.check("ferolex".to_owned()));
        let result = checker
            .suggest("ferolex".to_owned(), None)
            .expect("the defaults are valid");
        assert_eq!(result.suggestions, ["ferrolex"]);
        assert_eq!(result.completeness, SuggestionCompleteness::Complete);
    }

    #[test]
    fn normalization_and_user_words_are_explicit() {
        let exact = checker("café\n", None);
        assert!(!exact.check("cafe\u{301}".to_owned()));

        let checker = checker(
            "café\n",
            Some(CheckerOptions {
                normalization: Some(NormalizationMode::Nfc),
            }),
        );
        assert!(checker.check("cafe\u{301}".to_owned()));
        assert!(!checker.check("projectword".to_owned()));
        assert!(
            checker
                .add_user_word("projectword".to_owned())
                .expect("word is valid")
        );
        assert!(checker.check("projectword".to_owned()));
        assert_eq!(checker.user_words(), ["projectword"]);
        assert!(checker.remove_user_word("projectword".to_owned()));
        assert!(!checker.remove_user_word("#comment".to_owned()));
        assert!(!checker.check("projectword".to_owned()));
    }

    /// Hunspell files that are removed at the end of the test.
    struct Files {
        directory: PathBuf,
    }

    impl Files {
        fn new(affix: &str, dictionary: &str) -> Self {
            let directory = std::env::temp_dir().join(format!(
                "ferrolex-node-hunspell-{}-{}",
                std::process::id(),
                NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&directory).expect("fixture directory is created");
            fs::write(directory.join("test.aff"), affix).expect("affix fixture is written");
            fs::write(directory.join("test.dic"), dictionary)
                .expect("dictionary fixture is written");
            Self { directory }
        }

        fn load(&self, options: Option<HunspellOptions>) -> napi::Result<SpellChecker> {
            let path = |name| self.directory.join(name).to_string_lossy().into_owned();
            SpellChecker::from_hunspell(path("test.aff"), path("test.dic"), options)
        }
    }

    impl Drop for Files {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.directory);
        }
    }

    #[test]
    fn suggestion_limits_are_validated() {
        let checker = checker("ferrolex\nferrolax", None);
        let suggest = |max_results, time_limit_ms| {
            let options = SuggestionOptions {
                max_results,
                time_limit_ms,
            };
            checker.suggest("ferolex".to_owned(), Some(options))
        };

        let result = suggest(Some(1), Some(f64::INFINITY)).expect("the options are valid");
        assert_eq!(result.suggestions, ["ferrolex"]);
        assert!(suggest(None, Some(0.5)).is_ok());
        assert!(suggest(None, Some(-1.0)).is_err());
        assert!(suggest(None, Some(f64::NAN)).is_err());
    }

    #[test]
    fn hunspell_files_provide_recognition_and_suggestions() {
        let files = Files::new(
            "SET UTF-8\nREP 1\nREP recieve receive\nSFX S Y 1\nSFX S 0 s .\n",
            "2\nreceive/S\nferrolex\n",
        );
        let checker = files.load(None).expect("the files are valid");

        assert!(checker.check("receives".to_owned()));
        let suggest = |word: &str| {
            checker
                .suggest(word.to_owned(), None)
                .expect("the defaults are valid")
                .suggestions
        };
        assert_eq!(suggest("recieve")[0], "receive");
        checker
            .add_user_word("projectword".to_owned())
            .expect("the word is valid");
        assert_eq!(suggest("projectwrod")[0], "projectword");
    }

    #[test]
    fn malformed_hunspell_files_are_reported_with_their_position() {
        let files = Files::new("SET UTF-8\nREP 1\nREP a b\nREP c d\n", "1\nferrolex\n");

        let error = files.load(None).err().expect("the count is wrong");
        assert!(error.reason.contains("test.aff:4: "), "{}", error.reason);
        let tolerant = HunspellOptions {
            tolerant: Some(true),
            ..HunspellOptions::default()
        };
        assert!(files.load(Some(tolerant)).is_ok());
    }

    #[test]
    fn the_catalog_lists_dictionaries() {
        assert!(
            dictionary_catalog()
                .iter()
                .any(|entry| entry.locale == "en_US")
        );
    }
}
