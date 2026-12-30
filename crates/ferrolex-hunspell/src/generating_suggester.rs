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

use std::cmp::Ordering;
use std::collections::BTreeSet;

use crate::affix_condition::AffixKind;
use crate::affix_trie::AffixNode;
use crate::chars::is_upper;
use crate::dictionary::{AffixId, Dictionary};
use crate::flag_enumerator::FlagSetId;
use crate::flags::SpecialFlag;
use crate::hunspell::{Hunspell, find};
use crate::priority_queue::PriorityQueue;
use crate::suggestible_entry_cache::SuggestibleEntryCache;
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
struct Weighted {
    score: i32,
    word: Vec<char>,
}

impl Weighted {
    /// Whether this ranks before another word with the given score.
    fn is_better(&self, score: i32, word: &[char]) -> bool {
        self.score > score || self.score == score && *self.word < *word
    }
}

impl Ord for Weighted {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .score
            .cmp(&self.score)
            .then_with(|| self.word.cmp(&other.word))
    }
}

impl PartialOrd for Weighted {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug)]
struct WeightedRoot {
    weighted: Weighted,
    flag_set: FlagSetId,
}

/// Keeps the [`MAX_ROOTS`] best roots.
struct BestRoots {
    /// The worst element comes first.
    queue: PriorityQueue<WeightedRoot, fn(&WeightedRoot, &WeightedRoot) -> bool>,
}

impl BestRoots {
    fn new() -> Self {
        Self {
            queue: PriorityQueue::new(|a, b| a.weighted > b.weighted),
        }
    }

    /// The worst of the roots, if there are enough of them.
    fn worst(&self) -> Option<&Weighted> {
        self.queue
            .peek()
            .filter(|_| self.queue.len() == MAX_ROOTS)
            .map(|root| &root.weighted)
    }

    fn are_better_than(&self, score: i32, word: &[char]) -> bool {
        self.worst()
            .is_some_and(|worst| worst.is_better(score, word))
    }

    fn push(&mut self, root: WeightedRoot) {
        self.queue.push(root);
        if self.queue.len() > MAX_ROOTS {
            self.queue.pop();
        }
    }

    fn into_sorted(self) -> Vec<WeightedRoot> {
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
    ) -> Checked<Vec<WeightedRoot>> {
        let dictionary = self.dictionary;
        let ignore_title_case =
            original_case == WordCase::Lower && !dictionary.directives.has_language(&["de"]);
        let scorer = TrigramScorer::new(word);
        let form_step = dictionary.form_step();
        let mut best = BestRoots::new();
        let consider =
            |best: &mut BestRoots, root: &[char], score: i32, forms: Forms<'_>| -> Checked<()> {
                if score == 0 {
                    // No common characters at all, do not suggest this root.
                    return Ok(());
                }
                let score = score + to_i32(common_prefix(word, root))
                    - longer_worse_penalty(word.len(), root.len());
                if best.are_better_than(score, root) {
                    return Ok(());
                }
                // With morphological data, Lucene looks at every second homonym only.
                for form in forms.iter().step_by(form_step) {
                    best.push(WeightedRoot {
                        weighted: Weighted {
                            score,
                            word: root.to_vec(),
                        },
                        flag_set: form.flag_set,
                    });
                }
                Ok(())
            };

        let min_length = word.len().saturating_sub(MAX_ROOT_LENGTH_DIFF).max(1);
        let max_length = word.len() + MAX_ROOT_LENGTH_DIFF;
        if let Some(cache) = self.entry_cache {
            cache.process_words(dictionary, &scorer, min_length, max_length, |entry| {
                self.speller.spend(1)?;
                let limit = entry.limit - longer_worse_penalty(word.len(), entry.root.len());
                if best.worst().is_some_and(|worst| worst.score > limit)
                    || ignore_title_case && entry.has_title_case
                {
                    return Ok(best.worst().map_or(0, |w| w.score));
                }
                self.speller.spend(SCORING_WORK)?;
                let root = entry.root.iter().copied();
                let score = if let Some(score) = entry.score {
                    score
                } else if entry.is_lower_case {
                    scorer.score(root)
                } else {
                    scorer.score(root.map(|c| dictionary.case_fold(c)))
                };
                consider(&mut best, entry.root, score, entry.forms)?;
                Ok(best.worst().map_or(0, |w| w.score))
            })?;
        } else {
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
                    consider(&mut best, entry.root, scorer.score(lower), entry.forms)
                })?;
        }
        Ok(best.into_sorted())
    }

    fn expand_roots(
        &self,
        pattern: &Similarity<'_>,
        roots: &[WeightedRoot],
    ) -> Checked<Vec<Weighted>> {
        let misspelled = pattern.input;
        let threshold = calculate_threshold(pattern);
        let mut expanded = BTreeSet::new();
        for root in roots {
            for guess in self.expand_root(&root.weighted.word, root.flag_set, misspelled)? {
                self.speller.spend(misspelled.len() * guess.len())?;
                let lower = self.dictionary.to_lower_case(&guess);
                let score = pattern.any_mismatch(misspelled.len(), &lower, false)
                    + to_i32(common_prefix(misspelled, &guess));
                if score > threshold {
                    expanded.insert(Weighted { score, word: guess });
                }
            }
        }
        Ok(expanded.into_iter().take(MAX_GUESSES).collect())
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
        expanded: Vec<Weighted>,
    ) -> Checked<BTreeSet<Weighted>> {
        let word = pattern.input;
        let factor = (10.0 - f64::from(self.dictionary.directives.max_diff)) / 5.0;
        let mut by_similarity = BTreeSet::new();
        for Weighted { score, word: guess } in expanded {
            self.speller.spend(word.len() * guess.len())?;
            let lower = self.dictionary.to_lower_case(&guess);
            if lower == word {
                by_similarity.insert(Weighted {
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
            by_similarity.insert(Weighted { score, word: guess });
        }
        Ok(by_similarity)
    }

    fn most_relevant_suggestions(
        &self,
        by_similarity: BTreeSet<Weighted>,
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
                result.push(word);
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
fn longer_worse_penalty(first: usize, second: usize) -> i32 {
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
    let differences: Vec<usize> = first
        .iter()
        .zip(second)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(index, _)| index)
        .collect();
    let has_common = differences.len() < first.len().min(second.len());
    let is_swap = match differences[..] {
        [i, j] => first.len() == second.len() && first[i] == second[j] && first[j] == second[i],
        _ => false,
    };
    i32::from(has_common) + if is_swap { 10 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::{Similarity, longest_common_subsequence, ngram_score};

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
