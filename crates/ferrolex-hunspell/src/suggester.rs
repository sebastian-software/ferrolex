// Licensed to the Apache Software Foundation (ASF) under one or more
// contributor license agreements. See the NOTICE file distributed with
// this work for additional information regarding copyright ownership.
// The ASF licenses this file to You under the Apache License, Version 2.0
// (the "License"); you may not use this file except in compliance with
// the License. You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.
//
// Modified by Sebastian Software GmbH: translated from Java to Rust from
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/Suggester.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Generation of corrections for misspelled words.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};
use std::time::Duration;

use crate::dictionary::Dictionary;
use crate::fragment_checker::{EverythingPossible, FragmentChecker};
use crate::generating_suggester::GeneratingSuggester;
use crate::hunspell::Hunspell;
use crate::modifying_suggester::ModifyingSuggester;
use crate::ranking::background;
use crate::suggestible_entry_cache::SuggestibleEntryCache;
use crate::suggestion::{Suggestion, Suggestions};
use crate::timeout::{Checked, TimeLimit};
use crate::word_beginnings::{CompoundStarts, WordBeginnings};
use crate::word_case::WordCase;
use crate::word_endings::WordEndings;

/// Longer words get no suggestions.
pub(crate) const MAX_WORD_LENGTH: usize = 100;

/// Fewer words of the same length are cheap to scan.
const MIN_INDEXED_WORDS: usize = 256;

/// After this number of searches, all data about the dictionary is collected. For most
/// dictionaries, that takes as long as it saves in 20 to 40 searches.
const FEW_SEARCHES: usize = 32;

/// From this number of dictionary entries on, threads save more time than they cost.
const MANY_ENTRIES: usize = 25_000;

/// How often a word is split at its dashes, and then the parts again. They only have
/// dashes if `ICONV` adds some.
const MAX_SPLITS: usize = 3;

/// A generator for misspelled word corrections based on Hunspell flags. The
/// suggestions are searched for in two main ways:
///
/// 1. Modification: trying to insert, remove, delete, or swap parts of the word to
///    get something acceptable. The performance of this part depends heavily on the
///    contents of the `TRY`, `MAP`, `REP`, and `KEY` directives in the affix file.
/// 2. Enumeration: if the modification has not produced "good enough" suggestions,
///    the whole dictionary is scanned and simple affixes are added onto the entries
///    to check if that produces anything similar to the given misspelled word. This
///    depends on the dictionary size and the affix count, and it can take a
///    noticeable amount of time.
pub(crate) struct Suggester<'d> {
    dictionary: &'d Dictionary,
    cache: Option<&'d SuggesterCache>,
    fragment_checker: &'d dyn FragmentChecker,
    proceed_past_rep: bool,
}

/// Data about a dictionary that speeds up the search. The entries and beginnings are
/// collected when they are needed for the first time, and the rest, which takes longer,
/// only after some searches.
#[derive(Debug, Default)]
pub(crate) struct SuggesterCache {
    searches: AtomicUsize,
    compound_starts: OnceLock<CompoundStarts>,
    endings: OnceLock<Option<WordEndings>>,
    /// Those with an index replace the ones without it.
    entries: RwLock<Option<Arc<SuggestibleEntryCache>>>,
    beginnings: OnceLock<Option<WordBeginnings>>,
}

impl SuggesterCache {
    /// Collects all data at once, also what is too expensive to collect for only a few
    /// words.
    pub(crate) fn prepared(dictionary: &Dictionary, use_threads: bool) -> Self {
        let cache = Self::default();
        cache.prepare(dictionary, use_threads);
        cache
    }

    /// Uses the index even for the few entries of a test.
    #[cfg(test)]
    pub(crate) fn prepared_with_small_index(dictionary: &Dictionary) -> Self {
        let mut entries = SuggestibleEntryCache::new(dictionary);
        entries.index(dictionary, 1, false);
        let cache = Self::prepared(dictionary, false);
        cache.replace_entries(entries);
        cache
    }

    /// Has to be called before each search. Collects all data after the first few of them,
    /// unless it is already there.
    pub(crate) fn note_search(&self, dictionary: &Dictionary) {
        // Only one search gets this number. Others can go on without the data at the same time.
        let earlier = self.searches.fetch_add(1, Ordering::Relaxed);
        if earlier == FEW_SEARCHES && self.compound_starts.get().is_none() {
            self.prepare(dictionary, dictionary.words.entry_count() >= MANY_ENTRIES);
        }
    }

    fn prepare(&self, dictionary: &Dictionary, use_threads: bool) {
        std::thread::scope(|scope| {
            let endings = background(scope, use_threads, || WordEndings::new(dictionary));
            let beginnings = background(scope, use_threads, || {
                self.beginnings(dictionary);
            });
            let entries = background(scope, use_threads, || {
                let mut entries = SuggestibleEntryCache::new(dictionary);
                entries.index(dictionary, MIN_INDEXED_WORDS, use_threads);
                entries
            });
            let compound_starts = CompoundStarts::new(dictionary, use_threads);
            self.compound_starts.get_or_init(|| compound_starts);
            self.endings.get_or_init(endings);
            self.replace_entries(entries());
            beginnings();
        });
    }

    /// What is known about the beginnings of compounds, if it was collected.
    pub(crate) fn compound_starts(&self) -> Option<&CompoundStarts> {
        self.compound_starts.get()
    }

    /// The possible endings of words, if they are known for the dictionary and were
    /// collected.
    pub(crate) fn endings(&self) -> Option<&WordEndings> {
        self.endings.get()?.as_ref()
    }

    /// The dictionary entries, stored as fast-to-iterate plain words.
    fn entries(&self, dictionary: &Dictionary) -> Arc<SuggestibleEntryCache> {
        if let Some(entries) = &*self.entries.read().unwrap_or_else(PoisonError::into_inner) {
            return Arc::clone(entries);
        }
        let mut entries = self.entries.write().unwrap_or_else(PoisonError::into_inner);
        let entries =
            entries.get_or_insert_with(|| Arc::new(SuggestibleEntryCache::new(dictionary)));
        Arc::clone(entries)
    }

    fn replace_entries(&self, new: SuggestibleEntryCache) {
        let mut entries = self.entries.write().unwrap_or_else(PoisonError::into_inner);
        *entries = Some(Arc::new(new));
    }

    /// The possible beginnings of words, if that is known for the dictionary.
    pub(crate) fn beginnings(&self, dictionary: &Dictionary) -> Option<&WordBeginnings> {
        self.beginnings
            .get_or_init(|| WordBeginnings::new(dictionary))
            .as_ref()
    }
}

/// The suggestions for one word.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct SuggesterOutput {
    pub(crate) words: Vec<String>,
    /// Whether the search ended because of the time limit.
    pub(crate) is_stopped: bool,
}

impl<'d> Suggester<'d> {
    pub(crate) fn new(dictionary: &'d Dictionary) -> Self {
        Self {
            dictionary,
            cache: None,
            fragment_checker: &EverythingPossible,
            proceed_past_rep: false,
        }
    }

    /// Improves the performance, but uses more memory.
    pub(crate) fn with_cache(self, cache: &'d SuggesterCache) -> Self {
        Self {
            cache: Some(cache),
            ..self
        }
    }

    /// Avoids checking candidates that contain impossible fragments. This makes the
    /// modification faster if the `TRY`, `MAP`, or `KEY` directives are long.
    #[cfg(test)]
    pub(crate) fn with_fragment_checker(self, checker: &'d dyn FragmentChecker) -> Self {
        Self {
            fragment_checker: checker,
            ..self
        }
    }

    /// Continues with other modifications if a `REP` entry leads to a correct word.
    pub(crate) fn proceeding_past_rep(self) -> Self {
        Self {
            proceed_past_rep: true,
            ..self
        }
    }

    pub(crate) fn suggest(&self, word: &[char], time_limit: Option<Duration>) -> SuggesterOutput {
        self.suggest_within(word, &TimeLimit::new(time_limit))
    }

    pub(crate) fn suggest_within(&self, word: &[char], time_limit: &TimeLimit) -> SuggesterOutput {
        let mut suggestions = Suggestions::default();
        let result = self.collect(word, &mut suggestions, time_limit, MAX_SPLITS);
        SuggesterOutput {
            words: suggestions.output(),
            is_stopped: result.is_err(),
        }
    }

    fn collect(
        &self,
        word: &[char],
        suggestions: &mut Suggestions,
        time_limit: &TimeLimit,
        remaining_splits: usize,
    ) -> Checked<()> {
        let dictionary = self.dictionary;
        time_limit.spend(1)?;
        if word.len() >= MAX_WORD_LENGTH {
            return Ok(());
        }
        let cleaned;
        let word = if dictionary.needs_input_cleaning(word) {
            let Some(converted) = dictionary.clean_input(word) else {
                return Ok(());
            };
            cleaned = converted;
            &cleaned
        } else {
            word
        };
        if word.is_empty() {
            return Ok(());
        }

        let speller = Hunspell::for_suggestions(
            dictionary,
            time_limit,
            self.cache.and_then(SuggesterCache::compound_starts),
        );
        let word_case = WordCase::of(word);
        if dictionary.directives.force_upper_case.is_some() && word_case == WordCase::Lower {
            let title = dictionary.to_title_case(word);
            if speller.spell(&title)? {
                suggestions.add(Suggestion::unchanged(title));
                return Ok(());
            }
        }

        let has_good_suggestions = ModifyingSuggester::new(
            &speller,
            suggestions,
            word,
            word_case,
            self.fragment_checker,
            self.cache,
            self.proceed_past_rep,
        )
        .suggest()?;

        if !has_good_suggestions && dictionary.directives.max_ngram_suggestions > 0 {
            let entries = self.cache.map(|cache| cache.entries(dictionary));
            let generated = GeneratingSuggester::new(&speller, entries.as_deref()).suggest(
                &dictionary.to_lower_case(word),
                word_case,
                suggestions,
            )?;
            for raw in generated {
                suggestions.add(Suggestion::new(raw, word, word_case, &speller)?);
            }
        }

        if remaining_splits > 0
            && word.contains(&'-')
            && !suggestions
                .iter()
                .any(|suggestion| suggestion.raw.contains(&'-'))
        {
            let modified = self.modify_chunks_between_dashes(
                word,
                &speller,
                time_limit,
                remaining_splits - 1,
            )?;
            for raw in modified {
                suggestions.add(Suggestion::new(raw, word, word_case, &speller)?);
            }
        }
        if self.proceed_past_rep {
            suggestions.rank(word, &speller)?;
        }
        Ok(())
    }

    fn modify_chunks_between_dashes(
        &self,
        word: &[char],
        speller: &Hunspell<'_>,
        time_limit: &TimeLimit,
        remaining_splits: usize,
    ) -> Checked<Vec<Vec<char>>> {
        let mut result = Vec::new();
        let mut start = 0;
        for chunk in word.split(|&c| c == '-') {
            let end = start + chunk.len();
            if !chunk.is_empty() && !speller.spell(chunk)? {
                let mut suggestions = Suggestions::default();
                self.collect(chunk, &mut suggestions, time_limit, remaining_splits)?;
                for suggestion in suggestions.output() {
                    let suggestion: Vec<char> = suggestion.chars().collect();
                    let replaced = [&word[..start], &suggestion, &word[end..]].concat();
                    if speller.spell(&replaced)? {
                        result.push(replaced);
                    }
                }
            }
            start = end + 1;
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chars::to_chars;
    use crate::loading::{ImportOptions, load};

    #[test]
    fn replacement_checks_its_own_tail_and_long_try_tables_keep_their_order() {
        struct RejectInsertions;
        impl FragmentChecker for RejectInsertions {
            fn has_impossible_fragment_around(&self, word: &[char], _: usize, _: usize) -> bool {
                word.len() > 3
            }
        }
        // The last two vowels straddle the 128-bit cache boundary.
        let affix = format!("SET UTF-8\nTRY a{}iu\nMAXNGRAMSUGS 0\n", "z".repeat(126));
        let dictionary = load(
            affix.as_bytes(),
            &[b"3\ncat\ncit\ncut\n"],
            ImportOptions::default(),
        )
        .unwrap();
        let cache = SuggesterCache::default();
        let output = Suggester::new(&dictionary)
            .with_cache(&cache)
            .with_fragment_checker(&RejectInsertions)
            .suggest(&to_chars("cxt"), None);
        assert_eq!(output.words, ["cat", "cit", "cut"]);
    }

    #[test]
    fn loading_can_prepare_the_whole_cache() {
        let dictionary = load(b"TRY a\n", &[b"1\nban\n"], ImportOptions::default()).unwrap();
        for use_threads in [false, true] {
            let cache = SuggesterCache::prepared(&dictionary, use_threads);
            assert!(matches!(cache.beginnings.get(), Some(Some(_))));
            assert!(cache.endings().is_some() && cache.compound_starts().is_some());
            assert!(cache.entries.read().unwrap().is_some());
        }
    }

    // The search leaves out edits that lead to the same word as an earlier one.
    #[test]
    fn finds_words_that_several_edits_lead_to() {
        let affix = "TRY abcdeorst\nKEY qwert|asd\nMAXNGRAMSUGS 0\n";
        let words = "9\nbetter\nboard\nread\nacE\ncart\n";
        let options = ImportOptions::default();
        let dictionary = load(affix.as_bytes(), &[words.as_bytes()], options).unwrap();
        for (misspelled, expected) in [
            // The missing letter can be before or after the same one.
            ("beter", "better"),
            // The letters are swapped, and each of them moved by one position.
            ("baord", "board"),
            // A letter is moved by two positions.
            ("abord", "board"),
            ("oabrd", "board"),
            // Neighbor keys and the upper case are also letters for replacements.
            ("resd", "read"),
            ("ace", "acE"),
            // The letter is not next to the correct one, or none of its neighbors is.
            ("caqt", "cart"),
            ("cbrt", "cart"),
        ] {
            for cache in [
                SuggesterCache::default(),
                SuggesterCache::prepared(&dictionary, false),
            ] {
                let suggester = Suggester::new(&dictionary).with_cache(&cache);
                let output = suggester.suggest(&to_chars(misspelled), None);
                assert_eq!(output.words, [expected], "{misspelled}");
            }
        }
    }

    #[test]
    fn collects_all_data_after_a_few_searches() {
        let words: Vec<_> = (0..300).map(|i| format!("word{i:03}")).collect();
        let words = format!("300\n{}\n", words.join("\n"));
        let affix = b"TRY abcdeorst0123456789\n";
        let dictionary = crate::import(affix, words.as_bytes()).unwrap();
        let cache = &dictionary.suggester_cache;
        let entries = || {
            cache
                .entries
                .read()
                .unwrap()
                .clone()
                .expect("there was a search")
        };
        let first = dictionary.suggest_within("wrod17x", None);
        assert_eq!(first.words[0], "word117");
        let scanned = Arc::downgrade(&entries());
        for _ in 1..FEW_SEARCHES {
            assert_eq!(dictionary.suggest_within("wrod17x", None), first);
            assert!(cache.compound_starts().is_none() && cache.endings().is_none());
        }

        // Searches on other threads can go on in the meantime.
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..10 {
                        assert_eq!(dictionary.suggest_within("wrod17x", None), first);
                    }
                });
            }
        });
        assert!(cache.compound_starts().is_some() && cache.endings().is_some());
        assert!(scanned.upgrade().is_none(), "only the index needs memory");
        let indexed = entries();
        assert_eq!(dictionary.suggest_within("wrod17x", None), first);
        assert!(Arc::ptr_eq(&indexed, &entries()));
    }

    #[test]
    fn builds_the_index_only_if_it_is_needed() {
        let affix = "REP 1\nREP x n\nTRY a\n";
        let dictionary = load(
            affix.as_bytes(),
            &["1\nban\n".as_bytes()],
            ImportOptions::default(),
        )
        .unwrap();
        let cache = SuggesterCache::default();
        let suggester = Suggester::new(&dictionary).with_cache(&cache);
        let suggest = |word| suggester.suggest(&to_chars(word), None).words;

        assert_eq!(suggest("bax"), ["ban"]);
        assert!(cache.beginnings.get().is_none() && cache.entries.read().unwrap().is_none());
        assert_eq!(suggest("bn"), ["ban"]);
        assert!(cache.beginnings.get().is_some());
    }
}
