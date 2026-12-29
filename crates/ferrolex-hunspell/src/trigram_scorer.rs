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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/TrigramAutomaton.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Fast comparison of many words with one word.

use crate::char_set::CharSet;
use crate::generating_suggester::ngram_score;

// Each mask occupies 16 bits. LLVM can vectorize the independent lane arithmetic
// without target intrinsics. No runtime CPU detection or unsafe code is needed.
pub(crate) const LANES: usize = if cfg!(target_feature = "avx2") { 16 } else { 8 };
const N: usize = 3;
const SLOTS: usize = 256;

/// Computes the same score as a non-weighted [`ngram_score`] with trigrams, but
/// faster. Lucene uses an automaton for this.
///
/// For every character of the first word there is a bit set of the positions where
/// it occurs. Shifting and intersecting the sets gives the positions where a longer
/// substring ends, and thereby also how often it occurs.
pub(crate) struct TrigramScorer<'w> {
    pub(crate) word: &'w [char],
    /// An open-addressing hash table from characters to positions, or `None` if the
    /// word has too many characters.
    table: Option<Box<[(char, u128); SLOTS]>>,
    chars: CharSet,
    /// The positions of the characters for each bit in a [`CharSet`].
    positions: [u128; CharSet::BITS],
    /// For short queries, precompute the union of positions for every possible
    /// byte of a candidate character set. Each search shares one 4 KiB table.
    groups: Option<Box<[[u16; 256]; 8]>>,
}

impl<'w> TrigramScorer<'w> {
    pub(crate) fn new(word: &'w [char]) -> Self {
        let table = (word.len() <= u128::BITS as usize).then(|| {
            let mut table = Box::new([('\0', 0); SLOTS]);
            for (position, &c) in word.iter().enumerate() {
                let slot = find_slot(&table, c);
                table[slot].0 = c;
                table[slot].1 |= 1 << position;
            }
            table
        });
        let mut positions = [0; CharSet::BITS];
        for (position, &c) in word.iter().enumerate().take(u128::BITS as usize) {
            positions[CharSet::bit_of(c)] |= 1 << position;
        }
        let groups = (word.len() <= u16::BITS as usize).then(|| {
            let mut groups = Box::new([[0_u16; 256]; 8]);
            for (byte, masks) in groups.iter_mut().enumerate() {
                for bit in 0..8 {
                    let positions = u16::try_from(positions[byte * 8 + bit])
                        .expect("all positions fit in 16 bits");
                    // Extend the existing combinations with this bit set.
                    let offset = 1 << bit;
                    for index in 0..offset {
                        masks[offset + index] = masks[index] | positions;
                    }
                }
            }
            groups
        });
        Self {
            groups,
            word,
            table,
            chars: CharSet::of(word.iter().copied()),
            positions,
        }
    }

    /// An upper bound for the score of a word with these characters plus the length
    /// of its common prefix with the first word.
    pub(crate) fn limit(&self, other: CharSet) -> i32 {
        if self.table.is_none() {
            return i32::MAX;
        }
        // The positions in the first word with characters that the other one may have.
        let covered = self
            .chars
            .shared_bits(other)
            .fold(0, |covered, bit| covered | self.positions[bit]);
        let pairs = covered & covered << 1;
        let triples = pairs & covered << 2;
        let limit = covered.count_ones()
            + pairs.count_ones()
            + triples.count_ones()
            + covered.trailing_ones();
        limit.cast_signed()
    }

    /// Compute upper bounds in batches without changing the order of the roots.
    /// The low run of ones in each mask gives the common-prefix bound. Counting
    /// those bits also handles an all-ones mask when the addition wraps.
    pub(crate) fn limits<const WIDTH: usize>(&self, sets: &[CharSet; WIDTH]) -> [i32; WIDTH] {
        let Some(groups) = &self.groups else {
            return sets.map(|set| self.limit(set));
        };
        let covered = sets.map(|set| {
            let bytes = set.bytes();
            (0..8).fold(0_u16, |mask, i| mask | groups[i][usize::from(bytes[i])])
        });
        covered.map(|mask| {
            let pairs = mask & (mask << 1);
            let triples = pairs & (mask << 2);
            let prefix = mask & !mask.wrapping_add(1);
            (mask.count_ones() + pairs.count_ones() + triples.count_ones() + prefix.count_ones())
                .cast_signed()
        })
    }

    /// Counts the occurrences of all distinct substrings of `other` with up to three
    /// characters.
    pub(crate) fn score(&self, other: impl Iterator<Item = char>) -> i32 {
        let Some(table) = &self.table else {
            let other: Vec<char> = other.collect();
            return ngram_score(N, self.word, &other, false);
        };
        // The positions where the substrings of each length end that both words have.
        let mut common = [0_u128; N];
        // The same for the substrings that end at the current character.
        let mut ends = [0_u128; N];
        for c in other {
            let positions = table[find_slot(table, c)].1;
            ends[2] = ends[1] << 1 & positions;
            ends[1] = ends[0] << 1 & positions;
            ends[0] = positions;
            for (common, ends) in common.iter_mut().zip(ends) {
                *common |= ends;
            }
        }
        let score: u32 = common.iter().map(|common| common.count_ones()).sum();
        score.cast_signed()
    }
}

/// The slot that contains the character or is free for it.
fn find_slot(table: &[(char, u128); SLOTS], c: char) -> usize {
    let code = u32::from(c);
    let mut slot = (code ^ code >> 8) as usize % SLOTS;
    while table[slot].1 != 0 && table[slot].0 != c {
        slot = (slot + 1) % SLOTS;
    }
    slot
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::word_storage::common_prefix;

    #[test]
    fn agrees_with_the_ngram_score() {
        let words = [
            "abc", "aaaa", "abcabc", "ab", "x", "bcab", "aabaab", "straße", "ａb", "ƀb",
        ];
        for first in words {
            for second in words {
                let first: Vec<char> = first.chars().collect();
                let second: Vec<char> = second.chars().collect();
                let scorer = TrigramScorer::new(&first);
                let score = scorer.score(second.iter().copied());
                assert_eq!(
                    score,
                    ngram_score(N, &first, &second, false),
                    "{first:?} {second:?}"
                );
                let limit = scorer.limit(CharSet::of(second.iter().copied()));
                let prefix = common_prefix(&first, &second);
                assert!(
                    score + i32::try_from(prefix).unwrap() <= limit,
                    "{first:?} {second:?}"
                );
            }
        }
    }

    #[test]
    fn batches_match_scalar_limits_for_every_short_mask() {
        check_masks::<8>();
        check_masks::<16>();
    }

    fn check_masks<const WIDTH: usize>() {
        let word: Vec<_> = (0..16).map(char::from).collect();
        let scorer = TrigramScorer::new(&word);
        for start in (0..=usize::from(u16::MAX)).step_by(WIDTH) {
            let sets: [_; WIDTH] = std::array::from_fn(|lane| {
                CharSet::of(
                    word.iter()
                        .copied()
                        .filter(|&c| (start + lane) & (1 << u32::from(c)) != 0),
                )
            });
            assert_eq!(scorer.limits(&sets), sets.map(|set| scorer.limit(set)));
        }
    }

    #[test]
    fn batches_preserve_repeated_letters_collisions_and_long_queries() {
        for length in [0, 1, 15, 16, 17, 64, 128, 129] {
            let word: Vec<_> = "aaßé🍎b".chars().cycle().take(length).collect();
            let scorer = TrigramScorer::new(&word);
            let sets: [_; LANES] =
                std::array::from_fn(|lane| CharSet::of("aáb🍎éß".chars().cycle().take(lane)));
            assert_eq!(scorer.limits(&sets), sets.map(|set| scorer.limit(set)));
        }
    }

    #[test]
    fn supports_long_words() {
        let word: Vec<char> = "abcd".chars().cycle().take(200).collect();
        assert_eq!(TrigramScorer::new(&word).score("abc".chars()), 300);
    }
}
