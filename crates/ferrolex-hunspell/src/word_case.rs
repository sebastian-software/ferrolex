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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/WordCase.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Case patterns of words.

use crate::chars::{is_lower, is_upper, to_upper};

/// Case pattern of a word.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WordCase {
    /// For example `WORD`.
    Upper,
    /// For example `Word`.
    Title,
    /// For example `word`.
    Lower,
    /// For example `WoRd` or `wOrd`.
    Mixed,
    /// For example `-`, `/`, or `42`.
    Neutral,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum CharCase {
    Upper,
    Lower,
    Neutral,
}

impl CharCase {
    fn of(c: char) -> Self {
        if c.is_ascii() {
            return match c {
                'A'..='Z' => Self::Upper,
                'a'..='z' => Self::Lower,
                _ => Self::Neutral,
            };
        }
        if is_upper(c) {
            Self::Upper
        } else if is_lower(c) && to_upper(c) != c {
            Self::Lower
        } else {
            Self::Neutral
        }
    }
}

impl WordCase {
    /// The case pattern of `word`. An empty word is neutral.
    pub(crate) fn of(word: &[char]) -> Self {
        let Some((&first, rest)) = word.split_first() else {
            return Self::Neutral;
        };
        let mut seen_upper = false;
        let mut seen_lower = false;
        for &c in rest {
            match CharCase::of(c) {
                CharCase::Upper => seen_upper = true,
                CharCase::Lower => seen_lower = true,
                CharCase::Neutral => {}
            }
            if seen_upper && seen_lower {
                return Self::Mixed;
            }
        }
        match (CharCase::of(first), seen_upper, seen_lower) {
            (CharCase::Lower, true, _) => Self::Mixed,
            (CharCase::Lower, false, _) | (CharCase::Neutral, _, true) => Self::Lower,
            (CharCase::Upper, _, true) => Self::Title,
            (CharCase::Upper, _, false) | (CharCase::Neutral, true, false) => Self::Upper,
            (CharCase::Neutral, false, false) => Self::Neutral,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_case_patterns() {
        for (word, expected) in [
            ("WORD", WordCase::Upper),
            ("A", WordCase::Upper),
            ("Word", WordCase::Title),
            ("word", WordCase::Lower),
            ("wOrd", WordCase::Mixed),
            ("WoRd", WordCase::Mixed),
            ("4ever", WordCase::Lower),
            ("4X", WordCase::Upper),
            ("42", WordCase::Neutral),
            ("ß", WordCase::Neutral),
            ("", WordCase::Neutral),
        ] {
            let chars: Vec<char> = word.chars().collect();
            assert_eq!(WordCase::of(&chars), expected, "{word}");
        }
    }
}
