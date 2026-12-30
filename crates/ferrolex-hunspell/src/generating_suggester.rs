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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/GeneratingSuggester.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Suggestions from similar dictionary entries.

use std::borrow::Cow;
use std::cmp::Ordering;

use crate::affix_condition::AffixKind;
use crate::affix_trie::AffixNode;
use crate::chars::is_upper;
use crate::dictionary::{AffixId, Dictionary};
use crate::flag_enumerator::FlagSetId;
use crate::flags::SpecialFlag;
use crate::hunspell::{Hunspell, find};
use crate::priority_queue::PriorityQueue;
use crate::suggestible_entry_cache::{CachedEntry, EntrySearch, SuggestibleEntryCache};
use crate::suggestion::Suggestions;
use crate::timeout::Checked;
use crate::trigram_scorer::TrigramScorer;
use crate::word_case::WordCase;
use crate::word_storage::{Forms, common_prefix};

const MAX_ROOTS: usize = 100;
const MAX_WORDS: usize = 100;
const MAX_GUESSES: usize = 200;
pub(crate) const MAX_ROOT_LENGTH_DIFF: usize = 4;

/// The work of comparing the word with an entry, and of trying one affix, see
/// [`TimeLimit::spend`](crate::timeout::TimeLimit::spend).
const SCORING_WORK: usize = 20;
const AFFIX_WORK: usize = 10;

/// Traverses the entire dictionary and applies affix rules to check if those yield
/// correct suggestions similar enough to the given misspelled word.
pub(crate) struct GeneratingSuggester<'s> {
    dictionary: &'s Dictionary,
    speller: &'s Hunspell<'s>,
    entry_cache: Option<&'s SuggestibleEntryCache>,
}

/// A word with a score. Better scores come first, then smaller words.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Weighted<'w> {
    score: i32,
    word: Cow<'w, [char]>,
}

impl Weighted<'_> {
    /// Whether this ranks before another word with the given score.
    fn is_better(&self, score: i32, word: &[char]) -> bool {
        self.score > score || self.score == score && *self.word < *word
    }
}

impl Ord for Weighted<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .score
            .cmp(&self.score)
            .then_with(|| self.word.cmp(&other.word))
    }
}

impl PartialOrd for Weighted<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug)]
struct WeightedRoot<'w> {
    weighted: Weighted<'w>,
    flag_set: FlagSetId,
}

/// Keeps the [`MAX_ROOTS`] best roots.
struct BestRoots<'w> {
    /// The worst element comes first.
    queue: PriorityQueue<WeightedRoot<'w>, IsWorse<'w>>,
}

type IsWorse<'w> = fn(&WeightedRoot<'w>, &WeightedRoot<'w>) -> bool;

impl<'w> BestRoots<'w> {
    fn new() -> Self {
        Self {
            queue: PriorityQueue::new(|a, b| a.weighted > b.weighted),
        }
    }

    /// The worst of the roots, if there are enough of them.
    fn worst(&self) -> Option<&Weighted<'w>> {
        self.queue
            .peek()
            .filter(|_| self.queue.len() == MAX_ROOTS)
            .map(|root| &root.weighted)
    }

    fn are_better_than(&self, score: i32, word: &[char]) -> bool {
        self.worst()
            .is_some_and(|worst| worst.is_better(score, word))
    }

    fn push(&mut self, root: WeightedRoot<'w>) {
        self.queue.push(root);
        if self.queue.len() > MAX_ROOTS {
            self.queue.pop();
        }
    }

    fn into_sorted(self) -> Vec<WeightedRoot<'w>> {
        let mut roots = self.queue.into_vec();
        roots.sort_by(|a, b| a.weighted.cmp(&b.weighted));
        roots
    }
}

impl<'s> GeneratingSuggester<'s> {
    pub(crate) fn new(
        speller: &'s Hunspell<'s>,
        entry_cache: Option<&'s SuggestibleEntryCache>,
    ) -> Self {
        Self {
            dictionary: speller.dictionary,
            speller,
            entry_cache,
        }
    }

    /// Finds suggestions for a lower-case word.
    pub(crate) fn suggest(
        &self,
        word: &[char],
        original_case: WordCase,
        previous: &Suggestions,
    ) -> Checked<Vec<Vec<char>>> {
        let roots = self.find_similar_dictionary_entries(word, original_case)?;
        let pattern = Similarity::new(word);
        let expanded = self.expand_roots(&pattern, &roots)?;
        let by_similarity = self.rank_by_similarity(&pattern, expanded)?;
        self.most_relevant_suggestions(by_similarity, previous)
    }

    fn find_similar_dictionary_entries(
        &self,
        word: &[char],
        original_case: WordCase,
    ) -> Checked<Vec<WeightedRoot<'s>>> {
        let dictionary = self.dictionary;
        let ignore_title_case =
            original_case == WordCase::Lower && !dictionary.directives.has_language(&["de"]);
        let scorer = TrigramScorer::new(word);
        let min_length = word.len().saturating_sub(MAX_ROOT_LENGTH_DIFF).max(1);
        let max_length = word.len() + MAX_ROOT_LENGTH_DIFF;
        let Some(cache) = self.entry_cache else {
            let mut best = BestRoots::new();
            dictionary
                .words
                .process_words(min_length, max_length, true, |entry| {
                    if ignore_title_case
                        && is_upper(entry.root[0])
                        && WordCase::of(entry.root) == WordCase::Title
                    {
                        return Ok(());
                    }
                    self.speller.spend(SCORING_WORK)?;
                    let lower = entry.root.iter().map(|&c| dictionary.case_fold(c));
                    let Some(score) = root_score(word, entry.root, scorer.score(lower)) else {
                        return Ok(());
                    };
                    self.consider(&mut best, score, entry.root, entry.forms, || {
                        Cow::Owned(entry.root.to_vec())
                    });
                    Ok(())
                })?;
            return Ok(best.into_sorted());
        };

        let mut search = cache.search(
            dictionary,
            &scorer,
            min_length,
            max_length,
            ignore_title_case,
        );
        let minimum = search.reachable_score(MAX_ROOTS);
        if minimum > 0
            && let Some(best) = self.collect_reachable_roots(&scorer, &search, minimum)?
        {
            return Ok(best);
        }
        search.restore_order();
        let best = self.collect_best_roots(&scorer, &search)?;
        Ok(best.into_sorted())
    }

    /// Finds the best roots among those with at least the minimum score. Returns nothing
    /// if there are too few of them, or if the last one is a homonym of others that are
    /// left out. Which of them Lucene keeps depends on all roots that it has seen.
    fn collect_reachable_roots(
        &self,
        scorer: &TrigramScorer<'_>,
        search: &EntrySearch<'s, '_>,
        minimum: i32,
    ) -> Checked<Option<Vec<WeightedRoot<'s>>>> {
        let mut roots = Vec::with_capacity(2 * MAX_ROOTS);
        search.process_words(minimum, |entry| {
            self.speller.spend(1 + SCORING_WORK)?;
            if let Some(score) = self.score(scorer, &entry).filter(|&score| score >= minimum) {
                for form in entry.forms.iter().step_by(self.dictionary.form_step()) {
                    roots.push(WeightedRoot {
                        weighted: Weighted {
                            score,
                            word: Cow::Borrowed(entry.root),
                        },
                        flag_set: form.flag_set,
                    });
                }
            }
            Ok(minimum)
        })?;
        if roots.len() < MAX_ROOTS {
            return Ok(None);
        }
        let by_rank = |a: &WeightedRoot<'_>, b: &WeightedRoot<'_>| a.weighted.cmp(&b.weighted);
        let (_, worst, others) = roots.select_nth_unstable_by(MAX_ROOTS - 1, by_rank);
        if others.iter().any(|root| root.weighted == worst.weighted) {
            return Ok(None);
        }
        roots.truncate(MAX_ROOTS);
        roots.sort_unstable_by(by_rank);
        Ok(Some(roots))
    }

    /// Visits the entries in the order of the dictionary, like Lucene.
    fn collect_best_roots(
        &self,
        scorer: &TrigramScorer<'_>,
        search: &EntrySearch<'s, '_>,
    ) -> Checked<BestRoots<'s>> {
        let word = scorer.word;
        let mut best = BestRoots::new();
        search.process_words(i32::MIN, |entry| {
            self.speller.spend(1)?;
            let floor = |best: &BestRoots<'_>| best.worst().map_or(i32::MIN, |worst| worst.score);
            let limit = entry.limit - longer_worse_penalty(word.len(), entry.root.len());
            if floor(&best) > limit {
                return Ok(floor(&best));
            }
            self.speller.spend(SCORING_WORK)?;
            if let Some(score) = self.score(scorer, &entry) {
                self.consider(&mut best, score, entry.root, entry.forms, || {
                    Cow::Borrowed(entry.root)
                });
            }
            Ok(floor(&best))
        })?;
        Ok(best)
    }

    fn score(&self, scorer: &TrigramScorer<'_>, entry: &CachedEntry<'_>) -> Option<i32> {
        let score = entry.score.unwrap_or_else(|| {
            let root = entry.root.iter().copied();
            if entry.is_lower_case {
                scorer.score(root)
            } else {
                scorer.score(root.map(|c| self.dictionary.case_fold(c)))
            }
        });
        root_score(scorer.word, entry.root, score)
    }

    fn consider<'w>(
        &self,
        best: &mut BestRoots<'w>,
        score: i32,
        root: &[char],
        forms: Forms<'_>,
        word: impl Fn() -> Cow<'w, [char]>,
    ) {
        if best.are_better_than(score, root) {
            return;
        }
        // With morphological data, Lucene looks at every second homonym only.
        for form in forms.iter().step_by(self.dictionary.form_step()) {
            best.push(WeightedRoot {
                weighted: Weighted {
                    score,
                    word: word(),
                },
                flag_set: form.flag_set,
            });
        }
    }

    fn expand_roots(
        &self,
        pattern: &Similarity<'_>,
        roots: &[WeightedRoot<'_>],
    ) -> Checked<Vec<Weighted<'static>>> {
        let misspelled = pattern.input;
        let threshold = calculate_threshold(pattern);
        let mut expanded = Vec::new();
        let mut lower = Vec::new();
        for root in roots {
            for guess in self.expand_root(&root.weighted.word, root.flag_set, misspelled)? {
                self.speller.spend(misspelled.len() * guess.len())?;
                lower.clear();
                lower.extend(guess.iter().map(|&c| self.dictionary.case_fold(c)));
                let score = pattern.any_mismatch(misspelled.len(), &lower, false)
                    + to_i32(common_prefix(misspelled, &guess));
                if score > threshold {
                    expanded.push(Weighted {
                        score,
                        word: Cow::Owned(guess),
                    });
                }
            }
        }
        // Different roots can lead to the same word.
        expanded.sort_unstable();
        expanded.dedup();
        expanded.truncate(MAX_GUESSES);
        Ok(expanded)
    }

    /// Applies the affixes to a root that also occur in the misspelled word. Only the
    /// first [`MAX_WORDS`] results are needed.
    fn expand_root(
        &self,
        root: &[char],
        flag_set: FlagSetId,
        misspelled: &[char],
    ) -> Checked<Vec<Vec<char>>> {
        let dictionary = self.dictionary;
        let mut cross_products = OrderedWords::default();
        let mut result = OrderedWords::default();
        if !dictionary.has_flag(flag_set, dictionary.directives.need_affix) {
            result.add(root.to_vec());
        }

        self.process_affixes(AffixKind::Suffix, misspelled, |suffix_length, suffix| {
            let Some(stem_length) = root.len().checked_sub(self.strip_length(suffix)) else {
                return Ok(());
            };
            let stem = &root[..stem_length];
            if !self.has_compatible_flags(flag_set, suffix) || !self.accepts_stem(suffix, stem)? {
                return Ok(());
            }
            let suffix_text = &misspelled[misspelled.len() - suffix_length..];
            let with_suffix = [stem, suffix_text].concat();
            if dictionary.affix(suffix).is_cross_product {
                cross_products.add(with_suffix.clone());
            }
            result.add(with_suffix);
            Ok(())
        })?;

        // Cross-product prefixes.
        self.process_affixes(AffixKind::Prefix, misspelled, |prefix_length, prefix| {
            let affix = dictionary.affix(prefix);
            if !dictionary.has_flag(flag_set, affix.flag) || !affix.is_cross_product {
                return Ok(());
            }
            for suffixed in &cross_products.words {
                self.speller.spend(AFFIX_WORK)?;
                if let Some(stem) = suffixed.get(self.strip_length(prefix)..)
                    && self.accepts_stem(prefix, stem)?
                {
                    result.add([&misspelled[..prefix_length], stem].concat());
                }
            }
            Ok(())
        })?;

        // Pure prefixes.
        self.process_affixes(AffixKind::Prefix, misspelled, |prefix_length, prefix| {
            if let Some(stem) = root.get(self.strip_length(prefix)..)
                && self.has_compatible_flags(flag_set, prefix)
                && self.accepts_stem(prefix, stem)?
            {
                result.add([&misspelled[..prefix_length], stem].concat());
            }
            Ok(())
        })?;
        Ok(result.words)
    }

    /// Calls the processor for all affixes at the start or end of the word.
    fn process_affixes(
        &self,
        kind: AffixKind,
        word: &[char],
        mut processor: impl FnMut(usize, AffixId) -> Checked<()>,
    ) -> Checked<()> {
        let trie = self.dictionary.affix_trie(kind);
        let mut node = AffixNode::ROOT;
        for length in 0..=word.len() {
            if length > 0 {
                let c = match kind {
                    AffixKind::Prefix => word[length - 1],
                    AffixKind::Suffix => word[word.len() - length],
                };
                let Some(next) = trie.next(node, c) else {
                    break;
                };
                node = next;
            }
            for &affix in trie.affixes(node) {
                self.speller.spend(AFFIX_WORK)?;
                processor(length, affix)?;
            }
        }
        Ok(())
    }

    fn has_compatible_flags(&self, flag_set: FlagSetId, affix: AffixId) -> bool {
        let dictionary = self.dictionary;
        let affix = dictionary.affix(affix);
        dictionary.has_flag(flag_set, affix.flag)
            && !affix.special_flags.contains(SpecialFlag::NeedAffix)
            && !affix.special_flags.contains(SpecialFlag::Circumfix)
            && !affix.special_flags.contains(SpecialFlag::OnlyInCompound)
    }

    fn accepts_stem(&self, affix: AffixId, stem: &[char]) -> Checked<bool> {
        match self.dictionary.condition(self.dictionary.affix(affix)) {
            Some(condition) => condition.accepts_stem(stem, self.speller.time_limit),
            None => Ok(true),
        }
    }

    fn strip_length(&self, affix: AffixId) -> usize {
        self.dictionary.strip(self.dictionary.affix(affix)).len()
    }

    fn rank_by_similarity(
        &self,
        pattern: &Similarity<'_>,
        expanded: Vec<Weighted<'static>>,
    ) -> Checked<Vec<Weighted<'static>>> {
        let word = pattern.input;
        let factor = (10.0 - f64::from(self.dictionary.directives.max_diff)) / 5.0;
        let mut by_similarity = Vec::with_capacity(expanded.len());
        let mut lower = Vec::new();
        for Weighted { score, word: guess } in expanded {
            self.speller.spend(word.len() * guess.len())?;
            lower.clear();
            lower.extend(guess.iter().map(|&c| self.dictionary.case_fold(c)));
            if lower == word {
                by_similarity.push(Weighted {
                    score: score + 2000,
                    word: guess,
                });
                break;
            }
            let re = pattern.any_mismatch(2, &lower, true)
                + Similarity::new(&lower).any_mismatch(2, word, true);
            let is_different = f64::from(re) < f64::from(to_i32(word.len() + lower.len())) * factor;
            let score = 2 * pattern.lcs(&lower) - to_i32(word.len().abs_diff(lower.len()))
                + common_character_position_score(word, &lower)
                + to_i32(common_prefix(word, &lower))
                + pattern.any_mismatch(4, &lower, false)
                + re
                + if is_different { -1000 } else { 0 };
            by_similarity.push(Weighted { score, word: guess });
        }
        by_similarity.sort_unstable();
        Ok(by_similarity)
    }

    fn most_relevant_suggestions(
        &self,
        by_similarity: Vec<Weighted<'_>>,
        previous: &Suggestions,
    ) -> Checked<Vec<Vec<char>>> {
        let mut result: Vec<Vec<char>> = Vec::new();
        let mut has_excellent = false;
        for Weighted { score, word } in by_similarity {
            if score > 1000 {
                has_excellent = true;
            } else if has_excellent {
                // Leave only excellent suggestions, if any.
                break;
            }
            let is_bad = score < -100;
            // Keep the best n-gram suggestions, unless in ONLYMAXDIFF mode.
            if is_bad && (!result.is_empty() || self.dictionary.directives.only_max_diff) {
                break;
            }
            let contains = |other: &[char]| find(&word, other, 0).is_some();
            if !previous.iter().any(|suggestion| contains(&suggestion.raw))
                && !result.iter().any(|other| contains(other))
                && self.speller.check_word(&word)?
            {
                result.push(word.into_owned());
                if to_i32(result.len()) >= self.dictionary.directives.max_ngram_suggestions {
                    break;
                }
            }
            if is_bad {
                break;
            }
        }
        Ok(result)
    }
}

/// The score of a root with the given number of common trigrams, or nothing if the
/// words have no characters in common.
fn root_score(word: &[char], root: &[char], trigram_score: i32) -> Option<i32> {
    (trigram_score != 0).then(|| {
        trigram_score + to_i32(common_prefix(word, root))
            - longer_worse_penalty(word.len(), root.len())
    })
}

/// The first [`MAX_WORDS`] different words in insertion order.
#[derive(Default)]
struct OrderedWords {
    words: Vec<Vec<char>>,
}

impl OrderedWords {
    fn add(&mut self, word: Vec<char>) {
        if self.words.len() < MAX_WORDS && !self.words.contains(&word) {
            self.words.push(word);
        }
    }
}

fn to_i32(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// Finds a minimum threshold for a passable suggestion: mangles the original word in
/// three different ways and scores the results.
fn calculate_threshold(pattern: &Similarity<'_>) -> i32 {
    let word = pattern.input;
    let sum: i32 = (1..4)
        .map(|start| {
            let mut mangled = word.to_vec();
            for c in mangled.iter_mut().skip(start).step_by(4) {
                *c = '*';
            }
            pattern.any_mismatch(word.len(), &mangled, false)
        })
        .sum();
    sum / 3 - 1
}

/// Generates an n-gram score comparing two words.
pub(crate) fn ngram_score(n: usize, first: &[char], second: &[char], weighted: bool) -> i32 {
    let length = first.len();
    let mut score = 0;
    // Where to look for the substring that starts at each position, or `None` if a
    // shorter one was not found.
    let mut last_starts = vec![Some(0); length];
    for size in 1..=n.min(length) {
        let mut found = 0;
        for start in 0..=length - size {
            if let Some(from) = last_starts[start] {
                last_starts[start] = find(second, &first[start..start + size], from);
                if last_starts[start].is_some() {
                    found += 1;
                    continue;
                }
            }
            if weighted {
                found -= 1;
                if start == 0 || start == length - size {
                    // Side weight.
                    found -= 1;
                }
            }
        }
        score += found;
        if found < 2 && !weighted {
            break;
        }
    }
    score
}

/// The `NGRAM_LONGER_WORSE` flag in Hunspell.
pub(crate) fn longer_worse_penalty(first: usize, second: usize) -> i32 {
    to_i32(second.saturating_sub(first).saturating_sub(2))
}

/// Reuse the input's character positions across all expanded guesses.
/// Bit i denotes a match ending at input position i.
struct Similarity<'a> {
    input: &'a [char],
    positions: Option<[u32; 256]>,
}

impl<'a> Similarity<'a> {
    fn new(input: &'a [char]) -> Self {
        let positions = (input.len() <= 32)
            .then(|| {
                let mut table = [0u32; 256];
                for (i, &c) in input.iter().enumerate() {
                    *table.get_mut(c as usize)? |= 1 << i;
                }
                Some(table)
            })
            .flatten();
        Self { input, positions }
    }

    fn score(&self, n: usize, other: &[char], weighted: bool) -> i32 {
        let mut rows = [0u32; 32];
        let (Some(table), Some(rows)) = (&self.positions, rows.get_mut(..other.len())) else {
            return ngram_score(n, self.input, other, weighted);
        };
        let mut ends = 0;
        for (row, &c) in rows.iter_mut().zip(other) {
            *row = table.get(c as usize).copied().unwrap_or(0);
            ends |= *row;
        }
        let length = self.input.len();
        let mut score = 0;
        for size in 1..=n.min(length) {
            let hits = ends.count_ones().cast_signed();
            score += hits;
            if weighted {
                // A missing substring costs one, with a second penalty at
                // either edge. A whole-word miss has just one edge penalty.
                score -= to_i32(length - size + 1) - hits;
                score -= i32::from(ends & (1 << (size - 1)) == 0);
                if size < length {
                    score -= i32::from(ends & (1 << (length - 1)) == 0);
                }
            } else if hits < 2 {
                break;
            }
            if size == n {
                break;
            }
            // Two overlapping matches of length k make a match of length k+1.
            // OR across candidate positions to count each input occurrence once.
            let mut previous = 0;
            ends = 0;
            for row in rows.iter_mut() {
                let current = *row;
                *row &= previous << 1;
                previous = current;
                ends |= *row;
            }
        }
        score
    }

    fn any_mismatch(&self, n: usize, other: &[char], weighted: bool) -> i32 {
        let penalty = other.len().abs_diff(self.input.len()).saturating_sub(2);
        self.score(n, other, weighted) - to_i32(penalty)
    }

    fn lcs(&self, other: &[char]) -> i32 {
        let Some(table) = &self.positions else {
            return longest_common_subsequence(self.input, other);
        };
        // Bits mark where the dynamic programming row increases by one.
        // Subtraction selects the first available match in each interval.
        let mut row = 0u32;
        for &c in other {
            let choices = row | table.get(c as usize).copied().unwrap_or(0);
            row = choices & !choices.wrapping_sub((row << 1) | 1);
        }
        row.count_ones().cast_signed()
    }
}

fn longest_common_subsequence(first: &[char], second: &[char]) -> i32 {
    let mut lengths = vec![0; second.len() + 1];
    for a in first {
        let mut previous = 0;
        for (index, b) in second.iter().enumerate() {
            let current = lengths[index + 1];
            lengths[index + 1] = if a == b {
                previous + 1
            } else {
                current.max(lengths[index])
            };
            previous = current;
        }
    }
    lengths[second.len()]
}

fn common_character_position_score(first: &[char], second: &[char]) -> i32 {
    let mut differences = first
        .iter()
        .zip(second)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(index, _)| index);
    let (i, j) = (differences.next(), differences.next());
    let is_pair = differences.next().is_none();
    let has_common = first.iter().zip(second).any(|(a, b)| a == b);
    let is_swap = match (i, j) {
        (Some(i), Some(j)) if is_pair && first.len() == second.len() => {
            first[i] == second[j] && first[j] == second[i]
        }
        _ => false,
    };
    i32::from(has_common) + if is_swap { 10 } else { 0 }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{GeneratingSuggester, Similarity, longest_common_subsequence, ngram_score};
    use crate::hunspell::Hunspell;
    use crate::loading::{ImportOptions, load};
    use crate::suggestible_entry_cache::SuggestibleEntryCache;
    use crate::word_case::WordCase;

    proptest! {
        // If there are too many entries, the last ones can be homonyms. The index has to
        // leave out the same of them as a visit of all entries.
        #[test]
        fn index_finds_the_same_roots(
            entries in prop::collection::vec("[Aab][abü]{0,4}/[A-F]", 100..500),
            word in "[abcü]{1,6}",
            language in "(LANG de\n)?",
        ) {
            let words = format!("{}\n{}\n", entries.len(), entries.join("\n"));
            let affix = format!("SET UTF-8\n{language}");
            let options = ImportOptions::default();
            let dictionary = match load(affix.as_bytes(), &[words.as_bytes()], options) {
                // Java's hash is a polynomial in 31. If the size of the hash table is a
                // multiple of it, words with the same last letter collide, and with so few
                // letters there can be more of them than Lucene allows.
                Err(error) if error.to_string().contains("Too many hash collisions") => {
                    return Err(TestCaseError::reject("too many hash collisions"));
                }
                result => result.unwrap(),
            };
            let speller = Hunspell::new(&dictionary);
            let word = crate::to_chars(&word);
            let scanned = SuggestibleEntryCache::new(&dictionary);
            let mut indexed = SuggestibleEntryCache::new(&dictionary);
            indexed.index(&dictionary, 1);
            let [expected, actual] = [&scanned, &indexed].map(|cache| {
                let mut roots: Vec<_> = GeneratingSuggester::new(&speller, Some(cache))
                    .find_similar_dictionary_entries(&word, WordCase::Lower)
                    .unwrap()
                    .into_iter()
                    .map(|root| (root.weighted, root.flag_set.0))
                    .collect();
                roots.sort_unstable();
                roots
            });
            prop_assert_eq!(actual, expected);
        }
    }

    #[test]
    fn similarity_matches_scalar_scores() {
        // Exhaust short repeated and overlapping substrings, then exercise
        // both sides of the mask width and alphabet limits.
        let mut words: Vec<Vec<char>> = (1u32..64)
            .map(|bits| {
                (0..bits.ilog2())
                    .map(|i| if bits & (1 << i) == 0 { 'a' } else { 'b' })
                    .collect()
            })
            .collect();
        for len in 31..=33 {
            words.push(vec!['a'; len]);
            words.push("ab".chars().cycle().take(len).collect());
        }
        for word in ["aÿ\0b", "bĀa", "größer", "東京"] {
            words.push(word.chars().collect());
        }
        for first in &words {
            let pattern = Similarity::new(first);
            for second in &words {
                assert_eq!(
                    pattern.lcs(second),
                    longest_common_subsequence(first, second)
                );
                for n in [0, 1, 2, 4, first.len(), first.len() + 1] {
                    for weighted in [false, true] {
                        assert_eq!(
                            pattern.score(n, second, weighted),
                            ngram_score(n, first, second, weighted),
                            "{first:?} vs {second:?}, n={n}, weighted={weighted}"
                        );
                    }
                }
            }
        }
    }
}
