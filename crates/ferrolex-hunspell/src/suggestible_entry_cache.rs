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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/SuggestibleEntryCache.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! A faster representation of the entries that can be suggested.

mod scores;

use std::convert::Infallible;
use std::ops::Range;
use std::sync::{Mutex, PoisonError};

use rustc_hash::FxHashMap;

use crate::MAX_GROWTH;
use crate::char_set::CharSet;
use crate::chars::is_upper;
use crate::dictionary::Dictionary;
use crate::flag_enumerator::FlagSetId;
use crate::generating_suggester::{MAX_ROOT_LENGTH_DIFF, longer_worse_penalty};
use crate::ranking::background;
use crate::suggester::MAX_WORD_LENGTH;
use crate::trigram_scorer::{LANES, TrigramScorer};
use crate::word_case::WordCase;

use scores::{BLOCK, Bits, GROUP, Scores, add_rows, set_bit, survivors};

/// Longer entries are never similar to a word that gets suggestions.
const MAX_LENGTH: usize = MAX_WORD_LENGTH + MAX_GROWTH + MAX_ROOT_LENGTH_DIFF;

/// Alphabets with more grams would need too much memory.
const MAX_GRAMS: usize = 32768;

/// A cache for more efficient iteration over the entries of the word storage that
/// can be used for suggestions. The words are stored in plain contiguous arrays
/// with no compression, grouped by their length.
#[derive(Debug, Default)]
pub(crate) struct SuggestibleEntryCache {
    /// The index is the length of the words.
    sections: Vec<Section>,
}

#[derive(Debug, Default)]
struct Section {
    /// The words one after another, in the order of the dictionary, or sorted if there
    /// is an index.
    roots: Vec<char>,
    /// The characters of each word in lower case.
    char_sets: Vec<CharSet>,
    entries: Vec<EntryData>,
    /// The flags of all homonyms.
    flag_sets: Vec<FlagSetId>,
    index: Option<Index>,
}

/// Knows for a section which of its words contain a text. The words are sorted, so
/// that those with a common beginning are next to each other.
#[derive(Debug)]
struct Index {
    grams: FxHashMap<u64, Row>,
    /// The rows of the frequent grams, one after another.
    bits: Box<[Bits]>,
    /// The words that contain each of the rare grams, one list after another.
    postings: Box<[u16]>,
    /// The words that start with each letter and pair of letters, separately for those
    /// with and without title case.
    beginnings: FxHashMap<(bool, u64), Range<u32>>,
    /// Where the words in title case start. They come after all others.
    title_start: usize,
    /// For each word in the order of the dictionary, where it is now.
    dictionary_order: Box<[u16]>,
}

/// The words that contain a gram.
#[derive(Debug)]
enum Row {
    /// Where the row with a bit for each word starts.
    Dense(u32),
    /// A part of the postings.
    Sparse(Range<u32>),
}

#[derive(Clone, Debug)]
struct EntryData {
    has_title_case: bool,
    is_lower_case: bool,
    /// A part of the flag sets of the section.
    flag_sets: Range<u32>,
}

/// An entry of the [`SuggestibleEntryCache`].
pub(crate) struct CachedEntry<'c> {
    pub(crate) root: &'c [char],
    /// An upper bound for the score.
    pub(crate) limit: i32,
    /// Whether the bound is the score.
    pub(crate) is_exact: bool,
    pub(crate) is_lower_case: bool,
    /// The flags of each homonym.
    pub(crate) flag_sets: &'c [FlagSetId],
}

// One Unicode scalar plus one fits in 21 bits. Nonzero digits preserve
// leading NULs and distinguish different lengths without allocating keys.
fn grams(word: &[char]) -> impl Iterator<Item = u64> {
    (1..=3).flat_map(move |n| word.windows(n).map(gram))
}

fn gram(text: &[char]) -> u64 {
    text.iter()
        .fold(0, |key, &c| (key << 21) | (u64::from(c) + 1))
}

/// Longer words are too few to be worth an index. The limit also keeps all scores
/// within a byte.
const MAX_INDEXED_LENGTH: usize = 24;

/// How many threads index the words. Eight did not load a dictionary any faster.
const INDEXERS: usize = 4;

impl Section {
    /// Sorts and indexes the words. Leaves unusually diverse alphabets to the scanner.
    fn index(&mut self, dictionary: &Dictionary, length: usize) {
        let count = self.entries.len();
        let root = |id: u16| &self.roots[usize::from(id) * length..][..length];
        let key = |id: u16| (self.entries[usize::from(id)].has_title_case, root(id));
        let mut sorted: Vec<u16> = (0..=u16::MAX).take(count).collect();
        sorted.sort_unstable_by(|&a, &b| key(a).cmp(&key(b)));

        // How many words contain each gram, and the grams of all words.
        let mut slots: FxHashMap<u64, u32> = FxHashMap::default();
        let mut counts: Vec<u32> = Vec::new();
        let mut last_ids: Vec<u16> = Vec::new();
        let mut hits: Vec<(u32, u16)> = Vec::new();
        let mut folded = Vec::with_capacity(length);
        for (id, &old) in (0..=u16::MAX).zip(&sorted) {
            folded.clear();
            folded.extend(root(old).iter().map(|&c| dictionary.case_fold(c)));
            for gram in grams(&folded) {
                let next = u32::try_from(counts.len()).expect("few grams");
                let slot = *slots.entry(gram).or_insert(next);
                if slot == next {
                    counts.push(0);
                    last_ids.push(0);
                }
                let at = slot as usize;
                if counts[at] == 0 || last_ids[at] != id {
                    counts[at] += 1;
                    last_ids[at] = id;
                    hits.push((slot, id));
                }
            }
            if counts.len() > MAX_GRAMS {
                return;
            }
        }

        // It is faster to add a bit for each word of the section than to look at more than
        // a few of the words one by one.
        let is_frequent = |hits: u32| hits as usize >= count.div_ceil(32);
        let row_length = count.div_ceil(GROUP);
        let mut size = 0;
        let mut bits = Vec::new();
        let mut rows: Vec<Row> = counts
            .iter()
            .map(|&hits| {
                if is_frequent(hits) {
                    let start = bits.len();
                    bits.resize(start + row_length, [0; BLOCK]);
                    return Row::Dense(u32::try_from(start).expect("few grams"));
                }
                // The end moves while the list is filled.
                let start = size;
                size += hits;
                Row::Sparse(start..start)
            })
            .collect();
        let mut postings = vec![0; size as usize].into_boxed_slice();
        for (slot, id) in hits {
            match &mut rows[slot as usize] {
                Row::Dense(start) => set_bit(&mut bits[*start as usize..], usize::from(id)),
                Row::Sparse(range) => {
                    postings[range.end as usize] = id;
                    range.end += 1;
                }
            }
        }
        let mut rows: Vec<_> = rows.into_iter().map(Some).collect();
        let grams = slots
            .into_iter()
            .filter_map(|(gram, slot)| Some((gram, rows[slot as usize].take()?)))
            .collect();

        let mut beginnings: FxHashMap<_, Range<u32>> = FxHashMap::default();
        for (id, &old) in (0..).zip(&sorted) {
            let (has_title_case, root) = key(old);
            for size in 1..=length.min(2) {
                let words = beginnings.entry((has_title_case, gram(&root[..size])));
                words.or_insert(id..id).end = id + 1;
            }
        }
        let mut dictionary_order = vec![0; count].into_boxed_slice();
        for (id, &old) in (0..=u16::MAX).zip(&sorted) {
            dictionary_order[usize::from(old)] = id;
        }
        let entries: Vec<_> = sorted
            .iter()
            .map(|&old| self.entries[usize::from(old)].clone())
            .collect();
        let char_sets = sorted.iter().map(|&old| self.char_sets[usize::from(old)]);
        self.char_sets = char_sets.collect();
        self.roots = sorted.iter().flat_map(|&old| root(old)).copied().collect();
        self.index = Some(Index {
            grams,
            bits: bits.into_boxed_slice(),
            postings,
            beginnings,
            title_start: entries.partition_point(|entry| !entry.has_title_case),
            dictionary_order,
        });
        self.entries = entries;
    }

    /// The trigram score plus the length of the common prefix for the first words.
    fn scores(&self, index: &Index, word: &[char], keys: &[u64], count: usize) -> Scores {
        let row_length = self.entries.len().div_ceil(GROUP);
        let mut blocks = vec![[0; BLOCK]; 8 * row_length];
        let scores = blocks.as_flattened_mut();
        let mut dense = Vec::with_capacity(keys.len());
        // Each occurrence in the query counts once if present anywhere in the root.
        for gram in keys {
            match index.grams.get(gram) {
                Some(&Row::Dense(start)) => dense.push(&index.bits[start as usize..][..row_length]),
                Some(Row::Sparse(range)) => {
                    let ids = &index.postings[range.start as usize..range.end as usize];
                    let (groups, rest) = ids.as_chunks();
                    for &[a, b, c, d] in groups {
                        scores[usize::from(a)] += 1;
                        scores[usize::from(b)] += 1;
                        scores[usize::from(c)] += 1;
                        scores[usize::from(d)] += 1;
                    }
                    for &id in rest {
                        scores[usize::from(id)] += 1;
                    }
                }
                None => {}
            }
        }
        blocks.truncate(8 * count.div_ceil(GROUP));
        add_rows(&mut blocks, &dense);
        let scores = blocks.as_flattened_mut();
        scores[count..].fill(0);

        let length = self.roots.len() / self.entries.len();
        for has_title_case in [false, true] {
            if has_title_case && count == index.title_start {
                break;
            }
            let mut range = 0..0;
            for (depth, &c) in word.iter().enumerate().take(length) {
                if depth < 2 {
                    let beginning = (has_title_case, gram(&word[..=depth]));
                    let words = index.beginnings.get(&beginning);
                    range = words.map_or(0..0, |words| words.start as usize..words.end as usize);
                } else {
                    let char_at = |id: usize| self.roots[id * length + depth];
                    range.start = partition_point(range.clone(), |id| char_at(id) < c);
                    range.end = partition_point(range.clone(), |id| char_at(id) == c);
                }
                if range.is_empty() {
                    break;
                }
                for score in &mut scores[range.clone()] {
                    *score += 1;
                }
            }
        }
        Scores::new(blocks)
    }
}

/// The first number in the range that does not satisfy the predicate.
fn partition_point(mut range: Range<usize>, predicate: impl Fn(usize) -> bool) -> usize {
    while !range.is_empty() {
        let middle = usize::midpoint(range.start, range.end);
        if predicate(middle) {
            range.start = middle + 1;
        } else {
            range.end = middle;
        }
    }
    range.start
}

impl SuggestibleEntryCache {
    pub(crate) fn new(dictionary: &Dictionary) -> Self {
        let mut sections: Vec<Section> = Vec::new();
        let Ok(()) = dictionary
            .words
            .process_words(1, MAX_LENGTH, true, |entry| {
                let length = entry.root.len();
                if sections.len() <= length {
                    sections.resize_with(length + 1, Section::default);
                }
                let section = &mut sections[length];
                section.roots.extend_from_slice(entry.root);
                let lower_case_root = entry.root.iter().map(|&c| dictionary.case_fold(c));
                let is_lower_case = lower_case_root.clone().eq(entry.root.iter().copied());
                section.char_sets.push(CharSet::of(lower_case_root));
                // With morphological data, Lucene looks at every second homonym only.
                let forms = entry.forms.iter().step_by(dictionary.form_step());
                let position = |section: &Section| {
                    u32::try_from(section.flag_sets.len()).expect("fewer than 2^32 homonyms")
                };
                let start = position(section);
                section.flag_sets.extend(forms.map(|form| form.flag_set));
                section.entries.push(EntryData {
                    has_title_case: is_upper(entry.root[0])
                        && WordCase::of(entry.root) == WordCase::Title,
                    is_lower_case,
                    flag_sets: start..position(section),
                });
                Ok::<_, Infallible>(())
            });
        Self { sections }
    }

    /// Index common lengths in ranked bundles, if there are enough words. Fall back to
    /// the scanner for large sections or unusually diverse alphabets.
    pub(crate) fn index(&mut self, dictionary: &Dictionary, min_words: usize, use_threads: bool) {
        let indexed_sizes = min_words..=usize::from(u16::MAX) + 1;
        let lengths = self.sections.iter_mut().enumerate().skip(1);
        let mut waiting: Vec<_> = lengths
            .take(MAX_INDEXED_LENGTH)
            .filter(|(_, section)| indexed_sizes.contains(&section.entries.len()))
            .collect();
        // Each thread takes the largest section that is left, which is the last one.
        waiting.sort_unstable_by_key(|(_, section)| section.roots.len());
        let waiting = Mutex::new(waiting);
        let next = || waiting.lock().unwrap_or_else(PoisonError::into_inner).pop();
        let index_sections = || {
            while let Some((length, section)) = next() {
                section.index(dictionary, length);
            }
        };
        std::thread::scope(|scope| {
            let workers = [(); INDEXERS].map(|()| background(scope, use_threads, index_sections));
            for finish in workers {
                finish();
            }
        });
    }

    /// Compares a word with the entries whose lengths are in the range, both ends
    /// inclusive.
    pub(crate) fn search<'c, 'w>(
        &'c self,
        scorer: &'w TrigramScorer<'w>,
        min_length: usize,
        max_length: usize,
        ignore_title_case: bool,
    ) -> EntrySearch<'c, 'w> {
        let word = scorer.word;
        let keys: Vec<u64> = grams(word).collect();
        let sections = self
            .sections
            .iter()
            .enumerate()
            .take(max_length.saturating_add(1))
            .skip(min_length.max(1))
            .map(|(length, section)| {
                // At most 64 + 63 + 62 hits and 24 prefix points. Words that are longer
                // than that have no similar words with an index.
                let index = section.index.as_ref().filter(|_| word.len() <= 64);
                let count = index
                    .filter(|_| ignore_title_case)
                    .map_or(section.entries.len(), |index| index.title_start);
                SectionSearch {
                    length,
                    section,
                    penalty: longer_worse_penalty(word.len(), length),
                    count,
                    scores: index.map(|index| section.scores(index, word, &keys, count)),
                    order: None,
                }
            })
            .collect();
        EntrySearch {
            scorer,
            ignore_title_case,
            sections,
        }
    }
}

/// The comparison of one word with the entries of the [`SuggestibleEntryCache`].
pub(crate) struct EntrySearch<'c, 'w> {
    scorer: &'w TrigramScorer<'w>,
    ignore_title_case: bool,
    sections: Vec<SectionSearch<'c>>,
}

struct SectionSearch<'c> {
    length: usize,
    section: &'c Section,
    /// What the length costs each entry.
    penalty: i32,
    /// How many of the entries are compared.
    count: usize,
    /// If the section has an index, the scores of the entries before the penalty.
    scores: Option<Scores>,
    /// The entries that the scores belong to, if that is not simply the same order.
    order: Option<&'c [u16]>,
}

impl<'c> EntrySearch<'c, '_> {
    /// The best score that at least `count` indexed entries reach, or 0. A collector
    /// that starts with it skips almost everything else.
    pub(crate) fn reachable_score(&self, count: usize) -> i32 {
        let reaching = |score: i32| -> usize {
            let sections = self.sections.iter();
            sections
                .filter_map(|search| {
                    let minimum = u8::try_from(score + search.penalty).unwrap_or(u8::MAX);
                    Some(search.scores.as_ref()?.count_reaching(minimum))
                })
                .sum()
        };
        // A word has at most as many grams of each size as characters.
        let longest = i32::try_from(self.scorer.word.len()).unwrap_or(i32::MAX);
        let (mut reached, mut missed) = (0, longest.saturating_mul(4).saturating_add(1));
        while missed - reached > 1 {
            let middle = i32::midpoint(reached, missed);
            if reaching(middle) >= count {
                reached = middle;
            } else {
                missed = middle;
            }
        }
        reached
    }

    /// Lets the entries be visited in the order of the dictionary.
    pub(crate) fn restore_order(&mut self) {
        for search in &mut self.sections {
            if let (Some(scores), Some(index)) = (&mut search.scores, &search.section.index) {
                let old = scores.blocks.as_flattened();
                let score_of = |id: u16| old.get(usize::from(id)).copied().unwrap_or(0);
                let mut blocks = vec![[0; BLOCK]; index.dictionary_order.len().div_ceil(BLOCK)];
                let reordered = blocks.as_flattened_mut().iter_mut();
                for (score, &id) in reordered.zip(&index.dictionary_order) {
                    *score = score_of(id);
                }
                *scores = Scores::new(blocks);
                search.order = Some(&index.dictionary_order);
            }
        }
    }

    /// Visits the entries. The processor returns a nondecreasing score floor that
    /// begins with `minimum`. Entries strictly below it may be skipped.
    pub(crate) fn process_words<E>(
        &self,
        mut minimum: i32,
        mut processor: impl FnMut(CachedEntry<'c>) -> Result<i32, E>,
    ) -> Result<(), E> {
        for search in &self.sections {
            let section = search.section;
            let length = search.length;
            let mut visit = |id: usize, limit: i32, is_exact: bool| {
                let entry = &section.entries[id];
                let root = &section.roots[id * length..][..length];
                processor(CachedEntry {
                    root,
                    limit: limit - search.penalty,
                    is_exact,
                    is_lower_case: entry.is_lower_case,
                    flag_sets: &section.flag_sets
                        [entry.flag_sets.start as usize..entry.flag_sets.end as usize],
                })
            };
            if let Some(scores) = &search.scores {
                // Words without common letters have no score.
                let needed = |minimum: i32| minimum.saturating_add(search.penalty).max(1);
                for (block, &best) in scores.best.iter().enumerate() {
                    if i32::from(best) < needed(minimum) {
                        continue;
                    }
                    let (groups, _) = scores.blocks[block].as_chunks::<8>();
                    for (group, &lanes) in groups.iter().enumerate() {
                        let mut mask = survivors(lanes, needed(minimum));
                        while mask != 0 {
                            let lane = mask.trailing_zeros() as usize / 8;
                            mask &= mask - 1;
                            let position = block * BLOCK + group * 8 + lane;
                            let id = match search.order {
                                Some(order) => order.get(position).map(|&id| usize::from(id)),
                                None => Some(position),
                            };
                            if let Some(id) = id.filter(|&id| id < search.count) {
                                minimum = visit(id, i32::from(lanes[lane]), true)?;
                            }
                        }
                    }
                }
                continue;
            }
            let (blocks, tail) = section.char_sets.as_chunks::<LANES>();
            let limits = blocks
                .iter()
                .flat_map(|block| self.scorer.limits(block))
                .chain(tail.iter().map(|&set| self.scorer.limit(set)));
            for (id, limit) in limits.enumerate() {
                if limit.saturating_sub(search.penalty) >= minimum
                    && !(self.ignore_title_case && section.entries[id].has_title_case)
                {
                    minimum = visit(id, limit, false)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write;

    #[test]
    fn threads_build_the_same_index() {
        let mut words = String::from("900\n");
        for i in 0..900 {
            writeln!(words, "{}{i:03}", "word".repeat(1 + i % 5)).unwrap();
        }
        let loaded = crate::import(b"SET UTF-8\n", words.as_bytes()).expect("fixture");
        let dictionary = &loaded.dictionary;
        let [alone, with_threads] = [false, true].map(|use_threads| {
            let mut cache = SuggestibleEntryCache::new(dictionary);
            cache.index(dictionary, 1, use_threads);
            cache
        });
        let indexed = |section: &&Section| section.index.is_some();
        assert_eq!(alone.sections.iter().filter(indexed).count(), 5);
        assert_eq!(format!("{with_threads:?}"), format!("{alone:?}"));
    }

    #[test]
    fn indexed_scores_match_scanning_with_repetition_and_case_folding() {
        let mut words = String::from("300\n");
        for i in 0..300 {
            writeln!(words, "Äaaa{i:03}").unwrap();
        }
        let loaded = crate::import(b"SET UTF-8\n", words.as_bytes()).expect("fixture");
        let dictionary = &loaded.dictionary;
        let mut cache = SuggestibleEntryCache::new(dictionary);
        cache.index(dictionary, 256, false);
        let index = cache.sections[7].index.as_ref().expect("an index");
        assert!(!index.postings.is_empty());
        let mut rows = index.grams.values();
        assert!(rows.any(|row| matches!(row, Row::Dense(_))));
        for input in [
            "äaaa001",
            "Äaaa111",
            "aaaaaaa",
            "missing",
            &"a".repeat(64),
            &"a".repeat(65),
        ] {
            let word = crate::to_chars(input);
            let scorer = TrigramScorer::new(&word);
            let mut seen = 0;
            let search = cache.search(&scorer, 7, 7, false);
            let Ok(()) = search.process_words(0, |entry| {
                let expected = scorer.score(entry.root.iter().map(|&c| dictionary.case_fold(c)));
                let prefix = crate::word_storage::common_prefix(&word, entry.root);
                let expected = expected + i32::try_from(prefix).unwrap();
                assert_eq!(entry.is_exact, word.len() <= 64);
                assert!(entry.limit == expected || !entry.is_exact && entry.limit > expected);
                seen += 1;
                Ok::<_, Infallible>(0)
            });
            // Words without common letters are left out.
            assert_eq!(seen, if input == "missing" { 0 } else { 300 });
        }
    }
}
