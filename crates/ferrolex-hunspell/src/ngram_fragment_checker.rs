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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/NGramFragmentChecker.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! A fragment checker based on character n-grams.

use crate::chars::{to_upper, to_upper_string};
use crate::dictionary::Dictionary;
use crate::fragment_checker::FragmentChecker;
use crate::word_case::WordCase;
use crate::word_form_generator::WordFormGenerator;

/// A [`FragmentChecker`] based on all character n-grams possible in a certain
/// language, keeping them in a relatively memory-efficient, but probabilistic data
/// structure. The n-gram length should be 2, 3, or 4.
pub(crate) struct NGramFragmentChecker {
    n: usize,
    hashes: BitSet,
}

struct BitSet {
    words: Vec<u64>,
}

impl BitSet {
    /// `size` is rounded up to a multiple of 64 like in Java.
    fn new(size: usize) -> Self {
        Self {
            words: vec![0; size.div_ceil(64).max(1)],
        }
    }

    fn len(&self) -> usize {
        self.words.len() * 64
    }

    fn insert(&mut self, index: usize) {
        self.words[index / 64] |= 1 << (index % 64);
    }

    fn contains(&self, index: usize) -> bool {
        self.words[index / 64] & 1 << (index % 64) != 0
    }

    fn count(&self) -> usize {
        self.words
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum()
    }

    fn index_of(&self, ngram: &[char]) -> usize {
        let hash = ngram.iter().fold(0_i32, |hash, &c| {
            hash.wrapping_mul(239).wrapping_add_unsigned(u32::from(c))
        });
        hash.unsigned_abs() as usize % self.len()
    }

    fn insert_ngrams(&mut self, n: usize, word: &[char]) {
        for ngram in word.windows(n) {
            self.insert(self.index_of(ngram));
        }
    }
}

impl NGramFragmentChecker {
    fn new(n: usize, hashes: BitSet) -> Result<Self, String> {
        if hashes.count() > hashes.len() * 2 / 3 {
            return Err("Too many collisions".to_owned());
        }
        Ok(Self { n, hashes })
    }

    pub(crate) fn hash_count(&self) -> usize {
        self.hashes.count()
    }

    /// Iterates the whole dictionary, derives all word forms, varies the case to get
    /// all words acceptable by the spell checker, and creates a fragment checker
    /// based on their n-grams. Note that this enumerates only words derivable by
    /// suffixes and prefixes. If the language has compounds, some n-grams possible
    /// via those compounds can be missed.
    pub(crate) fn from_all_simple_words(n: usize, dictionary: &Dictionary) -> Result<Self, String> {
        // Some empirical numbers.
        let mut hashes = BitSet::new(1 << (7 + n * 3));
        WordFormGenerator::new(dictionary)
            .without_checks()
            .generate_all_simple_words(|form| {
                let word = &form.word;
                hashes.insert_ngrams(n, word);
                if !matches!(
                    WordCase::of(&form.stem),
                    WordCase::Mixed | WordCase::Neutral
                ) {
                    hashes.insert_ngrams(n, &to_upper_string(word));
                    if word.len() > 1 {
                        let mut capitalized = word[..n.min(word.len())].to_vec();
                        capitalized[0] = to_upper(capitalized[0]);
                        hashes.insert_ngrams(n, &capitalized);
                    }
                }
            });
        Self::new(n, hashes)
    }
}

impl FragmentChecker for NGramFragmentChecker {
    fn has_impossible_fragment_around(&self, word: &[char], start: usize, end: usize) -> bool {
        let first = (start + 1).saturating_sub(self.n);
        let ngrams = word.windows(self.n).take(end).skip(first);
        ngrams
            .into_iter()
            .any(|ngram| !self.hashes.contains(self.hashes.index_of(ngram)))
    }
}
