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

use std::convert::Infallible;

use crate::MAX_GROWTH;
use crate::char_set::CharSet;
use crate::chars::is_upper;
use crate::dictionary::Dictionary;
use crate::generating_suggester::MAX_ROOT_LENGTH_DIFF;
use crate::suggester::MAX_WORD_LENGTH;
use crate::trigram_scorer::{LANES, TrigramScorer};
use crate::word_case::WordCase;
use crate::word_storage::Forms;

/// Longer entries are never similar to a word that gets suggestions.
const MAX_LENGTH: usize = MAX_WORD_LENGTH + MAX_GROWTH + MAX_ROOT_LENGTH_DIFF;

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
    initials: rustc_hash::FxHashMap<char, Vec<u16>>,
    dense: rustc_hash::FxHashMap<u64, Box<[u8]>>,
    postings: rustc_hash::FxHashMap<u64, Vec<u16>>,
    /// The words one after another.
    roots: Vec<char>,
    /// The characters of each word in lower case.
    char_sets: Vec<CharSet>,
    entries: Vec<EntryData>,
}

#[derive(Clone, Copy, Debug)]
struct EntryData {
    has_title_case: bool,
    is_lower_case: bool,
    form_count: u32,
    forms_position: usize,
}

/// An entry of the [`SuggestibleEntryCache`].
pub(crate) struct CachedEntry<'c> {
    pub(crate) root: &'c [char],
    pub(crate) limit: i32,
    pub(crate) score: Option<i32>,
    pub(crate) has_title_case: bool,
    pub(crate) is_lower_case: bool,
    pub(crate) forms: Forms<'c>,
}

// One Unicode scalar plus one fits in 21 bits. Nonzero digits preserve
// leading NULs and distinguish different lengths without allocating keys.
fn grams(word: &[char]) -> impl Iterator<Item = u64> {
    (1..=3).flat_map(move |n| {
        word.windows(n).map(|part| {
            part.iter()
                .fold(0, |key, &c| (key << 21) | (u64::from(c) + 1))
        })
    })
}

// The common prefix cannot be longer than the indexed root.
const MAX_INDEXED_LENGTH: u8 = 24;

// Compare eight upper bounds in parallel. Setting each high bit before
// subtracting prevents borrows between bytes. Always retain bounds >= 128
// and round larger cutoffs down. The processor checks survivors exactly.
fn survivors(bounds: [u8; 8], minimum: i32) -> u64 {
    const HIGH: u64 = 0x8080_8080_8080_8080;
    let cutoff = u8::try_from(minimum.clamp(0, 127)).expect("seven bits");
    let values = u64::from_le_bytes(bounds);
    let diff = (values | HIGH) - u64::from_le_bytes([cutoff; 8]);
    (diff | values) & HIGH
}

impl Section {
    fn bounds(&self, word: &[char]) -> Option<Vec<u8>> {
        // At most 64 + 63 + 62 hits and 24 prefix points. Longer inputs use the scanner.
        if (self.postings.is_empty() && self.dense.is_empty()) || word.len() > 64 {
            return None;
        }
        let mut scores = vec![0; self.entries.len().next_multiple_of(8)];
        // Each occurrence in the query counts once if present anywhere in the root.
        for gram in grams(word) {
            if let Some(row) = self.dense.get(&gram) {
                for (score, &hit) in scores.iter_mut().zip(row.iter()) {
                    *score += hit;
                }
            } else if let Some(ids) = self.postings.get(&gram) {
                for &id in ids {
                    scores[usize::from(id)] += 1;
                }
            }
        }
        if let Some(ids) = word.first().and_then(|c| self.initials.get(c)) {
            for &id in ids {
                scores[usize::from(id)] += MAX_INDEXED_LENGTH;
            }
        }
        Some(scores)
    }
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
                let (forms_position, form_count) = dictionary.words.locate_forms(entry.forms);
                section.entries.push(EntryData {
                    has_title_case: is_upper(entry.root[0])
                        && WordCase::of(entry.root) == WordCase::Title,
                    is_lower_case,
                    form_count,
                    forms_position,
                });
                Ok::<_, Infallible>(())
            });
        Self { sections }
    }

    /// Index common lengths in ranked bundles. Small sections are cheap to scan.
    /// Fall back to the scanner for large sections or unusually diverse alphabets.
    pub(crate) fn index(&mut self, dictionary: &Dictionary) {
        for (length, section) in self
            .sections
            .iter_mut()
            .enumerate()
            .skip(1)
            .take(usize::from(MAX_INDEXED_LENGTH))
        {
            if !(256..=usize::from(u16::MAX) + 1).contains(&section.entries.len()) {
                continue;
            }
            let mut folded = Vec::with_capacity(length);
            for (id, root) in (0..=u16::MAX).zip(section.roots.chunks_exact(length)) {
                section.initials.entry(root[0]).or_default().push(id);
                folded.clear();
                folded.extend(root.iter().map(|&c| dictionary.case_fold(c)));
                for gram in grams(&folded) {
                    let list = section.postings.entry(gram).or_default();
                    if list.last() != Some(&id) {
                        list.push(id);
                    }
                }
                if section.postings.len() > 32768 {
                    section.postings = rustc_hash::FxHashMap::default();
                    break;
                }
            }
            // Frequent grams touch much of the section. A contiguous row
            // lets the compiler vectorize the additions without scattering.
            let count = section.entries.len();
            let frequent = section
                .postings
                .extract_if(|_, ids| ids.len() >= count.div_ceil(8));
            for (gram, ids) in frequent {
                let mut row = vec![0u8; count].into_boxed_slice();
                for id in ids {
                    row[usize::from(id)] = 1;
                }
                section.dense.insert(gram, row);
            }
        }
    }

    /// Visits candidates with lengths in the requested range, both ends
    /// inclusive. The processor returns a nondecreasing score floor. Entries
    /// strictly below it may be skipped. Ties must retain their original order.
    pub(crate) fn process_words<'c, E>(
        &'c self,
        dictionary: &'c Dictionary,
        scorer: &TrigramScorer<'_>,
        min_length: usize,
        max_length: usize,
        mut processor: impl FnMut(CachedEntry<'c>) -> Result<i32, E>,
    ) -> Result<(), E> {
        let mut minimum = 0;
        let sections = self.sections.iter().enumerate();
        for (length, section) in sections
            .take(max_length.saturating_add(1))
            .skip(min_length.max(1))
        {
            let roots = section.roots.chunks_exact(length);
            let entries = section.entries.iter();
            if let Some(bounds) = section.bounds(scorer.word) {
                for (block, &chunk) in bounds.as_chunks::<8>().0.iter().enumerate() {
                    let mut mask = survivors(chunk, minimum);
                    while mask != 0 {
                        let i = block * 8 + mask.trailing_zeros() as usize / 8;
                        mask &= mask - 1;
                        if i >= section.entries.len() {
                            break;
                        }
                        let entry = &section.entries[i];
                        let root = &section.roots[i * length..][..length];
                        let limit = i32::from(bounds[i]);
                        let score = limit
                            - if root.first() == scorer.word.first() {
                                i32::from(MAX_INDEXED_LENGTH)
                            } else {
                                0
                            };
                        minimum = processor(CachedEntry {
                            root,
                            limit,
                            score: Some(score),
                            has_title_case: entry.has_title_case,
                            is_lower_case: entry.is_lower_case,
                            forms: dictionary
                                .words
                                .forms_at(entry.forms_position, entry.form_count),
                        })?;
                    }
                }
                continue;
            }
            let (blocks, tail) = section.char_sets.as_chunks::<LANES>();
            let limits = blocks
                .iter()
                .flat_map(|block| scorer.limits(block))
                .chain(tail.iter().map(|&set| scorer.limit(set)));
            for ((entry, root), limit) in entries.zip(roots).zip(limits) {
                minimum = processor(CachedEntry {
                    root,
                    limit,
                    score: None,
                    has_title_case: entry.has_title_case,
                    is_lower_case: entry.is_lower_case,
                    forms: dictionary
                        .words
                        .forms_at(entry.forms_position, entry.form_count),
                })?;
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
    fn packed_comparison_preserves_ties_and_never_skips_a_competitor() {
        for minimum in -2..=215 {
            for n in 0..=u8::MAX {
                let bounds = [n, 0, 127, 128, 255, 1, n, 0];
                let mask = survivors(bounds, minimum);
                for (i, bound) in bounds.into_iter().enumerate() {
                    assert_eq!(
                        mask & (128 << (8 * i)) != 0,
                        i32::from(bound) >= minimum.min(127)
                    );
                }
            }
        }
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
        cache.index(dictionary);
        let section = &cache.sections[7];
        assert!(!section.dense.is_empty());
        assert!(!section.postings.is_empty());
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
            let Ok(()) = cache.process_words(dictionary, &scorer, 7, 7, |entry| {
                let expected = scorer.score(entry.root.iter().map(|&c| dictionary.case_fold(c)));
                assert_eq!(entry.score, (word.len() <= 64).then_some(expected));
                let prefix = crate::word_storage::common_prefix(&word, entry.root);
                assert!(entry.limit >= expected + i32::try_from(prefix).unwrap());
                seen += 1;
                Ok::<_, Infallible>(0)
            });
            assert!(seen >= 300);
        }
    }
}
