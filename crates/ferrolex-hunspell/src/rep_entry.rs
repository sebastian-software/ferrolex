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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/RepEntry.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Replacement rules of the `REP` directive.

use crate::MAX_GROWTH;
use crate::char_set::CharSet;

/// A typical spelling mistake and its correction.
#[derive(Debug)]
pub(crate) struct RepEntry {
    pattern: Box<[char]>,
    replacement: Box<[char]>,
    /// The characters of the pattern.
    chars: CharSet,
    must_start: bool,
    must_end: bool,
}

impl RepEntry {
    pub(crate) fn new(raw_pattern: &str, raw_replacement: &str) -> Self {
        let must_start = raw_pattern.starts_with('^');
        let must_end = raw_pattern.ends_with('$');
        let pattern = raw_pattern.strip_prefix('^').unwrap_or(raw_pattern);
        let pattern = pattern.strip_suffix('$').unwrap_or(pattern);
        Self {
            pattern: pattern.chars().collect(),
            replacement: raw_replacement
                .chars()
                .map(|c| if c == '_' { ' ' } else { c })
                .collect(),
            chars: CharSet::of(pattern.chars()),
            must_start,
            must_end,
        }
    }

    /// How much memory the rule needs, measured in characters.
    pub(crate) fn size(&self) -> usize {
        let chars = self.pattern.len() + self.replacement.len();
        chars + size_of::<Self>() / size_of::<char>()
    }

    pub(crate) fn is_middle(&self) -> bool {
        !self.must_start && !self.must_end
    }

    /// Whether the rule might apply to a word with these characters.
    pub(crate) fn might_match(&self, word: CharSet) -> bool {
        word.might_contain_all(self.chars)
    }

    /// All words that result from applying the rule once.
    pub(crate) fn substitute(&self, word: &[char]) -> Vec<Vec<char>> {
        if self.replacement.len() > self.pattern.len() + MAX_GROWTH {
            return Vec::new();
        }
        let replace_at = |position: usize| {
            let mut result = word[..position].to_vec();
            result.extend_from_slice(&self.replacement);
            result.extend_from_slice(&word[position + self.pattern.len()..]);
            result
        };
        if self.must_start {
            let matches = if self.must_end {
                *word == *self.pattern
            } else {
                word.starts_with(&self.pattern)
            };
            return matches.then(|| replace_at(0)).into_iter().collect();
        }
        if self.must_end {
            return word
                .ends_with(&self.pattern)
                .then(|| replace_at(word.len() - self.pattern.len()))
                .into_iter()
                .collect();
        }
        if self.pattern.is_empty() {
            return Vec::new();
        }
        word.windows(self.pattern.len())
            .enumerate()
            .filter(|(_, window)| **window == *self.pattern)
            .map(|(position, _)| replace_at(position))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn substitute(pattern: &str, replacement: &str, word: &str) -> Vec<String> {
        let word: Vec<char> = word.chars().collect();
        RepEntry::new(pattern, replacement)
            .substitute(&word)
            .into_iter()
            .map(|candidate| candidate.into_iter().collect())
            .collect()
    }

    #[test]
    fn replaces_every_occurrence_separately() {
        assert_eq!(substitute("aa", "b", "aaa"), ["ba", "ab"]);
        assert_eq!(substitute("x", "b", "aaa"), [""; 0]);
    }

    #[test]
    fn respects_anchors() {
        assert_eq!(substitute("^a", "b", "aa"), ["ba"]);
        assert_eq!(substitute("a$", "b", "aa"), ["ab"]);
        assert_eq!(substitute("^alot$", "a_lot", "alot"), ["a lot"]);
        assert_eq!(substitute("^alot$", "a_lot", "alots"), [""; 0]);
    }
}
