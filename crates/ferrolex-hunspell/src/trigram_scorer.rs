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

use crate::generating_suggester::ngram_score;

const N: usize = 3;
const SLOTS: usize = 256;

/// Computes the same score as a non-weighted [`ngram_score`] with trigrams, but
/// faster. Lucene uses an automaton for this.
///
/// For every character of the first word there is a bit set of the positions where
/// it occurs. Shifting and intersecting the sets gives the positions where a longer
/// substring ends, and thereby also how often it occurs.
pub(crate) struct TrigramScorer<'w> {
    word: &'w [char],
    /// An open-addressing hash table from characters to positions, or `None` if the
    /// word has too many characters.
    table: Option<Box<[(char, u128); SLOTS]>>,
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
        Self { word, table }
    }

    /// Counts the occurrences of all distinct substrings of `other` with up to three
    /// characters.
    pub(crate) fn score(&self, other: impl Iterator<Item = char>) -> i32 {
        let Some(table) = &self.table else {
            let other: Vec<char> = other.collect();
            return ngram_score(N, self.word, &other, false);
        };
        let mut score = 0;
        // For each length the first positions of the substrings already counted.
        let mut counted = [0_u128; N];
        // The end positions of the substrings that end at the current character.
        let mut ends = [0_u128; N];
        for c in other {
            let positions = table[find_slot(table, c)].1;
            ends[2] = ends[1] << 1 & positions;
            ends[1] = ends[0] << 1 & positions;
            ends[0] = positions;
            for (ends, counted) in ends.iter().zip(&mut counted) {
                let first = ends & ends.wrapping_neg();
                if *counted & first == 0 {
                    *counted |= first;
                    score += ends.count_ones();
                }
            }
        }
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

    #[test]
    fn agrees_with_the_ngram_score() {
        let words = [
            "abc", "aaaa", "abcabc", "ab", "x", "bcab", "aabaab", "straße", "ａb", "ƀb",
        ];
        for first in words {
            for second in words {
                let first: Vec<char> = first.chars().collect();
                let second: Vec<char> = second.chars().collect();
                assert_eq!(
                    TrigramScorer::new(&first).score(second.iter().copied()),
                    ngram_score(N, &first, &second, false),
                    "{first:?} {second:?}"
                );
            }
        }
    }

    #[test]
    fn supports_long_words() {
        let word: Vec<char> = "abcd".chars().cycle().take(200).collect();
        assert_eq!(TrigramScorer::new(&word).score("abc".chars()), 300);
    }
}
