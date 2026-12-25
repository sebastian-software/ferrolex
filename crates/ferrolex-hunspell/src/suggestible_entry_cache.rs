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

use crate::dictionary::Dictionary;
use crate::word_case::WordCase;
use crate::word_storage::Forms;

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
    lower_case_roots: Vec<char>,
    entries: Vec<EntryData>,
}

#[derive(Clone, Copy, Debug)]
struct EntryData {
    has_title_case: bool,
    form_count: u32,
    forms_position: usize,
}

/// An entry of the [`SuggestibleEntryCache`].
pub(crate) struct CachedEntry<'c> {
    pub(crate) root: &'c [char],
    pub(crate) lower_case_root: &'c [char],
    pub(crate) has_title_case: bool,
    pub(crate) forms: Forms<'c>,
}

impl SuggestibleEntryCache {
    pub(crate) fn new(dictionary: &Dictionary) -> Self {
        let mut sections: Vec<Section> = Vec::new();
        let Ok(()) = dictionary
            .words
            .process_words(1, usize::MAX, true, |entry| {
                let length = entry.root.len();
                if sections.len() <= length {
                    sections.resize_with(length + 1, Section::default);
                }
                let section = &mut sections[length];
                section.roots.extend_from_slice(entry.root);
                section
                    .lower_case_roots
                    .extend(entry.root.iter().map(|&c| dictionary.case_fold(c)));
                let (forms_position, form_count) = dictionary.words.locate_forms(entry.forms);
                section.entries.push(EntryData {
                    has_title_case: WordCase::of(entry.root) == WordCase::Title,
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
        min_length: usize,
        max_length: usize,
        mut processor: impl FnMut(CachedEntry<'c>) -> Result<(), E>,
    ) -> Result<(), E> {
        let end = self.sections.len().min(max_length + 1);
        for length in min_length.max(1)..end {
            let section = &self.sections[length];
            let roots = section.roots.chunks_exact(length);
            let lower_case_roots = section.lower_case_roots.chunks_exact(length);
            for ((entry, root), lower_case_root) in
                section.entries.iter().zip(roots).zip(lower_case_roots)
            {
                processor(CachedEntry {
                    root,
                    lower_case_root,
                    has_title_case: entry.has_title_case,
                    forms: dictionary
                        .words
                        .forms_at(entry.forms_position, entry.form_count),
                })?;
            }
        }
        Ok(())
    }
}
