//! Node.js binding for the focused ferrolex spell-checking API.
//!
//! A checker combines one word list or Hunspell dictionary with user words that
//! can change at any time.

#![allow(
    unsafe_code,
    reason = "napi-rs generates the registration with unsafe code; the code below is safe"
)]

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use ferrolex_core::{Checker, Completeness, Dictionary, Normalization, UserDictionary, WordList};
use ferrolex_hunspell::{HunspellDictionary, ImportOptions, SourceFile, import_with_options};
use ferrolex_suggest::{SuggestOptions, Suggester};
use napi::{Error, Result, Status};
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
#[derive(Clone, Debug, Default)]
pub struct CheckerOptions {
    /// Explicit Unicode normalization policy. Defaults to `exact`.
    pub normalization: Option<NormalizationMode>,
}

/// Options for loading Hunspell files.
#[napi(object)]
#[derive(Clone, Debug, Default)]
pub struct HunspellOptions {
    /// Explicit Unicode normalization policy. Defaults to `exact`.
    pub normalization: Option<NormalizationMode>,
    /// Whether to accept files with wrong rule counts or duplicate mappings.
    /// Defaults to `false`.
    pub tolerant: Option<bool>,
}

/// Limits for the search for suggestions.
#[napi(object)]
#[derive(Clone, Debug, Default)]
pub struct SuggestionOptions {
    /// Maximum number of returned suggestions. By default, all suggestions of a
    /// Hunspell dictionary are returned, and up to eight from word lists.
    pub max_results: Option<u32>,
    /// Time in milliseconds after which the search in a Hunspell dictionary stops
    /// and returns what it has found. Defaults to 250. `Infinity` turns the limit
    /// off.
    pub time_limit_ms: Option<f64>,
    /// Immediately preceding word in the same sentence, if available.
    pub previous_word: Option<String>,
    /// Immediately following word in the same sentence, if available.
    pub next_word: Option<String>,
}

impl SuggestionOptions {
    fn resolve(&self) -> Result<SuggestOptions> {
        let options = SuggestOptions::default().with_max_results(self.max_results.map(as_usize));
        Ok(match self.time_limit_ms {
            None => options,
            Some(f64::INFINITY) => options.with_time_limit(None),
            Some(milliseconds) => options.with_time_limit(
                Duration::try_from_secs_f64(milliseconds / 1000.0).map_err(|_| {
                    Error::new(
                        Status::InvalidArg,
                        "timeLimitMs has to be a positive number or Infinity",
                    )
                })?,
            ),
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
#[derive(Debug)]
pub struct SuggestionResult {
    /// The suggested words, the best one first.
    pub suggestions: Vec<String>,
    /// Whether the search considered everything.
    pub completeness: SuggestionCompleteness,
}

/// Spell checker backed by a word list or a Hunspell dictionary.
#[napi]
#[derive(Debug)]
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
        let options = options.unwrap_or_default();
        let previous = options
            .previous_word
            .as_deref()
            .map(|w| self.normalization.normalize(w));
        let next = options
            .next_word
            .as_deref()
            .map(|w| self.normalization.normalize(w));
        let result = Suggester::new(&self.checker, options.resolve()?).suggest_with_context(
            &self.normalization.normalize(&word),
            previous.as_deref(),
            next.as_deref(),
        );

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
                .dictionary(Arc::clone(&user_dictionary))
                .build(),
            normalization,
            user_dictionary,
        }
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
    let aff = read(aff_path)?;
    let dic = read(dic_path)?;
    import_with_options(&aff, &dic, options)
        .map(|dictionary| dictionary.with_bundle(aff_path, &aff, &dic))
        .map_err(|error| {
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
        SuggestionOptions,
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
                ..SuggestionOptions::default()
            };
            checker.suggest("ferolex".to_owned(), Some(options))
        };

        let result = suggest(Some(1), Some(f64::INFINITY)).expect("the options are valid");
        assert_eq!(result.suggestions, ["ferrolex"]);
        suggest(None, Some(0.5)).unwrap();
        suggest(None, Some(-1.0)).expect_err("a limit is not negative");
        suggest(None, Some(f64::NAN)).expect_err("a limit is a number");
    }

    #[test]
    fn ranking_data_is_discovered_next_to_the_affix_file() {
        let files = Files::new("SET UTF-8\n", "2\ncat\ncut\n");
        let path = |name| files.directory.join(name).to_string_lossy().into_owned();
        fs::rename(path("test.aff"), path("en_US.aff")).unwrap();
        fs::rename(path("test.dic"), path("en_US.dic")).unwrap();
        fs::write(
            path("en.freq.tsv"),
            "# ferrolex-frequency-v1 en\ncut\t100\n",
        )
        .unwrap();
        fs::write(
            path("en.errors.tsv"),
            "ferrolex-errors-v1\ten\n0\t1\t0\t0\t0\t0\t0\t0\t0\t0",
        )
        .unwrap();
        let checker =
            SpellChecker::from_hunspell(path("en_US.aff"), path("en_US.dic"), None).unwrap();
        assert_eq!(
            checker.suggest("cet".to_owned(), None).unwrap().suggestions,
            ["cut", "cat"]
        );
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

        let error = files.load(None).expect_err("the count is wrong");
        assert!(error.reason.contains("test.aff:4: "), "{}", error.reason);
        let tolerant = HunspellOptions {
            tolerant: Some(true),
            ..HunspellOptions::default()
        };
        files.load(Some(tolerant)).unwrap();
    }
}
