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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/SuggestibleEntryCache.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! A faster representation of the entries that can be suggested.

use std::convert::Infallible;

use crate::MAX_GROWTH;
use crate::char_set::CharSet;
use crate::chars::is_upper;
use crate::dictionary::Dictionary;
use crate::generating_suggester::MAX_ROOT_LENGTH_DIFF;
use crate::suggester::MAX_WORD_LENGTH;
use crate::trigram_scorer::{LANES, TrigramScorer};
use crate::word_case::WordCase;
use crate::word_storage::Forms;

/// Longer entries are never similar to a word that gets suggestions.
const MAX_LENGTH: usize = MAX_WORD_LENGTH + MAX_GROWTH + MAX_ROOT_LENGTH_DIFF;

/// A cache for more efficient iteration over the entries of the word storage that
/// can be used for suggestions. The words are stored in plain contiguous arrays
/// with no compression, grouped by their length.
#[derive(Debug, Default)]
pub(crate) struct SuggestibleEntryCache {
    /// The index is the length of the words.
    sections: Vec<Section>,
}

#[derive(Debug, Default)]
struct Section {
    /// The words one after another.
    roots: Vec<char>,
    /// The characters of each word in lower case.
    char_sets: Vec<CharSet>,
    entries: Vec<EntryData>,
}

#[derive(Clone, Copy, Debug)]
struct EntryData {
    has_title_case: bool,
    is_lower_case: bool,
    form_count: u32,
    forms_position: usize,
}

/// An entry of the [`SuggestibleEntryCache`].
pub(crate) struct CachedEntry<'c> {
    pub(crate) root: &'c [char],
    pub(crate) limit: i32,
    pub(crate) has_title_case: bool,
    pub(crate) is_lower_case: bool,
    pub(crate) forms: Forms<'c>,
}

impl SuggestibleEntryCache {
    pub(crate) fn new(dictionary: &Dictionary) -> Self {
        let mut sections: Vec<Section> = Vec::new();
        let Ok(()) = dictionary
            .words
            .process_words(1, MAX_LENGTH, true, |entry| {
                let length = entry.root.len();
                if sections.len() <= length {
                    sections.resize_with(length + 1, Section::default);
                }
                let section = &mut sections[length];
                section.roots.extend_from_slice(entry.root);
                let lower_case_root = entry.root.iter().map(|&c| dictionary.case_fold(c));
                let is_lower_case = lower_case_root.clone().eq(entry.root.iter().copied());
                section.char_sets.push(CharSet::of(lower_case_root));
                let (forms_position, form_count) = dictionary.words.locate_forms(entry.forms);
                section.entries.push(EntryData {
                    has_title_case: is_upper(entry.root[0])
                        && WordCase::of(entry.root) == WordCase::Title,
                    is_lower_case,
                    form_count,
                    forms_position,
                });
                Ok::<_, Infallible>(())
            });
        Self { sections }
    }

    /// Calls the processor for every entry with a length within the range, both ends
    /// inclusive.
    pub(crate) fn process_words<'c, E>(
        &'c self,
        dictionary: &'c Dictionary,
        scorer: &TrigramScorer<'_>,
        min_length: usize,
        max_length: usize,
        mut processor: impl FnMut(CachedEntry<'c>) -> Result<(), E>,
    ) -> Result<(), E> {
        let sections = self.sections.iter().enumerate();
        for (length, section) in sections
            .take(max_length.saturating_add(1))
            .skip(min_length.max(1))
        {
            let roots = section.roots.chunks_exact(length);
            let entries = section.entries.iter();
            let (blocks, tail) = section.char_sets.as_chunks::<LANES>();
            let limits = blocks
                .iter()
                .flat_map(|block| scorer.limits(block))
                .chain(tail.iter().map(|&set| scorer.limit(set)));
            for ((entry, root), limit) in entries.zip(roots).zip(limits) {
                processor(CachedEntry {
                    root,
                    limit,
                    has_title_case: entry.has_title_case,
                    is_lower_case: entry.is_lower_case,
                    forms: dictionary
                        .words
                        .forms_at(entry.forms_position, entry.form_count),
                })?;
            }
        }
        Ok(())
    }
}
