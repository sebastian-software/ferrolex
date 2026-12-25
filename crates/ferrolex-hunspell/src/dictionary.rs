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
use crate::chars::{to_lower, to_upper};
use crate::check_compound_pattern::CheckCompoundPattern;
use crate::compound_rule::CompoundRule;
use crate::conv_table::ConvTable;
use crate::flag_enumerator::FlagLookup;
use crate::flags::{FLAG_UNSET, Flag, FlagParsing, SpecialFlag, SpecialFlags};
use crate::rep_entry::RepEntry;
use crate::word_storage::{Forms, Joined, WordStorage};

/// The data of one affix rule.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Affix {
    pub(crate) flag: Flag,
    /// Index of the strip text.
    pub(crate) strip: u16,
    /// Index of the condition in [`Dictionary::conditions`].
    pub(crate) condition: u16,
    /// Whether the affix can be combined with one of the other kind.
    pub(crate) is_cross_product: bool,
    /// Id of the flags in the continuation class.
    pub(crate) append: u16,
    /// Which special flags the continuation class contains.
    pub(crate) special_flags: SpecialFlags,
    /// Whether another affix of the same kind can follow when this one is removed.
    pub(crate) has_second_stage: bool,
}

/// Possible word breaks according to `BREAK` directives.
#[derive(Debug)]
pub(crate) struct Breaks {
    pub(crate) starting: Vec<Vec<char>>,
    pub(crate) ending: Vec<Vec<char>>,
    pub(crate) middle: Vec<Vec<char>>,
}

impl Default for Breaks {
    fn default() -> Self {
        let minus = vec![vec!['-']];
        Self {
            starting: minus.clone(),
            ending: minus.clone(),
            middle: minus,
        }
    }
}

impl Breaks {
    pub(crate) fn is_empty(&self) -> bool {
        self.starting.is_empty() && self.ending.is_empty() && self.middle.is_empty()
    }
}

/// Everything known about one Hunspell dictionary.
#[derive(Debug)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "one field per directive of the affix file"
)]
pub(crate) struct Dictionary {
    pub(crate) prefixes: AffixTrie,
    pub(crate) suffixes: AffixTrie,
    pub(crate) breaks: Breaks,
    /// All condition checks used by prefixes and suffixes. They are typically
    /// re-used across many rules, so they are deduplicated. The first one is always
    /// true.
    pub(crate) conditions: Vec<AffixCondition>,
    /// The entries in the `.dic` file, mapping to their set of flags.
    pub(crate) words: WordStorage,
    /// The unique flag sets. In theory there may be many, but in practice there are
    /// few.
    pub(crate) flag_lookup: FlagLookup,
    /// The unique strip texts in one array, and where each of them starts.
    pub(crate) strip_data: Vec<char>,
    pub(crate) strip_offsets: Vec<usize>,
    pub(crate) word_chars: String,
    pub(crate) affixes: Vec<Affix>,
    pub(crate) flag_parsing: FlagParsing,
    /// Morphological data; the first entry is empty.
    pub(crate) morph_data: Vec<String>,
    pub(crate) ignore_case: bool,
    pub(crate) check_sharp_s: bool,
    pub(crate) complex_prefixes: bool,
    pub(crate) circumfix: Flag,
    pub(crate) keep_case: Flag,
    pub(crate) force_upper_case: Flag,
    pub(crate) need_affix: Flag,
    pub(crate) forbidden_word: Flag,
    pub(crate) only_in_compound: Flag,
    pub(crate) compound_begin: Flag,
    pub(crate) compound_middle: Flag,
    pub(crate) compound_end: Flag,
    pub(crate) compound_flag: Flag,
    pub(crate) compound_permit: Flag,
    pub(crate) compound_forbid: Flag,
    pub(crate) check_compound_case: bool,
    pub(crate) check_compound_dup: bool,
    pub(crate) check_compound_rep: bool,
    pub(crate) check_compound_triple: bool,
    pub(crate) simplified_triple: bool,
    pub(crate) compound_min: usize,
    pub(crate) compound_max: usize,
    pub(crate) compound_rules: Option<Vec<CompoundRule>>,
    pub(crate) check_compound_patterns: Vec<CheckCompoundPattern>,
    /// The characters that a replacement in the patterns can start with.
    pub(crate) compound_replacement_starts: Vec<char>,
    /// Ignored characters in dictionary, affixes, and input.
    pub(crate) ignore: Option<Vec<char>>,
    pub(crate) try_chars: Vec<char>,
    pub(crate) neighbor_key_groups: Vec<Vec<char>>,
    pub(crate) enable_split_suggestions: bool,
    pub(crate) rep_table: Vec<RepEntry>,
    pub(crate) map_table: Vec<Vec<Vec<char>>>,
    pub(crate) max_diff: i32,
    pub(crate) max_ngram_suggestions: i32,
    pub(crate) only_max_diff: bool,
    pub(crate) no_suggest: Flag,
    pub(crate) sub_standard: Flag,
    pub(crate) iconv: Option<ConvTable>,
    pub(crate) oconv: Option<ConvTable>,
    /// Whether suffixes can be stripped "down to nothing".
    pub(crate) full_strip: bool,
    /// The language of the dictionary.
    pub(crate) language: Option<String>,
    /// Whether case algorithms should use the Turkish and Azeri mapping.
    pub(crate) alternate_casing: bool,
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

    pub(crate) fn affix(&self, affix: u32) -> &Affix {
        &self.affixes[affix as usize]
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

    pub(crate) fn strip_text(&self, strip: u16) -> &[char] {
        let strip = usize::from(strip);
        &self.strip_data[self.strip_offsets[strip]..self.strip_offsets[strip + 1]]
    }

    /// The condition of an affix rule, or `None` if it accepts everything.
    pub(crate) fn condition(&self, affix: &Affix) -> Option<&AffixCondition> {
        (affix.condition != 0).then(|| &self.conditions[usize::from(affix.condition)])
    }

    pub(crate) fn has_flag(&self, entry_id: u32, flag: Flag) -> bool {
        flag != FLAG_UNSET && self.flag_lookup.has_flag(entry_id, flag)
    }

    pub(crate) fn any_has_flag(&self, forms: Forms<'_>, flag: Flag) -> bool {
        forms.iter().any(|form| self.has_flag(form.entry_id, flag))
    }

    pub(crate) fn is_flag_appended_by_affix(&self, affix: Option<u32>, flag: Flag) -> bool {
        affix.is_some_and(|affix| self.has_flag(u32::from(self.affix(affix).append), flag))
    }

    /// The flag that the affix file has declared for a special purpose.
    fn special_flag(&self, flag: SpecialFlag) -> Flag {
        match flag {
            SpecialFlag::Circumfix => self.circumfix,
            SpecialFlag::CompoundForbid => self.compound_forbid,
            SpecialFlag::CompoundPermit => self.compound_permit,
            SpecialFlag::NeedAffix => self.need_affix,
            SpecialFlag::OnlyInCompound => self.only_in_compound,
        }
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
                self.has_flag(u32::from(affix.append), self.special_flag(flag))
            });
        }
        // Only one kind of affixes can be nested, depending on COMPLEXPREFIXES.
        self.affix_trie(if self.complex_prefixes {
            AffixKind::Prefix
        } else {
            AffixKind::Suffix
        })
        .for_each(|_, ids| {
            for &id in ids {
                let affix = &mut affixes[id as usize];
                affix.has_second_stage =
                    affix.is_cross_product && second_stage_flags.contains(&affix.flag);
            }
        });
        self.prefixes.summarize_affixes(&affixes);
        self.suffixes.summarize_affixes(&affixes);
        self.affixes = affixes;
    }

    pub(crate) fn has_language(&self, codes: &[&str]) -> bool {
        has_language(self.language.as_deref(), codes)
    }

    pub(crate) fn is_dot_i_case_change_disallowed(&self, word: &[char]) -> bool {
        word.first() == Some(&'İ') && !self.alternate_casing
    }

    /// Folds a single character according to `LANG` if present.
    pub(crate) fn case_fold(&self, c: char) -> char {
        case_fold(self.alternate_casing, c)
    }

    pub(crate) fn to_lower_case(&self, word: &[char]) -> Vec<char> {
        word.iter().map(|&c| self.case_fold(c)).collect()
    }

    pub(crate) fn to_title_case(&self, word: &[char]) -> Vec<char> {
        to_title_case(self.alternate_casing, word)
    }

    pub(crate) fn needs_input_cleaning(&self, input: &[char]) -> bool {
        InputCleaning::of(self).is_needed(input)
    }

    pub(crate) fn clean_input(&self, input: &[char]) -> Vec<char> {
        InputCleaning::of(self).clean(input)
    }
}

pub(crate) fn has_language(language: Option<&str>, codes: &[&str]) -> bool {
    language.is_some_and(|language| {
        let code = language.split('_').next().unwrap_or(language);
        codes.contains(&code)
    })
}

pub(crate) fn case_fold(alternate_casing: bool, c: char) -> char {
    match c {
        'I' if alternate_casing => 'ı',
        'İ' if alternate_casing => 'i',
        c => to_lower(c),
    }
}

pub(crate) fn to_title_case(alternate_casing: bool, word: &[char]) -> Vec<char> {
    word.iter()
        .enumerate()
        .map(|(index, &c)| match index {
            0 => to_upper(c),
            _ => case_fold(alternate_casing, c),
        })
        .collect()
}

/// The changes that `IGNORE`, `ICONV`, and case-insensitive use require before a
/// word is looked up. The loader needs them before a [`Dictionary`] exists.
#[derive(Clone, Copy)]
pub(crate) struct InputCleaning<'d> {
    pub(crate) ignore_case: bool,
    pub(crate) alternate_casing: bool,
    pub(crate) ignore: Option<&'d [char]>,
    pub(crate) iconv: Option<&'d ConvTable>,
}

impl<'d> InputCleaning<'d> {
    fn of(dictionary: &'d Dictionary) -> Self {
        Self {
            ignore_case: dictionary.ignore_case,
            alternate_casing: dictionary.alternate_casing,
            ignore: dictionary.ignore.as_deref(),
            iconv: dictionary.iconv.as_ref(),
        }
    }

    fn is_ignored(self, c: char) -> bool {
        self.ignore
            .is_some_and(|ignore| ignore.binary_search(&c).is_ok())
    }

    pub(crate) fn is_needed(self, input: &[char]) -> bool {
        (self.ignore_case || self.ignore.is_some() || self.iconv.is_some())
            && input.iter().any(|&c| {
                self.is_ignored(c)
                    || self.ignore_case && case_fold(self.alternate_casing, c) != c
                    || self.iconv.is_some_and(|iconv| iconv.might_end_key(c))
            })
    }

    pub(crate) fn clean(self, input: &[char]) -> Vec<char> {
        let mut cleaned: Vec<char> = input
            .iter()
            .copied()
            .filter(|&c| !self.is_ignored(c))
            .collect();
        if let Some(iconv) = self.iconv {
            cleaned = iconv.apply_mappings(&cleaned);
        }
        if self.ignore_case {
            for c in &mut cleaned {
                *c = case_fold(self.alternate_casing, *c);
            }
        }
        cleaned
    }
}
