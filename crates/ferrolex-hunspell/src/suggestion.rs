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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/Suggestion.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! A single spelling suggestion.

use crate::chars::{is_upper, to_upper, to_upper_string};
use crate::hunspell::Hunspell;
use crate::timeout::Checked;
use crate::word_case::WordCase;

/// A spelling suggestion with its raw and final output forms.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Suggestion {
    pub(crate) raw: Vec<char>,
    /// The suggestions to present, after output conversion and case adjustment.
    pub(crate) results: Vec<Vec<char>>,
}

impl Suggestion {
    pub(crate) fn new(
        raw: Vec<char>,
        misspelled: &[char],
        original_case: WordCase,
        speller: &Hunspell<'_>,
    ) -> Checked<Self> {
        let adjusted = adjust_case(&raw, misspelled, original_case);
        let result = if adjusted.contains(&' ') || speller.spell(&adjusted)? {
            adjusted
        } else {
            raw.clone()
        };
        let mut results = vec![speller.dictionary.convert_output(result)];
        if original_case == WordCase::Upper
            && speller.dictionary.directives.check_sharp_s
            && raw.contains(&'ß')
        {
            results.push(speller.dictionary.convert_output(raw.clone()));
        }
        Ok(Self { raw, results })
    }

    /// A suggestion that is presented as it is.
    pub(crate) fn unchanged(raw: Vec<char>) -> Self {
        Self {
            results: vec![raw.clone()],
            raw,
        }
    }
}

fn adjust_case(candidate: &[char], misspelled: &[char], original_case: WordCase) -> Vec<char> {
    if original_case == WordCase::Upper {
        return to_upper_string(candidate);
    }
    let mut adjusted = candidate.to_vec();
    if misspelled.first().is_some_and(|&c| is_upper(c))
        && let Some(first) = adjusted.first_mut()
    {
        *first = to_upper(*first);
    }
    adjusted
}

/// Suggestions in the order they were found, without duplicates.
#[derive(Debug, Default)]
pub(crate) struct Suggestions {
    list: Vec<Suggestion>,
    replacements: rustc_hash::FxHashSet<Vec<char>>,
}

impl Suggestions {
    /// Adds a suggestion unless it is already present.
    pub(crate) fn add(&mut self, suggestion: Suggestion) -> bool {
        let is_new = !self.list.contains(&suggestion);
        if is_new {
            self.list.push(suggestion);
        }
        is_new
    }

    pub(crate) fn iter(&self) -> std::slice::Iter<'_, Suggestion> {
        self.list.iter()
    }

    pub(crate) fn len(&self) -> usize {
        self.list.len()
    }

    /// Replaces all suggestions and returns the previous ones.
    pub(crate) fn replace(&mut self, suggestions: Vec<Suggestion>) -> Vec<Suggestion> {
        let previous = std::mem::take(&mut self.list);
        for suggestion in suggestions {
            self.add(suggestion);
        }
        previous
    }

    /// Remember successful dictionary replacements across later list changes.
    pub(crate) fn mark_replacements(&mut self, start: usize) {
        self.replacements
            .extend(self.list[start..].iter().map(|s| s.raw.clone()));
    }

    /// Keep discovery order on ties and leave all candidates intact on timeout.
    pub(crate) fn rank(&mut self, typo: &[char], speller: &Hunspell<'_>) -> Checked<()> {
        if self.list.len() < 2 {
            return Ok(());
        }
        let title = WordCase::of(typo) == WordCase::Title;
        let mut scores = Vec::with_capacity(self.len());
        for suggestion in &self.list {
            let word = &suggestion.raw;
            speller.spend(word.len() + 1)?;
            let compound = !word.contains(&' ')
                && speller.check_simple_word(word, None)?.is_none()
                && speller.check_compounds(word, None)?;
            let close = self.replacements.contains(word) || small_edit(typo, word);
            let changed_case = title && WordCase::of(word) == WordCase::Lower;
            scores.push((compound || changed_case, !close));
        }
        let mut ranked: Vec<_> = scores.into_iter().zip(self.list.drain(..)).collect();
        ranked.sort_by_key(|(score, _)| *score);
        self.list
            .extend(ranked.into_iter().map(|(_, suggestion)| suggestion));
        Ok(())
    }

    /// The final suggestions without duplicates.
    pub(crate) fn output(&self) -> Vec<String> {
        let mut output: Vec<String> = Vec::new();
        for result in self.list.iter().flat_map(|suggestion| &suggestion.results) {
            let result = result.iter().collect();
            if !output.contains(&result) {
                output.push(result);
            }
        }
        output
    }
}

/// A single adjacent transposition or a missing or extra doubled letter.
/// Other edits tie so that Lucene's discovery order breaks the tie.
fn small_edit(left: &[char], right: &[char]) -> bool {
    let (short, long) = if left.len() <= right.len() {
        (left, right)
    } else {
        (right, left)
    };
    let i = short.iter().zip(long).take_while(|(a, b)| a == b).count();
    match long.len() - short.len() {
        0 => {
            i + 1 < short.len()
                && short[i] == long[i + 1]
                && short[i + 1] == long[i]
                && short[i + 2..] == long[i + 2..]
        }
        1 => i > 0 && long[i] == long[i - 1] && short[i..] == long[i + 1..],
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::small_edit;
    use crate::chars::to_chars;

    #[test]
    fn only_a_single_swap_or_repeated_letter_counts_as_a_small_edit() {
        for (left, right, expected) in [
            ("teh", "the", true),
            ("äb", "bä", true),
            ("runing", "running", true),
            ("add", "ad", true),
            ("", "a", false),
            ("abc", "abc", false),
            ("cat", "cut", false),
            ("ab", "abbc", false),
            ("abc", "bad", false),
            ("abcd", "abbce", false),
        ] {
            let (a, b) = (to_chars(left), to_chars(right));
            assert_eq!(small_edit(&a, &b), expected, "{left} -> {right}");
            assert_eq!(small_edit(&b, &a), expected, "{right} -> {left}");
        }
    }
}
