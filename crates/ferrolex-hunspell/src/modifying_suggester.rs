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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/ModifyingSuggester.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Suggestions from small modifications of the misspelled word.

use std::ops::Range;

use rustc_hash::FxHashSet;

use crate::MAX_GROWTH;
use crate::char_set::CharSet;
use crate::chars::{ShortWord, is_upper, to_upper, to_upper_string};
use crate::edit_filter::EditFilter;
use crate::fragment_checker::FragmentChecker;
use crate::hunspell::Hunspell;
use crate::suggester::SuggesterCache;
use crate::suggestion::{Suggestion, Suggestions};
use crate::timeout::Checked;
use crate::word_case::WordCase;

const MAX_CHAR_DISTANCE: usize = 4;

/// The work of trying one replacement of the `MAP` directive, see
/// [`TimeLimit::spend`](crate::timeout::TimeLimit::spend).
const MAP_WORK: usize = 5;

/// Modifies the given misspelled word in various ways to get correct suggestions.
pub(crate) struct ModifyingSuggester<'s> {
    speller: &'s Hunspell<'s>,
    result: &'s mut Suggestions,
    misspelled: &'s [char],
    word_case: WordCase,
    fragment_checker: &'s dyn FragmentChecker,
    cache: Option<&'s SuggesterCache>,
    proceed_past_rep: bool,
    tried: FxHashSet<Vec<char>>,
    tried_short: FxHashSet<ShortWord>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum GradedSuggestions {
    None,
    Normal,
    Best,
}

impl<'s> ModifyingSuggester<'s> {
    pub(crate) fn new(
        speller: &'s Hunspell<'s>,
        result: &'s mut Suggestions,
        misspelled: &'s [char],
        word_case: WordCase,
        fragment_checker: &'s dyn FragmentChecker,
        cache: Option<&'s SuggesterCache>,
        proceed_past_rep: bool,
    ) -> Self {
        Self {
            speller,
            result,
            misspelled,
            word_case,
            fragment_checker,
            cache,
            proceed_past_rep,
            tried: FxHashSet::default(),
            tried_short: FxHashSet::default(),
        }
    }

    /// Returns whether any of the added suggestions are considered "good".
    pub(crate) fn suggest(mut self) -> Checked<bool> {
        let dictionary = self.speller.dictionary;
        let misspelled = self.misspelled;
        let low = dictionary.to_lower_case(misspelled);
        if matches!(self.word_case, WordCase::Upper | WordCase::Mixed) {
            self.try_suggestion(&low)?;
        }

        let mut has_good = self.try_variations_of(misspelled)?;
        match self.word_case {
            WordCase::Title => has_good |= self.try_variations_of(&low)?,
            WordCase::Upper => {
                has_good |= self.try_variations_of(&low)?;
                has_good |= self.try_variations_of(&dictionary.to_title_case(misspelled))?;
            }
            WordCase::Mixed => {
                self.split_after_dot()?;
                let is_capitalized = is_upper(misspelled[0]);
                if is_capitalized {
                    let mut uncapitalized = misspelled.to_vec();
                    uncapitalized[0] = dictionary.case_fold(uncapitalized[0]);
                    has_good |= self.try_variations_of(&uncapitalized)?;
                }
                has_good |= self.try_variations_of(&low)?;
                if is_capitalized {
                    has_good |= self.try_variations_of(&dictionary.to_title_case(&low))?;
                }
                self.capitalize_after_spaces()?;
            }
            WordCase::Lower | WordCase::Neutral => {}
        }
        Ok(has_good)
    }

    fn create_suggestion(&self, candidate: Vec<char>) -> Checked<Suggestion> {
        Suggestion::new(candidate, self.misspelled, self.word_case, self.speller)
    }

    fn split_after_dot(&mut self) -> Checked<()> {
        let Some(dot) = self.misspelled.iter().position(|&c| c == '.') else {
            return Ok(());
        };
        let (before, after) = self.misspelled.split_at(dot + 1);
        if dot > 0 && !after.is_empty() && WordCase::of(after) == WordCase::Title {
            let suggestion = self.create_suggestion([before, &[' '], after].concat())?;
            self.result.add(suggestion);
        }
        Ok(())
    }

    /// Prefers suggestions like aNew -> "a New" (instead of "a new").
    fn capitalize_after_spaces(&mut self) -> Checked<()> {
        let mut changed = Vec::new();
        let mut unchanged = Vec::new();
        for candidate in self.result.iter() {
            match self.capitalize_after_space(&candidate.raw)? {
                Some(suggestion) => changed.insert(0, suggestion),
                None => unchanged.push(candidate.clone()),
            }
        }
        changed.append(&mut unchanged);
        self.result.replace(changed);
        Ok(())
    }

    fn capitalize_after_space(&self, candidate: &[char]) -> Checked<Option<Suggestion>> {
        let Some(space) = candidate.iter().position(|&c| c == ' ') else {
            return Ok(None);
        };
        let tail = &candidate[space + 1..];
        if space == 0 || tail.is_empty() || self.misspelled.ends_with(tail) {
            return Ok(None);
        }
        let mut changed = candidate.to_vec();
        changed[space + 1] = to_upper(changed[space + 1]);
        self.create_suggestion(changed).map(Some)
    }

    fn try_variations_of(&mut self, word: &[char]) -> Checked<bool> {
        let dictionary = self.speller.dictionary;
        let mut has_good = self.try_suggestion(&to_upper_string(word))?;

        let before = self.result.len();
        let rep_result = self.try_rep(word)?;
        if rep_result == GradedSuggestions::Best && !self.proceed_past_rep {
            return Ok(true);
        }
        has_good |= rep_result != GradedSuggestions::None;

        if !dictionary.directives.map_table.is_empty() {
            self.enumerate_map_replacements(word, &mut Vec::new(), 0)?;
        }
        // A replacement found only after changing case is a weaker signal.
        if self.proceed_past_rep && word == self.misspelled {
            self.result.mark_replacements(before);
        }
        let speller = self.speller;
        let filter = &EditFilter::new(speller, self.cache, word)?;
        self.try_swapping_chars(word, filter)?;
        self.try_long_swap(word, filter)?;
        self.try_neighbor_keys(word, filter)?;
        self.try_removing_char(word, filter)?;
        let possible = self.try_adding_char(word, filter)?;
        self.try_moving_char(word, filter)?;
        self.try_replacing_char(word, filter, &possible)?;
        self.try_two_duplicate_chars(word, filter)?;

        let good_split = self.check_dictionary_for_split_suggestions(word, filter)?;
        if !good_split.is_empty() {
            let previous = self.result.replace(good_split);
            if has_good {
                for suggestion in previous {
                    self.result.add(suggestion);
                }
            }
            has_good = true;
        }

        if !has_good && dictionary.directives.enable_split_suggestions {
            self.try_splitting(word, filter)?;
        }
        Ok(has_good)
    }

    fn try_rep(&mut self, word: &[char]) -> Checked<GradedSuggestions> {
        let mut has_best = false;
        let before = self.result.len();
        let chars = CharSet::of(word.iter().copied());
        let entries = self.speller.dictionary.directives.rep_table.iter();
        self.speller.spend(entries.len())?;
        for entry in entries.filter(|entry| entry.might_match(chars)) {
            self.speller.spend(word.len())?;
            for candidate in entry.substitute(word) {
                let candidate = trim(&candidate).to_vec();
                if self.try_suggestion(&candidate)? {
                    has_best = true;
                    continue;
                }
                if candidate.contains(&' ') && self.are_simple_words(&candidate)? {
                    let suggestion = self.create_suggestion(candidate)?;
                    self.result.add(suggestion);
                }
            }
        }
        Ok(if has_best {
            GradedSuggestions::Best
        } else if self.result.len() > before {
            GradedSuggestions::Normal
        } else {
            GradedSuggestions::None
        })
    }

    fn are_simple_words(&self, candidate: &[char]) -> Checked<bool> {
        for part in candidate.split(|&c| c == ' ') {
            if !self.check_simple_word(part)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn enumerate_map_replacements(
        &mut self,
        word: &[char],
        accumulated: &mut Vec<char>,
        offset: usize,
    ) -> Checked<()> {
        self.speller.spend(1)?;
        if offset == word.len() {
            self.try_suggestion(accumulated)?;
            return Ok(());
        }
        let length = accumulated.len();
        for entries in &self.speller.dictionary.directives.map_table {
            self.speller.spend(entries.len())?;
            for entry in entries {
                // An empty entry would be replaced again and again.
                if entry.is_empty() || !word[offset..].starts_with(entry) {
                    continue;
                }
                let max_length = offset + entry.len() + MAX_GROWTH;
                for replacement in entries {
                    self.speller.spend(MAP_WORK)?;
                    if entry == replacement || length + replacement.len() > max_length {
                        continue;
                    }
                    accumulated.extend_from_slice(replacement);
                    if self.might_start_with(accumulated, length)? {
                        let offset = offset + entry.len();
                        self.enumerate_map_replacements(word, accumulated, offset)?;
                    }
                    accumulated.truncate(length);
                }
            }
        }
        accumulated.push(word[offset]);
        if self.might_start_with(accumulated, length)? {
            self.enumerate_map_replacements(word, accumulated, offset + 1)?;
        }
        accumulated.truncate(length);
        Ok(())
    }

    /// Whether a correct word can start with the text, in which the characters from
    /// `changed_from` on have not been checked yet.
    fn might_start_with(&self, text: &[char], changed_from: usize) -> Checked<bool> {
        Ok(!self
            .fragment_checker
            .has_impossible_fragment_around(text, changed_from, text.len())
            && self.is_possible_beginning(text)?)
    }

    fn is_possible_beginning(&self, text: &[char]) -> Checked<bool> {
        let Hunspell {
            dictionary,
            time_limit,
            ..
        } = self.speller;
        // Building it takes time, so wait until it is needed.
        let beginnings = self.cache.and_then(|cache| cache.beginnings(dictionary));
        beginnings.map_or(Ok(true), |beginnings| {
            Ok(beginnings.might_start_with(dictionary, text, *time_limit)?
                || self.speller.might_start_compound(text, beginnings)?)
        })
    }

    fn check_simple_word(&self, part: &[char]) -> Checked<bool> {
        Ok(self.speller.check_simple_word(part, None)? == Some(true))
    }

    fn try_swapping_chars(&mut self, word: &[char], filter: &EditFilter<'_>) -> Checked<()> {
        let mut candidate = word.to_vec();
        for index in filter.tail.saturating_sub(1).max(1)..word.len() {
            candidate.swap(index - 1, index);
            self.try_edit(&candidate, index - 1..index + 1, filter)?;
            candidate.swap(index - 1, index);
        }
        if matches!(word.len(), 4 | 5) {
            self.try_double_swap_for_short_words(word)?;
        }
        Ok(())
    }

    /// ahev -> have, owudl -> would.
    fn try_double_swap_for_short_words(&mut self, word: &[char]) -> Checked<()> {
        let length = word.len();
        let mut candidate = word.to_vec();
        candidate[0] = word[1];
        candidate[1] = word[0];
        candidate[length - 1] = word[length - 2];
        candidate[length - 2] = word[length - 1];
        self.try_suggestion(&candidate)?;
        if length == 5 {
            candidate[0] = word[0];
            candidate[1] = word[2];
            candidate[2] = word[1];
            self.try_suggestion(&candidate)?;
        }
        Ok(())
    }

    fn try_neighbor_keys(&mut self, word: &[char], filter: &EditFilter<'_>) -> Checked<()> {
        let mut candidate = word.to_vec();
        for (index, &c) in word.iter().enumerate().skip(filter.tail.saturating_sub(1)) {
            let upper = to_upper(c);
            if upper != c {
                candidate[index] = upper;
                self.try_edit(&candidate, index..index + 1, filter)?;
            }
            // Check neighbor characters in the keyboard string.
            for group in &self.speller.dictionary.directives.neighbor_key_groups {
                self.speller.spend(group.len())?;
                if !group.contains(&c) {
                    continue;
                }
                for &neighbor in group.iter().filter(|&&neighbor| neighbor != c) {
                    candidate[index] = neighbor;
                    if filter.might_follow(index, neighbor)? {
                        self.try_new_char(index, &candidate, filter)?;
                    }
                }
            }
            candidate[index] = c;
        }
        Ok(())
    }

    fn try_long_swap(&mut self, word: &[char], filter: &EditFilter<'_>) -> Checked<()> {
        let mut candidate = word.to_vec();
        for first in 0..word.len() {
            for second in (first + 2).max(filter.tail.saturating_sub(1))
                ..word.len().min(first + MAX_CHAR_DISTANCE + 1)
            {
                candidate.swap(first, second);
                self.try_edit(&candidate, first..second + 1, filter)?;
                candidate.swap(first, second);
            }
        }
        Ok(())
    }

    fn try_removing_char(&mut self, word: &[char], filter: &EditFilter<'_>) -> Checked<()> {
        if word.len() < 2 {
            return Ok(());
        }
        let mut candidate = word[1..].to_vec();
        for index in 0..word.len() {
            if index > 0 {
                candidate[index - 1] = word[index - 1];
            }
            if index + 1 >= filter.tail {
                self.try_edit(&candidate, index..index, filter)?;
            }
        }
        Ok(())
    }

    // Inserting and replacing the same letter at the same offset produces
    // identical prefixes. Save the viable TRY positions for the replacement
    // pass, but check fragments separately because the tails differ.
    fn try_adding_char(&mut self, word: &[char], filter: &EditFilter<'_>) -> Checked<Vec<u128>> {
        let letters = &self.speller.dictionary.directives.try_chars;
        let mut possible = vec![0u128; word.len() + 1];
        let mut candidate = [&['\0'], word].concat();
        for (index, mask) in possible.iter_mut().enumerate() {
            if index > 0 {
                candidate[index - 1] = word[index - 1];
            }
            // A replacement at this position leaves out one more character.
            if index + 1 < filter.tail {
                continue;
            }
            for (i, &letter) in letters.iter().enumerate() {
                candidate[index] = letter;
                if filter.might_follow(index, letter)? {
                    if i < u128::BITS as usize {
                        *mask |= 1 << i;
                    }
                    // Doubling a letter before or after it makes no difference.
                    let is_doubled = index > 0 && candidate[index - 1] == letter;
                    if index >= filter.tail && !is_doubled {
                        self.try_new_char(index, &candidate, filter)?;
                    }
                }
            }
        }
        Ok(possible)
    }

    /// Tries a candidate with an inserted or replaced character at the index, which can
    /// follow the text before it.
    fn try_new_char(
        &mut self,
        index: usize,
        candidate: &[char],
        filter: &EditFilter<'_>,
    ) -> Checked<()> {
        if !self
            .fragment_checker
            .has_impossible_fragment_around(candidate, index, index + 1)
        {
            self.try_accepted(candidate, index..index + 1, filter)?;
        }
        Ok(())
    }

    fn try_moving_char(&mut self, word: &[char], filter: &EditFilter<'_>) -> Checked<()> {
        let mut candidate = word.to_vec();
        for first in 0..word.len() {
            for second in first + 2..word.len().min(first + MAX_CHAR_DISTANCE + 1) {
                // Moving a character by one position swaps it with the next one.
                if second >= filter.tail && second > first + 2 {
                    candidate[first..second].rotate_left(1);
                    self.try_edit(&candidate, first..second, filter)?;
                    candidate[first..second].rotate_right(1);
                }
                if second + 1 >= filter.tail {
                    candidate[first..=second].rotate_right(1);
                    self.try_edit(&candidate, first..second + 1, filter)?;
                    candidate[first..=second].rotate_left(1);
                }
            }
            if first + 1 < word.len() {
                candidate[first..].rotate_left(1);
                if filter.might_follow(first, candidate[first])? {
                    self.try_suggestion(&candidate)?;
                }
                candidate[first..].rotate_right(1);
            }
        }
        Ok(())
    }

    fn try_replacing_char(
        &mut self,
        word: &[char],
        filter: &EditFilter<'_>,
        possible: &[u128],
    ) -> Checked<()> {
        let mut candidate = word.to_vec();
        let directives = &self.speller.dictionary.directives;
        let letters = &directives.try_chars;
        // The neighbor keys and the upper case were already tried.
        let neighbors: Vec<_> = directives
            .neighbor_key_groups
            .iter()
            .map(|group| (group, mask_of(letters, |letter| group.contains(letter))))
            .collect();
        for (index, &c) in word.iter().enumerate().skip(filter.tail.saturating_sub(1)) {
            let upper = to_upper(c);
            let mut mask = possible[index];
            for (group, neighbors) in &neighbors {
                if group.contains(&c) {
                    mask &= !neighbors;
                }
            }
            while mask != 0 {
                let letter = letters[mask.trailing_zeros() as usize];
                mask &= mask - 1;
                if letter != c && letter != upper {
                    candidate[index] = letter;
                    self.try_new_char(index, &candidate, filter)?;
                }
            }
            // Keep auxiliary storage bounded even for very large TRY tables.
            for &letter in letters.iter().skip(u128::BITS as usize) {
                if letter != c && filter.might_follow(index, letter)? {
                    candidate[index] = letter;
                    self.try_new_char(index, &candidate, filter)?;
                }
            }
            candidate[index] = c;
        }
        Ok(())
    }

    /// Perhaps we doubled two characters (for example vacation -> vacacation).
    fn try_two_duplicate_chars(&mut self, word: &[char], filter: &EditFilter<'_>) -> Checked<()> {
        let mut duplicate_length = 0;
        for index in 2..word.len() {
            if word[index] != word[index - 2] {
                duplicate_length = 0;
                continue;
            }
            duplicate_length += 1;
            if duplicate_length == 3 || duplicate_length == 2 && index >= 4 {
                if index + 1 >= filter.tail {
                    self.try_suggestion(&[&word[..index - 1], &word[index + 1..]].concat())?;
                }
                duplicate_length = 0;
            }
        }
        Ok(())
    }

    fn check_dictionary_for_split_suggestions(
        &self,
        word: &[char],
        filter: &EditFilter<'_>,
    ) -> Checked<Vec<Suggestion>> {
        let should_split_by_dash = self.should_split_by_dash();
        let mut result = Vec::new();
        for index in filter.tail.max(1)..word.len().saturating_sub(1) {
            let (first, second) = word.split_at(index);
            if filter.might_follow(index, ' ')? {
                let spaced = [first, &[' '], second].concat();
                if self.speller.check_word(&spaced)? {
                    result.push(self.create_suggestion(spaced)?);
                }
            }
            if should_split_by_dash && filter.might_follow(index, '-')? {
                let dashed = [first, &['-'], second].concat();
                if self.speller.check_word(&dashed)? {
                    result.push(self.create_suggestion(dashed)?);
                }
            }
        }
        Ok(result)
    }

    fn try_splitting(&mut self, word: &[char], filter: &EditFilter<'_>) -> Checked<()> {
        let should_split_by_dash = self.should_split_by_dash();
        for index in filter.tail.max(1)..word.len() {
            let (first, second) = word.split_at(index);
            if !self.check_simple_word(first)? || !self.check_simple_word(second)? {
                continue;
            }
            let suggestion = self.create_suggestion([first, &[' '], second].concat())?;
            self.result.add(suggestion);
            if first.len() > 1 && second.len() > 1 && should_split_by_dash {
                let suggestion = self.create_suggestion([first, &['-'], second].concat())?;
                self.result.add(suggestion);
            }
        }
        Ok(())
    }

    fn should_split_by_dash(&self) -> bool {
        let try_chars = &self.speller.dictionary.directives.try_chars;
        try_chars.contains(&'-') || try_chars.contains(&'a')
    }

    /// Tries a candidate that only differs from the word in the changed characters.
    fn try_edit(
        &mut self,
        candidate: &[char],
        changed: Range<usize>,
        filter: &EditFilter<'_>,
    ) -> Checked<()> {
        if let Some(&c) = candidate.get(changed.start)
            && !filter.might_follow(changed.start, c)?
        {
            return Ok(());
        }
        self.try_accepted(candidate, changed, filter)
    }

    /// Does the same if the first changed character can follow the text before it.
    fn try_accepted(
        &mut self,
        candidate: &[char],
        changed: Range<usize>,
        filter: &EditFilter<'_>,
    ) -> Checked<()> {
        if filter.might_accept(candidate, changed)? {
            self.try_suggestion(candidate)?;
        }
        Ok(())
    }

    fn try_suggestion(&mut self, candidate: &[char]) -> Checked<bool> {
        self.speller.spend(candidate.len() + 1)?;
        if let Some(key) = ShortWord::new(candidate) {
            if !self.tried_short.insert(key) {
                return Ok(false);
            }
        } else {
            if self.tried.contains(candidate) {
                return Ok(false);
            }
            self.tried.insert(candidate.to_vec());
        }
        if !self.speller.check_word(candidate)? {
            return Ok(false);
        }
        let suggestion = self.create_suggestion(candidate.to_vec())?;
        Ok(self.result.add(suggestion))
    }
}

/// The positions of the first 128 letters that the function accepts.
fn mask_of(letters: &[char], is_accepted: impl Fn(&char) -> bool) -> u128 {
    let letters = letters.iter().take(u128::BITS as usize).enumerate();
    letters
        .filter(|&(_, letter)| is_accepted(letter))
        .fold(0, |mask, (index, _)| mask | 1 << index)
}

/// Like `String.trim()`.
fn trim(text: &[char]) -> &[char] {
    let is_kept = |&c: &char| c > ' ';
    match (
        text.iter().position(is_kept),
        text.iter().rposition(is_kept),
    ) {
        (Some(first), Some(last)) => &text[first..=last],
        _ => &[],
    }
}
