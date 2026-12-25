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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/ConvTable.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Conversion tables of the `ICONV` and `OCONV` directives.

use std::collections::BTreeMap;

use crate::MAX_GROWTH;
use crate::word_storage::common_prefix;

/// Replaces the longest matching key at every position.
#[derive(Debug)]
pub(crate) struct ConvTable {
    /// Sorted by key.
    mappings: Box<[Mapping]>,
    /// The sorted last characters of all keys. Text changed by
    /// [`Self::apply_mappings`] contains a whole key, so it contains one of them.
    /// Keys often start with a common letter, for example one followed by a
    /// combining accent, so the last character is the more selective filter.
    last_chars: Box<[char]>,
}

#[derive(Debug)]
struct Mapping {
    key: Box<[char]>,
    value: Box<[char]>,
}

impl ConvTable {
    pub(crate) fn new(mappings: BTreeMap<Vec<char>, Vec<char>>) -> Self {
        let mut last_chars: Vec<char> = mappings
            .keys()
            .filter_map(|key| key.last().copied())
            .collect();
        last_chars.sort_unstable();
        last_chars.dedup();
        Self {
            mappings: mappings
                .into_iter()
                .map(|(key, value)| Mapping {
                    key: key.into_boxed_slice(),
                    value: value.into_boxed_slice(),
                })
                .collect(),
            last_chars: last_chars.into_boxed_slice(),
        }
    }

    /// Returns nothing if the text would grow by more than [`MAX_GROWTH`].
    pub(crate) fn apply_mappings(&self, text: &[char]) -> Option<Vec<char>> {
        let max_length = text.len() + MAX_GROWTH;
        let mut result = Vec::with_capacity(text.len());
        let mut position = 0;
        while position < text.len() {
            let (added, length) = match self.longest_match(&text[position..]) {
                Some(mapping) => (&*mapping.value, mapping.key.len()),
                None => (&text[position..=position], 1),
            };
            if result.len() + added.len() > max_length {
                return None;
            }
            result.extend_from_slice(added);
            position += length;
        }
        Some(result)
    }

    fn longest_match(&self, mut text: &[char]) -> Option<&Mapping> {
        while !text.is_empty() {
            // All keys that the text starts with sort at or before the text itself, the
            // longest one last.
            let end = self
                .mappings
                .partition_point(|mapping| *mapping.key <= *text);
            let last = self.mappings[..end].last()?;
            let common = common_prefix(&last.key, text);
            if common == last.key.len() {
                return Some(last);
            }
            // Keys that have more in common with the text would sort after this one.
            text = &text[..common];
        }
        None
    }

    /// Whether a key ends with `c`.
    pub(crate) fn might_end_key(&self, c: char) -> bool {
        self.last_chars.binary_search(&c).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convert(mappings: &[(&str, &str)], text: &str) -> String {
        let table = ConvTable::new(
            mappings
                .iter()
                .map(|(from, to)| (from.chars().collect(), to.chars().collect()))
                .collect(),
        );
        let text: Vec<char> = text.chars().collect();
        table.apply_mappings(&text).unwrap().into_iter().collect()
    }

    #[test]
    fn prefers_the_longest_key() {
        let mappings = [("a", "b"), ("ab", "x"), ("abcde", "y"), ("c", "")];
        assert_eq!(convert(&mappings, "abcd"), "xd");
        assert_eq!(convert(&mappings, "abcdeac"), "yb");
        assert_eq!(convert(&mappings, "zcz"), "zz");
        // "abd" sorts between the longest key and the text.
        let mappings = [("ab", "x"), ("abce", "y"), ("abd", "z")];
        assert_eq!(convert(&mappings, "abdabcfabcea"), "zxcfya");
    }

    #[test]
    fn does_not_convert_its_own_output() {
        assert_eq!(convert(&[("a", "aa")], "aba"), "aabaa");
    }

    #[test]
    fn limits_the_growth() {
        let table = ConvTable::new(BTreeMap::from([(vec!['a'], vec!['b'; MAX_GROWTH / 2 + 1])]));
        assert_eq!(
            table.apply_mappings(&['a', 'a']).map(|text| text.len()),
            Some(MAX_GROWTH + 2)
        );
        assert_eq!(table.apply_mappings(&['a', 'a', 'a']), None);
    }

    #[test]
    fn knows_which_characters_end_a_key() {
        let table = ConvTable::new(BTreeMap::from([(vec!['a', 'b'], vec![])]));
        assert!(table.might_end_key('b'));
        assert!(!table.might_end_key('a'));
    }
}
