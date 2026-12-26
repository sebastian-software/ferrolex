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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/Dictionary.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! In-memory structure for the dictionary (`.dic`) and affix (`.aff`) data of a
//! Hunspell dictionary.

use std::collections::BTreeSet;

use crate::affix_condition::{AffixCondition, AffixKind};
use crate::affix_trie::AffixTrie;
use crate::directives::Directives;
use crate::flag_enumerator::{FlagLookup, FlagSetId};
use crate::flags::{Flag, SpecialFlags};
use crate::word_case::Casing;
use crate::word_storage::{Forms, Joined, WordStorage};

/// The position of an affix rule in [`Dictionary::affixes`].
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct AffixId(pub(crate) u32);

/// The number of a strip text, see [`Dictionary::strip_text`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct StripId(pub(crate) u16);

impl StripId {
    pub(crate) const EMPTY: Self = Self(0);
}

/// The position of a condition in [`Dictionary::conditions`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ConditionId(pub(crate) u16);

impl ConditionId {
    /// The condition that accepts everything.
    pub(crate) const ALWAYS_TRUE: Self = Self(0);
}

/// The data of one affix rule.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Affix {
    pub(crate) flag: Flag,
    /// The text that the rule removes from the stem.
    pub(crate) strip: StripId,
    /// What the stem has to look like.
    pub(crate) condition: ConditionId,
    /// Whether the affix can be combined with one of the other kind.
    pub(crate) is_cross_product: bool,
    /// The flags in the continuation class.
    pub(crate) append: FlagSetId,
    /// Which special flags the continuation class contains.
    pub(crate) special_flags: SpecialFlags,
    /// Whether another affix of the same kind can follow when this one is removed.
    pub(crate) has_second_stage: bool,
}

/// Everything known about one Hunspell dictionary.
#[derive(Debug)]
pub(crate) struct Dictionary {
    pub(crate) directives: Directives,
    /// Whether the case of words does not matter.
    pub(crate) ignore_case: bool,
    pub(crate) prefixes: AffixTrie,
    pub(crate) suffixes: AffixTrie,
    pub(crate) affixes: Vec<Affix>,
    /// All condition checks used by prefixes and suffixes. They are typically
    /// re-used across many rules, so they are deduplicated. The first one is
    /// [`ConditionId::ALWAYS_TRUE`].
    pub(crate) conditions: Vec<AffixCondition>,
    /// The unique strip texts in one array, and where each of them starts.
    pub(crate) strip_data: Vec<char>,
    pub(crate) strip_offsets: Vec<usize>,
    /// The characters that a replacement in `CHECKCOMPOUNDPATTERN` can start with.
    pub(crate) compound_replacement_starts: Vec<char>,
    /// The entries in the `.dic` file, mapping to their set of flags.
    pub(crate) words: WordStorage,
    /// The unique flag sets. In theory there may be many, but in practice there are
    /// few.
    pub(crate) flag_lookup: FlagLookup,
    /// Morphological data; the first entry is empty.
    pub(crate) morph_data: Vec<String>,
}

impl Dictionary {
    pub(crate) fn lookup_word(&self, word: &[char]) -> Option<Forms<'_>> {
        self.words.lookup(Joined::new(word, &[]))
    }

    /// The step in which Lucene goes through the homonyms when it enumerates words.
    /// With morphological data, it leaves out every other one.
    pub(crate) fn form_step(&self) -> usize {
        if self.words.has_custom_morph_data {
            2
        } else {
            1
        }
    }

    pub(crate) fn affix(&self, affix: AffixId) -> &Affix {
        &self.affixes[affix.0 as usize]
    }

    pub(crate) fn affix_trie(&self, kind: AffixKind) -> &AffixTrie {
        match kind {
            AffixKind::Prefix => &self.prefixes,
            AffixKind::Suffix => &self.suffixes,
        }
    }

    /// The text that the affix rule removes from the stem.
    pub(crate) fn strip(&self, affix: &Affix) -> &[char] {
        self.strip_text(affix.strip)
    }

    pub(crate) fn strip_text(&self, strip: StripId) -> &[char] {
        let strip = usize::from(strip.0);
        &self.strip_data[self.strip_offsets[strip]..self.strip_offsets[strip + 1]]
    }

    /// The condition of an affix rule, or `None` if it accepts everything.
    pub(crate) fn condition(&self, affix: &Affix) -> Option<&AffixCondition> {
        (affix.condition != ConditionId::ALWAYS_TRUE)
            .then(|| &self.conditions[usize::from(affix.condition.0)])
    }

    /// Whether a flag set contains a flag. No set contains the flag of a directive that
    /// the affix file does not have.
    pub(crate) fn has_flag(&self, flag_set: FlagSetId, flag: impl Into<Option<Flag>>) -> bool {
        flag.into()
            .is_some_and(|flag| self.flag_lookup.has_flag(flag_set, flag))
    }

    pub(crate) fn any_has_flag(&self, forms: Forms<'_>, flag: impl Into<Option<Flag>>) -> bool {
        let flag = flag.into();
        forms.iter().any(|form| self.has_flag(form.flag_set, flag))
    }

    pub(crate) fn is_flag_appended_by_affix(
        &self,
        affix: Option<AffixId>,
        flag: impl Into<Option<Flag>>,
    ) -> bool {
        affix.is_some_and(|affix| self.has_flag(self.affix(affix).append, flag))
    }

    /// Notes what the engine needs to know about every affix. The loader calls this
    /// once, when all directives are known.
    ///
    /// If the flag of an outer affix is not among the flags in the continuation
    /// classes of the same kind, there is no need to remove a second affix.
    pub(crate) fn summarize_affixes(&mut self, second_stage_flags: &BTreeSet<Flag>) {
        let mut affixes = std::mem::take(&mut self.affixes);
        for affix in &mut affixes {
            affix.special_flags = SpecialFlags::matching(|flag| {
                self.has_flag(affix.append, self.directives.special_flag(flag))
            });
        }
        // Only one kind of affixes can be nested, depending on COMPLEXPREFIXES.
        self.affix_trie(if self.directives.complex_prefixes {
            AffixKind::Prefix
        } else {
            AffixKind::Suffix
        })
        .for_each(|_, ids| {
            for id in ids {
                let affix = &mut affixes[id.0 as usize];
                affix.has_second_stage =
                    affix.is_cross_product && second_stage_flags.contains(&affix.flag);
            }
        });
        self.prefixes.summarize_affixes(&affixes);
        self.suffixes.summarize_affixes(&affixes);
        self.affixes = affixes;
    }

    pub(crate) fn is_dot_i_case_change_disallowed(&self, word: &[char]) -> bool {
        word.first() == Some(&'İ') && self.directives.casing != Casing::Turkic
    }

    /// Folds a single character according to `LANG` if present.
    pub(crate) fn case_fold(&self, c: char) -> char {
        self.directives.casing.fold(c)
    }

    pub(crate) fn to_lower_case(&self, word: &[char]) -> Vec<char> {
        self.directives.casing.to_lower_case(word)
    }

    pub(crate) fn to_title_case(&self, word: &[char]) -> Vec<char> {
        self.directives.casing.to_title_case(word)
    }

    pub(crate) fn needs_input_cleaning(&self, input: &[char]) -> bool {
        self.input_cleaning().is_needed(input)
    }

    /// Returns nothing if `ICONV` makes the word too long. The dictionary cannot contain
    /// such words.
    pub(crate) fn clean_input(&self, input: &[char]) -> Option<Vec<char>> {
        self.input_cleaning().clean(input)
    }

    /// Applies `OCONV` to a word, unless that makes it too long.
    pub(crate) fn convert_output(&self, word: Vec<char>) -> Vec<char> {
        let oconv = self.directives.oconv.as_ref();
        oconv
            .and_then(|oconv| oconv.apply_mappings(&word))
            .unwrap_or(word)
    }

    fn input_cleaning(&self) -> InputCleaning<'_> {
        InputCleaning {
            ignore_case: self.ignore_case,
            directives: &self.directives,
        }
    }
}

/// The changes that `IGNORE`, `ICONV`, and case-insensitive use require before a
/// word is looked up. The loader needs them before a [`Dictionary`] exists.
#[derive(Clone, Copy)]
pub(crate) struct InputCleaning<'d> {
    pub(crate) ignore_case: bool,
    pub(crate) directives: &'d Directives,
}

impl InputCleaning<'_> {
    fn is_ignored(self, c: char) -> bool {
        self.directives
            .ignore
            .as_ref()
            .is_some_and(|ignore| ignore.binary_search(&c).is_ok())
    }

    pub(crate) fn is_needed(self, input: &[char]) -> bool {
        let Directives {
            ignore,
            iconv,
            casing,
            ..
        } = self.directives;
        (self.ignore_case || ignore.is_some() || iconv.is_some())
            && input.iter().any(|&c| {
                self.is_ignored(c)
                    || self.ignore_case && casing.fold(c) != c
                    || iconv.as_ref().is_some_and(|iconv| iconv.might_end_key(c))
            })
    }

    /// Returns nothing if `ICONV` makes the word too long.
    pub(crate) fn clean(self, input: &[char]) -> Option<Vec<char>> {
        let mut cleaned: Vec<char> = input
            .iter()
            .copied()
            .filter(|&c| !self.is_ignored(c))
            .collect();
        if let Some(iconv) = &self.directives.iconv {
            cleaned = iconv.apply_mappings(&cleaned)?;
        }
        if self.ignore_case {
            cleaned = self.directives.casing.to_lower_case(&cleaned);
        }
        Some(cleaned)
    }
}
