//! Spell checking with Hunspell dictionaries.
//!
//! The engine is a port of the Hunspell implementation in [Apache Lucene]. It reads
//! an affix file (`.aff`) and a dictionary file (`.dic`), checks words, and suggests
//! corrections. Use `HunspellDictionary::with_extended_suggestions(false)` for Lucene's order.
//!
//! ```
//! let dictionary = ferrolex_hunspell::import(
//!     b"SET UTF-8\nTRY esianrtolcdugmphbyfvkwz\nSFX S Y 1\nSFX S 0 s .\n",
//!     b"1\nword/S\n",
//! )?;
//! assert!(dictionary.contains("words"));
//! assert!(!dictionary.contains("wrods"));
//! assert_eq!(dictionary.suggest("wrods").words, ["words"]);
//! # Ok::<(), ferrolex_hunspell::ImportError>(())
//! ```
//!
//! [Apache Lucene]: https://lucene.apache.org/

#![forbid(unsafe_code)]

use std::fmt;
use std::time::Duration;

use ferrolex_core::{
    Completeness, DEFAULT_SUGGESTION_TIME_LIMIT, Dictionary as CoreDictionary, SuggestionSource,
    Suggestions,
};

mod affix_condition;
mod affix_trie;
mod char_data;
mod char_set;
mod chars;
mod charset_data;
mod check_compound_pattern;
mod compound_rule;
mod conv_table;
mod decoding;
mod dictionary;
mod directives;
mod edit_filter;
mod error;
mod explanation;
mod flag_enumerator;
mod flags;
mod fragment_checker;
mod generating_suggester;
mod hash_filter;
mod hunspell;
mod loading;
#[cfg(test)]
mod lucene_tests;
mod modifying_suggester;
#[cfg(test)]
mod ngram_fragment_checker;
#[cfg(test)]
mod parallel;
#[cfg(test)]
mod parity;
mod part_roots;
mod pattern;
mod priority_queue;
#[cfg(test)]
mod random_tests;
mod ranking;
mod rep_entry;
mod root_filter;
mod stemmer;
mod suggester;
mod suggestible_entry_cache;
mod suggestion;
mod timeout;
mod trigram_scorer;
mod word_beginnings;
mod word_case;
mod word_context;
mod word_endings;
#[cfg(test)]
mod word_form_generator;
mod word_storage;

pub use affix_condition::AffixKind;
pub use error::{ImportError, SourceFile};
pub use explanation::{AcceptedPiece, AppliedAffix, Derivation, Explanation, Rejection};
pub use loading::ImportOptions;

use chars::{to_chars, with_chars};
use dictionary::Dictionary;
use hunspell::Hunspell;
use stemmer::Stemmer;
use suggester::{Suggester, SuggesterCache};

/// How many characters longer a word can become when a part of it is replaced. Real
/// dictionaries replace characters by a few others. Without a limit, a hostile
/// dictionary could fill the memory, because words are replaced again and again.
const MAX_GROWTH: usize = 256;

/// Loads a Hunspell dictionary from the contents of its affix file and its
/// dictionary file.
///
/// The files are in the encoding that the affix file declares with `SET`. Unknown
/// directives are ignored.
///
/// # Errors
///
/// Returns an error if a file is malformed. Some dictionaries are only slightly
/// wrong. They can be loaded with [`import_with_options`].
pub fn import(affix: &[u8], dictionary: &[u8]) -> Result<HunspellDictionary, ImportError> {
    import_with_options(affix, dictionary, ImportOptions::default())
}

/// Loads a Hunspell dictionary like [`import`], but with other than the default
/// options.
///
/// # Errors
///
/// Returns an error if a file is malformed in a way that the options do not
/// tolerate.
pub fn import_with_options(
    affix: &[u8],
    dictionary: &[u8],
    options: ImportOptions,
) -> Result<HunspellDictionary, ImportError> {
    Ok(HunspellDictionary {
        dictionary: loading::load(affix, &[dictionary], options)?,
        suggester_cache: SuggesterCache::default(),
        extended_suggestions: true,
        ranking: None,
    })
}

/// A loaded Hunspell dictionary.
pub struct HunspellDictionary {
    dictionary: Dictionary,
    suggester_cache: SuggesterCache,
    extended_suggestions: bool,
    ranking: Option<Box<ranking::Ranking>>,
}

impl HunspellDictionary {
    /// Continues after a successful `REP` replacement. Usually gives lower priority to
    /// compound-only candidates and, for title-case input, lowercase candidates.
    /// Within each group, favors
    /// adjacent swaps, doubled-letter edits, and original-case dictionary replacements.
    ///
    /// Enabled by default. Pass `false` for Lucene's search and suggestion order.
    /// Extended searches share the same time limit and can take longer.
    #[must_use]
    pub fn with_extended_suggestions(mut self, enabled: bool) -> Self {
        self.extended_suggestions = enabled;
        self
    }

    /// Returns whether the word's spelling is correct.
    #[must_use]
    pub fn contains(&self, word: &str) -> bool {
        // There is no time limit, so the check cannot be stopped.
        with_chars(word, |word| {
            Hunspell::new(&self.dictionary).spell(word) == Ok(true)
        })
    }

    /// Finds corrections for a misspelled word within
    /// [`DEFAULT_SUGGESTION_TIME_LIMIT`].
    #[must_use]
    pub fn suggest(&self, word: &str) -> Suggestions {
        self.suggest_within(word, Some(DEFAULT_SUGGESTION_TIME_LIMIT))
    }

    /// Finds corrections for a misspelled word.
    ///
    /// The search stops after the time limit, if there is one, and returns what it
    /// has found so far. Without a limit, a few words can take seconds.
    ///
    /// Without ranking data, the first search and the one after 32 others take longer,
    /// because they collect data about the dictionary that speeds up all later ones.
    #[must_use]
    pub fn suggest_within(&self, word: &str, time_limit: Option<Duration>) -> Suggestions {
        self.suggest_with_context(word, None, None, time_limit)
    }

    /// Ranks suggestions using adjacent words when the bundle has matching
    /// pair counts. Pass `None` at sentence boundaries.
    ///
    /// Ranked dictionaries can retain up to 1,024 misspellings and their
    /// candidates in memory until eviction or drop. Each call ranks them
    /// with the current neighbors, which the cache does not retain.
    #[must_use]
    pub fn suggest_with_context(
        &self,
        word: &str,
        previous: Option<&str>,
        next: Option<&str>,
        time_limit: Option<Duration>,
    ) -> Suggestions {
        let started = std::time::Instant::now();
        if self.extended_suggestions
            && let Some(ranking) = &self.ranking
            && time_limit.is_none_or(|limit| started.elapsed() < limit)
            && let Some(words) = ranking.cached(word, (previous, next))
        {
            let completeness = if time_limit.is_some_and(|limit| started.elapsed() >= limit) {
                Completeness::TimeLimitReached
            } else {
                Completeness::Complete
            };
            return Suggestions::new(words, completeness);
        }
        self.suggester_cache.note_search(&self.dictionary);
        let mut suggester = Suggester::new(&self.dictionary).with_cache(&self.suggester_cache);
        if self.extended_suggestions {
            suggester = suggester.proceeding_past_rep();
        }
        let mut output = suggester.suggest(&to_chars(word), time_limit);
        if self.extended_suggestions
            && !output.is_stopped
            && let Some(ranking) = &self.ranking
        {
            output.is_stopped = !ranking.apply(
                self,
                word,
                &mut output.words,
                started,
                time_limit,
                (previous, next),
            );
        }
        let completeness = if output.is_stopped {
            Completeness::TimeLimitReached
        } else {
            Completeness::Complete
        };
        Suggestions::new(output.words, completeness)
    }

    /// Explains why the dictionary accepts or rejects a word.
    #[must_use]
    pub fn explain(&self, word: &str) -> Explanation {
        explanation::explain(&self.dictionary, &to_chars(word))
    }

    /// The dictionary entries that a word can be derived from, without duplicates.
    ///
    /// Compounds have no stems.
    #[must_use]
    pub fn stems(&self, word: &str) -> Vec<String> {
        let mut stems = Vec::new();
        for stem in Stemmer::new(&self.dictionary).stem(&to_chars(word)) {
            let stem = stem.into_iter().collect();
            if !stems.contains(&stem) {
                stems.push(stem);
            }
        }
        stems
    }

    /// The characters that are part of words in addition to letters, as declared
    /// with `WORDCHARS`.
    #[must_use]
    pub fn word_characters(&self) -> &str {
        &self.dictionary.directives.word_chars
    }
}

impl fmt::Debug for HunspellDictionary {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HunspellDictionary")
            .field("language", &self.dictionary.directives.language)
            .finish_non_exhaustive()
    }
}

impl CoreDictionary for HunspellDictionary {
    fn contains(&self, word: &str) -> bool {
        self.contains(word)
    }

    fn revision(&self) -> Option<u64> {
        Some(0)
    }

    fn as_suggestion_source(&self) -> Option<&dyn SuggestionSource> {
        Some(self)
    }
}

impl SuggestionSource for HunspellDictionary {
    fn uses_context(&self) -> bool {
        self.extended_suggestions
            && self
                .ranking
                .as_ref()
                .is_some_and(|ranking| ranking.uses_context())
    }

    fn suggest_within(&self, word: &str, time_limit: Option<Duration>) -> Suggestions {
        self.suggest_within(word, time_limit)
    }

    fn suggest_with_context(
        &self,
        word: &str,
        previous: Option<&str>,
        next: Option<&str>,
        time_limit: Option<Duration>,
    ) -> Suggestions {
        self.suggest_with_context(word, previous, next, time_limit)
    }
}
