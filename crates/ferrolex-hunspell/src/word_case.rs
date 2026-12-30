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

//! Case patterns of words, and how to change them.

use crate::chars::{is_lower, is_upper, to_lower, to_upper};
use crate::directives::language_code;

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

/// How letters change their case, which depends on the language.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Casing {
    #[default]
    Standard,
    /// With a dotted and a dotless "i", as in Turkish and Azeri.
    Turkic,
}

impl Casing {
    pub(crate) fn of_language(language: &str) -> Self {
        match language_code(language) {
            "tr" | "az" => Self::Turkic,
            _ => Self::Standard,
        }
    }

    /// The lower-case letter for a letter.
    pub(crate) fn fold(self, c: char) -> char {
        match (self, c) {
            (Self::Turkic, 'I') => 'ı',
            (Self::Turkic, 'İ') => 'i',
            _ => to_lower(c),
        }
    }

    pub(crate) fn to_lower_case(self, word: &[char]) -> Vec<char> {
        word.iter().map(|&c| self.fold(c)).collect()
    }

    pub(crate) fn to_title_case(self, word: &[char]) -> Vec<char> {
        let mut title = self.to_lower_case(word);
        if let (Some(first), Some(&original)) = (title.first_mut(), word.first()) {
            *first = to_upper(original);
        }
        title
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lower_case_letters_stay_the_same() {
        for casing in [Casing::Standard, Casing::Turkic] {
            for c in '\0'..=char::MAX {
                let lower = casing.fold(c);
                assert_eq!(casing.fold(lower), lower, "{c:?}");
            }
        }
    }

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

    #[test]
    fn turkish_has_two_kinds_of_i() {
        let word = ['I', 'I', 'İ'];
        assert_eq!(
            Casing::of_language("en_US").to_lower_case(&word)[..2],
            ['i', 'i']
        );
        assert_eq!(
            Casing::of_language("tr_TR").to_lower_case(&word),
            ['ı', 'ı', 'i']
        );
        assert_eq!(
            Casing::of_language("az").to_title_case(&word),
            ['I', 'ı', 'i']
        );
    }
}
