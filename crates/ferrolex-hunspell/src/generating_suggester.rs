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

use crate::affix_condition::{AffixCondition, AffixKind};
use crate::affix_trie::AffixNode;
use crate::chars::is_upper;
use crate::dictionary::Dictionary;
use crate::flag_enumerator::FlagSetId;
use crate::flags::{Flag, SpecialFlag};
use crate::hunspell::{Hunspell, find};
use crate::priority_queue::PriorityQueue;
use crate::suggestible_entry_cache::{CachedEntry, EntrySearch, SuggestibleEntryCache};
use crate::suggestion::Suggestions;
use crate::timeout::Checked;
use crate::trigram_scorer::TrigramScorer;
use crate::word_case::WordCase;
use crate::word_storage::common_prefix;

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

/// The best roots of a search with an index.
struct ReachableRoots<'w> {
    roots: Vec<WeightedRoot<'w>>,
    /// The next ones, if there is a place for some of them but not for all.
    homonyms: Vec<WeightedRoot<'w>>,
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

    /// Adds the homonyms of a root if they are good enough.
    fn consider(
        &mut self,
        score: i32,
        root: &[char],
        flag_sets: impl Iterator<Item = FlagSetId>,
        word: impl Fn() -> Cow<'w, [char]>,
    ) {
        if self.are_better_than(score, root) {
            return;
        }
        for flag_set in flag_sets {
            self.queue.push(WeightedRoot {
                weighted: Weighted {
                    score,
                    word: word(),
                },
                flag_set,
            });
            if self.queue.len() > MAX_ROOTS {
                self.queue.pop();
            }
        }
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
        let dictionary = self.dictionary;
        // Otherwise a common prefix would not mean that there are common letters.
        debug_assert!(word.iter().all(|&c| dictionary.case_fold(c) == c));
        let ignore_title_case =
            original_case == WordCase::Lower && !dictionary.directives.has_language(&["de"]);
        let scorer = TrigramScorer::new(word);
        let min_length = word.len().saturating_sub(MAX_ROOT_LENGTH_DIFF).max(1);
        let max_length = word.len() + MAX_ROOT_LENGTH_DIFF;
        let best = if let Some(cache) = self.entry_cache {
            let mut search = cache.search(&scorer, min_length, max_length, ignore_title_case);
            let minimum = search.reachable_score(MAX_ROOTS);
            if minimum > 0
                && let Some(best) = self.collect_reachable_roots(&scorer, &search, minimum)?
                && let Some(suggestions) =
                    self.suggest_from_roots(word, &best.roots, &best.homonyms, previous)?
            {
                return Ok(suggestions);
            }
            search.restore_order();
            self.collect_best_roots(&scorer, &search)?
        } else {
            self.scan_dictionary(&scorer, min_length, max_length, ignore_title_case)?
        };
        let suggestions = self.suggest_from_roots(word, &best.queue.into_vec(), &[], previous)?;
        Ok(suggestions.expect("no uncertain roots"))
    }

    /// Finds the best roots without a cache.
    fn scan_dictionary(
        &self,
        scorer: &TrigramScorer<'_>,
        min_length: usize,
        max_length: usize,
        ignore_title_case: bool,
    ) -> Checked<BestRoots<'s>> {
        let dictionary = self.dictionary;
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
                let Some(score) = root_score(scorer.word, entry.root, scorer.score(lower)) else {
                    return Ok(());
                };
                // With morphological data, Lucene looks at every second homonym only.
                let forms = entry.forms.iter().step_by(dictionary.form_step());
                let flag_sets = forms.map(|form| form.flag_set);
                best.consider(score, entry.root, flag_sets, || {
                    Cow::Owned(entry.root.to_vec())
                });
                Ok(())
            })?;
        Ok(best)
    }

    /// Only some of the homonyms have a place among the best roots. Which of them Lucene
    /// keeps depends on all roots that it has seen. Returns nothing if that can change the
    /// suggestions.
    fn suggest_from_roots(
        &self,
        word: &[char],
        roots: &[WeightedRoot<'_>],
        homonyms: &[WeightedRoot<'_>],
        previous: &Suggestions,
    ) -> Checked<Option<Vec<Vec<char>>>> {
        let pattern = Similarity::new(word);
        let mut expanded = self.expand_roots(&pattern, roots)?;
        let mut uncertain = Vec::new();
        if !homonyms.is_empty() {
            uncertain = self.expand_roots(&pattern, homonyms)?;
            uncertain.retain(|guess| expanded.binary_search(guess).is_err());
            if expanded.len() + uncertain.len() > MAX_GUESSES {
                return Ok(None);
            }
            expanded.extend(uncertain.iter().cloned());
            expanded.sort_unstable();
        }
        expanded.truncate(MAX_GUESSES);
        let by_similarity = self.rank_by_similarity(&pattern, expanded)?;
        self.most_relevant_suggestions(by_similarity, &uncertain, previous)
    }

    /// Finds the best roots among those with at least the minimum score, or nothing if
    /// there are too few of them.
    fn collect_reachable_roots(
        &self,
        scorer: &TrigramScorer<'_>,
        search: &EntrySearch<'s, '_>,
        minimum: i32,
    ) -> Checked<Option<ReachableRoots<'s>>> {
        let mut roots = Vec::with_capacity(2 * MAX_ROOTS);
        search.process_words(minimum, |entry| {
            self.speller.spend(1 + SCORING_WORK)?;
            if let Some(score) = self.score(scorer, &entry).filter(|&score| score >= minimum) {
                roots.extend(entry.flag_sets.iter().map(|&flag_set| WeightedRoot {
                    weighted: Weighted {
                        score,
                        word: Cow::Borrowed(entry.root),
                    },
                    flag_set,
                }));
            }
            Ok(minimum)
        })?;
        if roots.len() < MAX_ROOTS {
            return Ok(None);
        }
        let by_rank = |a: &WeightedRoot<'_>, b: &WeightedRoot<'_>| a.weighted.cmp(&b.weighted);
        let (_, worst, others) = roots.select_nth_unstable_by(MAX_ROOTS - 1, by_rank);
        let mut homonyms = Vec::new();
        if others.iter().any(|root| root.weighted == worst.weighted) {
            let worst = worst.weighted.clone();
            homonyms.extend(roots.extract_if(.., |root| root.weighted == worst));
            roots.retain(|root| root.weighted < worst);
        } else {
            roots.truncate(MAX_ROOTS);
        }
        Ok(Some(ReachableRoots { roots, homonyms }))
    }

    /// Visits the entries in the order of the dictionary, like Lucene.
    fn collect_best_roots(
        &self,
        scorer: &TrigramScorer<'_>,
        search: &EntrySearch<'s, '_>,
    ) -> Checked<BestRoots<'s>> {
        let mut best = BestRoots::new();
        search.process_words(i32::MIN, |entry| {
            self.speller.spend(1)?;
            let floor = |best: &BestRoots<'_>| best.worst().map_or(i32::MIN, |worst| worst.score);
            if floor(&best) > entry.limit {
                return Ok(floor(&best));
            }
            self.speller.spend(SCORING_WORK)?;
            if let Some(score) = self.score(scorer, &entry) {
                best.consider(score, entry.root, entry.flag_sets.iter().copied(), || {
                    Cow::Borrowed(entry.root)
                });
            }
            Ok(floor(&best))
        })?;
        Ok(best)
    }

    fn score(&self, scorer: &TrigramScorer<'_>, entry: &CachedEntry<'_>) -> Option<i32> {
        if entry.is_exact {
            return Some(entry.limit);
        }
        let root = entry.root.iter().copied();
        let score = if entry.is_lower_case {
            scorer.score(root)
        } else {
            scorer.score(root.map(|c| self.dictionary.case_fold(c)))
        };
        root_score(scorer.word, entry.root, score)
    }

    fn expand_roots(
        &self,
        pattern: &Similarity<'_>,
        roots: &[WeightedRoot<'_>],
    ) -> Checked<Vec<Weighted<'static>>> {
        let misspelled = pattern.input;
        let threshold = calculate_threshold(pattern);
        let affixes = self.affixes_in(misspelled);
        let mut expanded = Vec::new();
        let mut guesses = OrderedWords::default();
        let mut lower = Vec::new();
        for root in roots {
            self.expand_root(&root.weighted.word, root.flag_set, &affixes, &mut guesses)?;
            for guess in guesses.words.drain(..) {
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
        Ok(expanded)
    }

    /// Finds all affixes at the start or end of the misspelled word that can change a
    /// root.
    fn affixes_in<'w>(&self, misspelled: &'w [char]) -> AffixesInWord<'s, 'w> {
        let mut suffixes = self.affixes_at(AffixKind::Suffix, misspelled);
        suffixes.retain(|suffix| suffix.can_be_last);
        AffixesInWord {
            suffixes,
            prefixes: self.affixes_at(AffixKind::Prefix, misspelled),
        }
    }

    fn affixes_at<'w>(&self, kind: AffixKind, word: &'w [char]) -> Vec<AffixInWord<'s, 'w>> {
        let dictionary = self.dictionary;
        let trie = dictionary.affix_trie(kind);
        let mut node = AffixNode::ROOT;
        let mut found = Vec::new();
        for length in 0..=word.len() {
            let text = match kind {
                AffixKind::Prefix => &word[..length],
                AffixKind::Suffix => &word[word.len() - length..],
            };
            let next = match kind {
                AffixKind::Prefix => text.last(),
                AffixKind::Suffix => text.first(),
            };
            if let Some(&c) = next {
                let Some(next) = trie.next(node, c) else {
                    break;
                };
                node = next;
            }
            found.extend(trie.affixes(node).iter().map(|&id| {
                let affix = dictionary.affix(id);
                let special_flags = affix.special_flags;
                AffixInWord {
                    text,
                    flag: affix.flag,
                    strip_length: dictionary.strip(affix).len(),
                    condition: dictionary.condition(affix),
                    is_cross_product: affix.is_cross_product,
                    can_be_last: !special_flags.contains(SpecialFlag::NeedAffix)
                        && !special_flags.contains(SpecialFlag::Circumfix)
                        && !special_flags.contains(SpecialFlag::OnlyInCompound),
                }
            }));
        }
        found
    }

    /// Applies the affixes to a root that also occur in the misspelled word. Only the
    /// first [`MAX_WORDS`] results are needed.
    fn expand_root(
        &self,
        root: &[char],
        flag_set: FlagSetId,
        affixes: &AffixesInWord<'_, '_>,
        result: &mut OrderedWords,
    ) -> Checked<()> {
        let dictionary = self.dictionary;
        if !dictionary.has_flag(flag_set, dictionary.directives.need_affix) {
            result.add(root.to_vec());
        }

        let mut cross_products = OrderedWords::default();
        for suffix in &affixes.suffixes {
            self.speller.spend(AFFIX_WORK)?;
            if dictionary.has_flag(flag_set, suffix.flag)
                && let Some(stem_length) = root.len().checked_sub(suffix.strip_length)
                && self.accepts_stem(suffix, &root[..stem_length])?
            {
                let with_suffix = [&root[..stem_length], suffix.text].concat();
                if suffix.is_cross_product && !affixes.prefixes.is_empty() {
                    cross_products.add(with_suffix.clone());
                }
                result.add(with_suffix);
            }
        }

        // Cross-product prefixes.
        for prefix in &affixes.prefixes {
            self.speller.spend(AFFIX_WORK)?;
            if !prefix.is_cross_product || !dictionary.has_flag(flag_set, prefix.flag) {
                continue;
            }
            for suffixed in &cross_products.words {
                self.speller.spend(AFFIX_WORK)?;
                if let Some(stem) = suffixed.get(prefix.strip_length..)
                    && self.accepts_stem(prefix, stem)?
                {
                    result.add([prefix.text, stem].concat());
                }
            }
        }

        // Pure prefixes.
        for prefix in &affixes.prefixes {
            self.speller.spend(AFFIX_WORK)?;
            if prefix.can_be_last
                && dictionary.has_flag(flag_set, prefix.flag)
                && let Some(stem) = root.get(prefix.strip_length..)
                && self.accepts_stem(prefix, stem)?
            {
                result.add([prefix.text, stem].concat());
            }
        }
        Ok(())
    }

    fn accepts_stem(&self, affix: &AffixInWord<'_, '_>, stem: &[char]) -> Checked<bool> {
        affix.condition.map_or(Ok(true), |condition| {
            condition.accepts_stem(stem, self.speller.time_limit)
        })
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
            let re = pattern.common_pairs(&lower);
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

    /// Returns nothing if the suggestions depend on an uncertain guess.
    fn most_relevant_suggestions(
        &self,
        by_similarity: Vec<Weighted<'_>>,
        uncertain: &[Weighted<'_>],
        previous: &Suggestions,
    ) -> Checked<Option<Vec<Vec<char>>>> {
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
            if uncertain.iter().any(|guess| guess.word == word) {
                return Ok(None);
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
        Ok(Some(result))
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

/// The affixes at the start and end of a misspelled word.
struct AffixesInWord<'d, 'w> {
    prefixes: Vec<AffixInWord<'d, 'w>>,
    suffixes: Vec<AffixInWord<'d, 'w>>,
}

/// An affix rule whose text is a part of a word.
struct AffixInWord<'d, 'w> {
    text: &'w [char],
    flag: Flag,
    strip_length: usize,
    condition: Option<&'d AffixCondition>,
    is_cross_product: bool,
    /// Whether the word is complete with this affix.
    can_be_last: bool,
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
            if weighted {
                score += weighted_score(size, length, ends);
            } else {
                let hits = ends.count_ones().cast_signed();
                score += hits;
                if hits < 2 {
                    break;
                }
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

    /// The weighted scores of letters and pairs of letters, in both directions.
    fn common_pairs(&self, other: &[char]) -> i32 {
        let (Some(table), 0..=32) = (&self.positions, other.len()) else {
            return self.any_mismatch(2, other, true)
                + Similarity::new(other).any_mismatch(2, self.input, true);
        };
        // The positions where a match of each size ends, in both words.
        let mut ends = [0u32; 2];
        let mut other_ends = [0u32; 2];
        let mut previous = 0;
        for (i, &c) in other.iter().enumerate() {
            let current = table.get(c as usize).copied().unwrap_or(0);
            for (size, matches) in [current, current & (previous << 1)].into_iter().enumerate() {
                ends[size] |= matches;
                other_ends[size] |= u32::from(matches != 0) << i;
            }
            previous = current;
        }
        let length = self.input.len();
        let score: i32 = (1..=2)
            .map(|size| {
                weighted_score(size, length, ends[size - 1])
                    + weighted_score(size, other.len(), other_ends[size - 1])
            })
            .sum();
        score - 2 * to_i32(other.len().abs_diff(length).saturating_sub(2))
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

/// The score for the substrings with the given size of a word with the given length, if
/// those that end at the given positions also occur in another word.
fn weighted_score(size: usize, length: usize, ends: u32) -> i32 {
    if size > length {
        return 0;
    }
    // A missing substring costs one, with a second penalty at either edge. A
    // whole-word miss has just one edge penalty.
    let is_missing = |position: usize| i32::from(ends & (1 << position) == 0);
    let last = if size < length {
        is_missing(length - 1)
    } else {
        0
    };
    2 * ends.count_ones().cast_signed() - to_i32(length - size + 1) - is_missing(size - 1) - last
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
    use std::collections::BTreeSet;
    use std::fmt::Write;

    use proptest::prelude::*;

    use super::{GeneratingSuggester, Similarity, longest_common_subsequence, ngram_score};
    use crate::dictionary::Dictionary;
    use crate::hunspell::Hunspell;
    use crate::loading::{ImportOptions, load};
    use crate::suggestible_entry_cache::SuggestibleEntryCache;
    use crate::suggestion::Suggestions;
    use crate::word_case::WordCase;

    proptest! {
        // If there are too many entries, the last ones can be homonyms. The index can leave
        // out others than a visit of all entries, but only if that changes no suggestion.
        // Most entries need an affix, so that the last ones matter.
        #[test]
        fn index_leads_to_the_same_suggestions(
            entries in prop::collection::vec(("[Aab][abü]{0,4}", 0..20_usize), 100..500),
            word in "[abcü]{1,6}",
            language in "(LANG de\n)?",
        ) {
            let mut words = format!("{}\n", entries.len());
            for (entry, flag) in entries {
                let flag = "ABCAE".chars().nth(flag).unwrap_or('D');
                writeln!(words, "{entry}/{flag}").unwrap();
            }
            let affix = format!(
                "SET UTF-8\n{language}SFX A Y 1\nSFX A 0 a .\nSFX B Y 1\nSFX B b ü b\n\
                 PFX C Y 1\nPFX C 0 b .\nNEEDAFFIX D\n"
            );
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
            let [expected, indexed] = suggest_with_cache_and_index(&dictionary, &word);
            prop_assert_eq!(indexed, expected);
        }
    }

    fn suggest_with_cache_and_index(dictionary: &Dictionary, word: &str) -> [Vec<Vec<char>>; 2] {
        let speller = Hunspell::new(dictionary);
        let scanned = SuggestibleEntryCache::new(dictionary);
        let mut indexed = SuggestibleEntryCache::new(dictionary);
        indexed.index(dictionary, 1);
        [&scanned, &indexed].map(|cache| {
            GeneratingSuggester::new(&speller, Some(cache))
                .suggest(
                    &crate::to_chars(word),
                    WordCase::Lower,
                    &Suggestions::default(),
                )
                .unwrap()
        })
    }

    #[test]
    fn index_keeps_the_same_one_of_two_homonyms() {
        // 99 entries are more similar to the word, but cannot stand alone. Only one of the
        // two homonyms has a place after them, and only one of them leads to a word. The
        // order of all entries decides which one it is, including those that are worse.
        let suggestions = (b'g'..b'n').map(|first| {
            let affix = "NEEDAFFIX D\nSFX A Y 1\nSFX A 0 x .\n";
            let mut words = String::from("200\nabcde/D\nabcde/DA\n");
            for i in 0..99 {
                let letter = |i: u8| char::from(first + i);
                let end = [letter(i / 10), letter(i % 10)].map(String::from).concat();
                writeln!(words, "abcdf{end}/D\nabc{end}/D").unwrap();
            }
            let options = ImportOptions::default();
            let dictionary = load(affix.as_bytes(), &[words.as_bytes()], options).unwrap();
            let [expected, indexed] = suggest_with_cache_and_index(&dictionary, "abcdfx");
            assert_eq!(indexed, expected);
            expected
        });
        let counts: BTreeSet<_> = suggestions.map(|words| words.len()).collect();
        assert_eq!(counts, BTreeSet::from([0, 1]));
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
                let backward = Similarity::new(second).any_mismatch(2, first, true);
                assert_eq!(
                    pattern.common_pairs(second),
                    pattern.any_mismatch(2, second, true) + backward,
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
