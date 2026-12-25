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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/CheckCompoundPattern.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Patterns of the `CHECKCOMPOUNDPATTERN` directive.

use crate::MAX_GROWTH;
use crate::chars::split_by_space;
use crate::dictionary::Dictionary;
use crate::flags::{Flag, FlagParsing};
use crate::hunspell::Root;

/// Forbids or changes compounds at the boundary between two parts.
#[derive(Debug)]
pub(crate) struct CheckCompoundPattern {
    end: Side,
    begin: Side,
    replacement: Option<Box<[char]>>,
}

/// What the pattern requires of the part on one side of the boundary.
#[derive(Debug)]
struct Side {
    chars: Box<[char]>,
    flags: Box<[Flag]>,
}

impl Side {
    fn parse(text: &str, flag_parsing: FlagParsing) -> Result<Self, String> {
        let (chars, flags) = text.split_once('/').unwrap_or((text, ""));
        Ok(Self {
            chars: chars.chars().collect(),
            flags: flag_parsing.parse_flags(flags)?.into_boxed_slice(),
        })
    }

    /// The characters at the boundary. "0" stands for the whole stem of a part
    /// without affixes.
    fn chars<'a>(&'a self, root: &'a Root) -> &'a [char] {
        if *self.chars == ['0'] {
            &root.word
        } else {
            &self.chars
        }
    }

    fn has_all_flags(&self, dictionary: &Dictionary, root: &Root) -> bool {
        self.flags
            .iter()
            .all(|&flag| dictionary.has_flag(root.flag_set, flag))
    }
}

impl CheckCompoundPattern {
    pub(crate) fn new(unparsed: &str, flag_parsing: FlagParsing) -> Result<Self, String> {
        let parts = split_by_space(unparsed);
        let [_, end, begin, rest @ ..] = parts.as_slice() else {
            return Err(format!("Invalid pattern: {unparsed}"));
        };
        Ok(Self {
            end: Side::parse(end, flag_parsing)?,
            begin: Side::parse(begin, flag_parsing)?,
            replacement: rest.first().map(|text| text.chars().collect()),
        })
    }

    pub(crate) fn prohibits_compounding(
        &self,
        dictionary: &Dictionary,
        word: &[char],
        break_position: usize,
        before: &Root,
        after: &Root,
    ) -> bool {
        let end = self.end.chars(before);
        let begin = self.begin.chars(after);
        break_position
            .checked_sub(end.len())
            .is_some_and(|start| chars_match(word, start, end))
            && chars_match(word, break_position, begin)
            && self.end.has_all_flags(dictionary, before)
            && self.begin.has_all_flags(dictionary, after)
    }

    /// Undoes the replacement if it occurs in the word at the given position.
    /// `outer` is the whole text that `word` is the end of.
    pub(crate) fn expand_replacement(
        &self,
        outer: &[char],
        word: &[char],
        break_position: usize,
    ) -> Option<Vec<char>> {
        let replacement = self.replacement.as_deref()?;
        if !chars_match(word, break_position, replacement)
            || self.end.chars.len() + self.begin.chars.len() > replacement.len() + MAX_GROWTH
        {
            return None;
        }
        let word_start = outer.len() - word.len();
        let mut expanded = outer[..word_start + break_position].to_vec();
        expanded.extend_from_slice(&self.end.chars);
        expanded.extend_from_slice(&self.begin.chars);
        expanded.extend_from_slice(&word[break_position + replacement.len()..]);
        Some(expanded)
    }

    /// The first character of the replacement, if there is one.
    pub(crate) fn replacement_start(&self) -> Option<char> {
        self.replacement.as_ref()?.first().copied()
    }

    pub(crate) fn end_length(&self) -> usize {
        self.end.chars.len()
    }
}

fn chars_match(word: &[char], offset: usize, pattern: &[char]) -> bool {
    // The patterns are so short that a loop is faster than comparing slices.
    word.get(offset..offset + pattern.len())
        .is_some_and(|part| part.iter().zip(pattern).all(|(a, b)| a == b))
}
