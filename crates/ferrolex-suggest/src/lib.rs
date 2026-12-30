//! Spelling suggestions from every kind of ferrolex dictionary.
//!
//! Dictionaries with rules of their own, such as Hunspell dictionaries, find
//! suggestions themselves. For word lists and user dictionaries, this crate looks
//! for similar words. If there are both, it combines the results.
//!
//! ```
//! use ferrolex_core::WordList;
//! use ferrolex_suggest::{SuggestOptions, Suggester};
//!
//! let dictionary = WordList::new(["ferrolex"])?;
//! let suggester = Suggester::new(&dictionary, SuggestOptions::default());
//! assert_eq!(suggester.suggest("ferolex").words, ["ferrolex"]);
//! # Ok::<(), ferrolex_core::WordListError>(())
//! ```

#![forbid(unsafe_code)]

pub mod error_model;
mod form_index;
pub use form_index::FormIndex;
mod learned;
pub use learned::LearnedRanker;

mod similar_words;

use std::collections::HashSet;
use std::time::Duration;

use ferrolex_core::{DEFAULT_SUGGESTION_TIME_LIMIT, Dictionary, Suggestions};

use similar_words::{SimilarWord, similar_words};

/// The number of suggestions from word lists when the caller sets no maximum.
const DEFAULT_SIMILAR_WORDS: usize = 8;

/// How many suggestions to look for and for how long.
///
/// ```
/// use std::time::Duration;
///
/// use ferrolex_suggest::SuggestOptions;
///
/// let options = SuggestOptions::default()
///     .with_max_results(3)
///     .with_time_limit(Duration::from_secs(1));
/// assert_eq!(options.max_results, Some(3));
/// assert_eq!(options.with_time_limit(None).time_limit, None);
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct SuggestOptions {
    /// The maximum number of suggestions.
    ///
    /// Without a maximum, all suggestions of Hunspell dictionaries are returned, and
    /// up to eight words from word lists.
    pub max_results: Option<usize>,
    /// The time after which the search in Hunspell dictionaries stops. It then
    /// returns what it has found so far. Without a limit, a few words can take
    /// seconds.
    ///
    /// Word lists are always searched completely.
    pub time_limit: Option<Duration>,
}

impl Default for SuggestOptions {
    fn default() -> Self {
        Self {
            max_results: None,
            time_limit: Some(DEFAULT_SUGGESTION_TIME_LIMIT),
        }
    }
}

impl SuggestOptions {
    /// Sets the maximum number of suggestions, or `None` for the default of each dictionary.
    #[must_use]
    pub fn with_max_results(mut self, max_results: impl Into<Option<usize>>) -> Self {
        self.max_results = max_results.into();
        self
    }

    /// Sets the time limit, or `None` to search until the end.
    #[must_use]
    pub fn with_time_limit(mut self, time_limit: impl Into<Option<Duration>>) -> Self {
        self.time_limit = time_limit.into();
        self
    }
}

/// Finds suggestions for misspelled words in a dictionary.
#[derive(Clone, Copy, Debug)]
pub struct Suggester<'dictionary> {
    dictionary: &'dictionary dyn Dictionary,
    options: SuggestOptions,
}

impl<'dictionary> Suggester<'dictionary> {
    /// Creates a suggester for a dictionary.
    #[must_use]
    pub const fn new(dictionary: &'dictionary dyn Dictionary, options: SuggestOptions) -> Self {
        Self {
            dictionary,
            options,
        }
    }

    /// Reranks up to 10 (v1) or 24 (v2) suggestions before applying the requested result limit.
    /// The search time limit does not include reranking. See [`LearnedRanker::rerank`]
    /// for the frequency callback and length bounds.
    #[must_use]
    pub fn suggest_ranked(
        &self,
        word: &str,
        model: &LearnedRanker,
        frequency: impl Fn(&str) -> u64,
    ) -> Suggestions {
        self.suggest_ranked_with_context(word, model, frequency, None, None, |_, _| 0)
    }

    /// Like [`Self::suggest_ranked`], with immediate neighbors and ordered pair
    /// counts as described in [`LearnedRanker::rerank_with_context`].
    #[must_use]
    pub fn suggest_ranked_with_context(
        &self,
        word: &str,
        model: &LearnedRanker,
        frequency: impl Fn(&str) -> u64,
        previous: Option<&str>,
        next: Option<&str>,
        pair_count: impl Fn(&str, &str) -> u32,
    ) -> Suggestions {
        let mut search = *self;
        if matches!(self.options.max_results, Some(n) if n > 0 && n < model.shortlist_len()) {
            search.options.max_results = Some(model.shortlist_len());
        }
        let mut result = search.suggest(word);
        model.rerank_with_context(
            word,
            &mut result.words,
            frequency,
            previous,
            next,
            pair_count,
        );
        if let Some(limit) = self.options.max_results {
            result.words.truncate(limit);
        }
        result
    }

    /// Finds suggestions for a misspelled word, the best one first.
    ///
    /// Words from word lists that are only one edit away come first, then the
    /// suggestions of Hunspell dictionaries in their own order, then the remaining
    /// words from word lists.
    #[must_use]
    pub fn suggest(&self, word: &str) -> Suggestions {
        self.suggest_with_context(word, None, None)
    }

    /// Supplies immediate neighbors to dictionaries with context models.
    /// Pass `None` at sentence boundaries. The result limit applies after ranking.
    #[must_use]
    pub fn suggest_with_context(
        &self,
        word: &str,
        previous: Option<&str>,
        next: Option<&str>,
    ) -> Suggestions {
        let max_results = self.options.max_results.unwrap_or(usize::MAX);
        if max_results == 0 {
            return Suggestions::default();
        }
        let mut similar = similar_words(self.dictionary, word);
        similar.truncate(self.options.max_results.unwrap_or(DEFAULT_SIMILAR_WORDS));
        // They are sorted by distance.
        let distant = similar.split_off(similar.partition_point(|word| word.distance <= 1));

        // Enough good words make the slower search unnecessary.
        let suggestions = if similar.len() < max_results
            && let Some(source) = self.dictionary.as_suggestion_source()
        {
            source.suggest_with_context(word, previous, next, self.options.time_limit)
        } else {
            Suggestions::default()
        };
        let into_words = |words: Vec<SimilarWord>| words.into_iter().map(|similar| similar.word);
        let words = into_words(similar)
            .chain(suggestions.words)
            .chain(into_words(distant));
        Suggestions::new(
            unique(words).take(max_results).collect(),
            suggestions.completeness,
        )
    }
}

fn unique(words: impl Iterator<Item = String>) -> impl Iterator<Item = String> {
    let mut seen = HashSet::new();
    words.filter(move |word| seen.insert(word.clone()))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{SuggestOptions, Suggester};
    use ferrolex_core::{
        Checker, Completeness, Dictionary, Normalization, SuggestionSource, Suggestions,
        UserDictionary, WordList,
    };

    /// Suggests the same words for everything.
    #[derive(Debug)]
    struct Hunspell(&'static [&'static str]);

    impl Dictionary for Hunspell {
        fn contains(&self, _word: &str) -> bool {
            false
        }

        fn as_suggestion_source(&self) -> Option<&dyn SuggestionSource> {
            Some(self)
        }
    }

    impl SuggestionSource for Hunspell {
        fn suggest_within(&self, _word: &str, time_limit: Option<Duration>) -> Suggestions {
            let completeness = if time_limit == Some(Duration::ZERO) {
                Completeness::TimeLimitReached
            } else {
                Completeness::Complete
            };
            Suggestions::new(
                self.0.iter().map(ToString::to_string).collect(),
                completeness,
            )
        }
    }

    #[test]
    fn ranking_precedes_truncation_and_preserves_completeness() {
        let model =
            super::LearnedRanker::from_tsv("ferrolex-errors-v1\ten\n0\t1\t0\t0\t0\t0\t0\t0\t0\t0")
                .expect("model");
        let source = Hunspell(&["cat", "cut"]);
        let suggester = Suggester::new(&source, at_most(1).with_time_limit(Duration::ZERO));
        assert_eq!(suggester.suggest("cot").words, ["cat"]);
        let result = suggester.suggest_ranked("cot", &model, |w| if w == "cut" { 50 } else { 1 });
        assert_eq!(result.words, ["cut"]);
        assert_eq!(result.completeness, Completeness::TimeLimitReached);
    }

    #[test]
    fn context_breaks_ties_before_truncation() {
        let model = super::LearnedRanker::from_tsv(
            "ferrolex-errors-v2\ten\n0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0",
        )
        .expect("model");
        let source = Hunspell(&["cat", "cut"]);
        let suggester = Suggester::new(&source, at_most(1));
        assert_eq!(
            suggester.suggest_ranked("cot", &model, |_| 1).words,
            ["cat"]
        );
        let result = suggester.suggest_ranked_with_context(
            "cot",
            &model,
            |_| 1,
            Some("please"),
            Some("here"),
            |a, b| u32::from(matches!((a, b), ("please", "cut") | ("cut", "here"))),
        );
        assert_eq!(result.words, ["cut"]);
    }

    #[test]
    fn v2_looks_beyond_ten_even_when_requesting_one_result() {
        let model = super::LearnedRanker::from_tsv(
            "ferrolex-errors-v2\ten\n0\t1\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0",
        )
        .expect("model");
        let source = Hunspell(&[
            "cat", "cut", "cop", "cog", "cob", "dot", "pot", "got", "hot", "lot", "not",
        ]);
        let result = Suggester::new(&source, at_most(1))
            .suggest_ranked("cot", &model, |w| if w == "not" { 50 } else { 1 });
        assert_eq!(result.words, ["not"]);
    }

    fn at_most(max_results: usize) -> SuggestOptions {
        SuggestOptions::default().with_max_results(max_results)
    }

    fn word_list(words: &[&str]) -> WordList {
        WordList::new(words).expect("valid words")
    }

    #[test]
    fn the_list_of_a_hunspell_dictionary_is_not_changed() {
        let words = &["i", "h", "g", "f", "e", "d", "c", "b", "a"];
        let suggestions = Suggester::new(&Hunspell(words), SuggestOptions::default()).suggest("x");
        assert_eq!(suggestions.words, words);
        let suggestions = Suggester::new(&Hunspell(words), at_most(2)).suggest("x");
        assert_eq!(suggestions.words, ["i", "h"]);
    }

    #[test]
    fn hunspell_suggestions_come_between_near_and_distant_words() {
        let checker = Checker::builder()
            .dictionary(Hunspell(&["bird", "wird", "world"]))
            .dictionary(word_list(&["ward", "word", "wort"]))
            .build();

        let suggestions = Suggester::new(&checker, SuggestOptions::default()).suggest("wrod");
        assert_eq!(
            suggestions.words,
            ["word", "bird", "wird", "world", "ward", "wort"]
        );
        let suggestions = Suggester::new(&checker, at_most(5)).suggest("wrod");
        assert_eq!(suggestions.words, ["word", "bird", "wird", "world", "ward"]);
        let suggestions = Suggester::new(&checker, at_most(1)).suggest("wrod");
        assert_eq!(suggestions.words, ["word"]);
        let suggestions = Suggester::new(&checker, at_most(0)).suggest("wrod");
        assert_eq!(suggestions.words, [""; 0]);
    }

    #[test]
    fn duplicates_are_left_out() {
        let checker = Checker::builder()
            .dictionary(Hunspell(&["ward", "word", "wort"]))
            .dictionary(word_list(&["ward", "word"]))
            .build();
        let suggestions = Suggester::new(&checker, SuggestOptions::default()).suggest("wrod");
        assert_eq!(suggestions.words, ["word", "ward", "wort"]);
    }

    #[test]
    fn a_stopped_search_is_reported() {
        let options = SuggestOptions::default().with_time_limit(Duration::ZERO);
        let suggestions = Suggester::new(&Hunspell(&["word"]), options).suggest("wrod");
        assert_eq!(suggestions.words, ["word"]);
        assert_eq!(suggestions.completeness, Completeness::TimeLimitReached);
    }

    #[test]
    fn word_lists_contribute_eight_words_unless_more_are_requested() {
        let words = word_list(&["aa", "ab", "ac", "ad", "ae", "af", "ag", "ah", "ai", "aj"]);
        let suggestions = Suggester::new(&words, SuggestOptions::default()).suggest("ax");
        assert_eq!(suggestions.words.len(), 8);
        let suggestions = Suggester::new(&words, at_most(20)).suggest("ax");
        assert_eq!(suggestions.words.len(), 10);
    }

    #[test]
    fn user_dictionaries_provide_suggestions() {
        let dictionary = UserDictionary::new(Normalization::Exact);
        dictionary.insert("ferrolex").expect("valid word");
        let suggestions = Suggester::new(&dictionary, SuggestOptions::default()).suggest("ferolex");
        assert_eq!(suggestions.words, ["ferrolex"]);
    }
}
