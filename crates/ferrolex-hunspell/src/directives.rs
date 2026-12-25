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

//! What the affix file says about the language.

use crate::chars::to_chars;
use crate::check_compound_pattern::CheckCompoundPattern;
use crate::compound_rule::CompoundRule;
use crate::conv_table::ConvTable;
use crate::flags::{Flag, FlagParsing, SpecialFlag};
use crate::rep_entry::RepEntry;
use crate::word_case::Casing;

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
        self.len() == 0
    }

    pub(crate) fn len(&self) -> usize {
        self.starting.len() + self.ending.len() + self.middle.len()
    }
}

/// The values of the directives in an affix file, except for the affixes themselves.
/// The fields have the names of the directives, or say what they mean.
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per directive of the affix file"
)]
pub(crate) struct Directives {
    pub(crate) flag_parsing: FlagParsing,
    pub(crate) breaks: Breaks,
    pub(crate) word_chars: String,
    pub(crate) check_sharp_s: bool,
    pub(crate) complex_prefixes: bool,
    pub(crate) circumfix: Option<Flag>,
    pub(crate) keep_case: Option<Flag>,
    pub(crate) force_upper_case: Option<Flag>,
    pub(crate) need_affix: Option<Flag>,
    pub(crate) forbidden_word: Option<Flag>,
    pub(crate) only_in_compound: Option<Flag>,
    pub(crate) compound_begin: Option<Flag>,
    pub(crate) compound_middle: Option<Flag>,
    pub(crate) compound_end: Option<Flag>,
    pub(crate) compound_flag: Option<Flag>,
    pub(crate) compound_permit: Option<Flag>,
    pub(crate) compound_forbid: Option<Flag>,
    pub(crate) check_compound_case: bool,
    pub(crate) check_compound_dup: bool,
    pub(crate) check_compound_rep: bool,
    pub(crate) check_compound_triple: bool,
    pub(crate) simplified_triple: bool,
    pub(crate) compound_min: usize,
    pub(crate) compound_max: usize,
    pub(crate) compound_rules: Option<Vec<CompoundRule>>,
    pub(crate) check_compound_patterns: Vec<CheckCompoundPattern>,
    /// Sorted characters that are ignored in dictionary, affixes, and input.
    pub(crate) ignore: Option<Vec<char>>,
    pub(crate) try_chars: Vec<char>,
    pub(crate) neighbor_key_groups: Vec<Vec<char>>,
    pub(crate) enable_split_suggestions: bool,
    pub(crate) rep_table: Vec<RepEntry>,
    pub(crate) map_table: Vec<Vec<Vec<char>>>,
    pub(crate) max_diff: i32,
    pub(crate) max_ngram_suggestions: i32,
    pub(crate) only_max_diff: bool,
    pub(crate) no_suggest: Option<Flag>,
    pub(crate) sub_standard: Option<Flag>,
    pub(crate) iconv: Option<ConvTable>,
    pub(crate) oconv: Option<ConvTable>,
    /// Whether suffixes can be stripped "down to nothing".
    pub(crate) full_strip: bool,
    pub(crate) language: Option<String>,
    /// How letters change their case in the language.
    pub(crate) casing: Casing,
}

impl Default for Directives {
    fn default() -> Self {
        Self {
            flag_parsing: FlagParsing::default(),
            breaks: Breaks::default(),
            word_chars: String::new(),
            check_sharp_s: false,
            complex_prefixes: false,
            circumfix: None,
            keep_case: None,
            force_upper_case: None,
            need_affix: None,
            forbidden_word: None,
            only_in_compound: None,
            compound_begin: None,
            compound_middle: None,
            compound_end: None,
            compound_flag: None,
            compound_permit: None,
            compound_forbid: None,
            check_compound_case: false,
            check_compound_dup: false,
            check_compound_rep: false,
            check_compound_triple: false,
            simplified_triple: false,
            compound_min: 3,
            compound_max: i32::MAX as usize,
            compound_rules: None,
            check_compound_patterns: Vec::new(),
            ignore: None,
            try_chars: Vec::new(),
            neighbor_key_groups: ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
                .map(to_chars)
                .to_vec(),
            enable_split_suggestions: true,
            rep_table: Vec::new(),
            map_table: Vec::new(),
            max_diff: 5,
            max_ngram_suggestions: 4,
            only_max_diff: false,
            no_suggest: None,
            sub_standard: None,
            iconv: None,
            oconv: None,
            full_strip: false,
            language: None,
            casing: Casing::default(),
        }
    }
}

impl Directives {
    /// Whether the language is one of those with the given codes.
    pub(crate) fn has_language(&self, codes: &[&str]) -> bool {
        self.language
            .as_deref()
            .is_some_and(|language| codes.contains(&language_code(language)))
    }

    /// Whether words can be compounds in any way.
    pub(crate) fn have_compounds(&self) -> bool {
        self.compound_rules.is_some() || self.have_compound_flags()
    }

    /// Whether flags say which words can be the first part of a compound.
    pub(crate) fn have_compound_flags(&self) -> bool {
        self.compound_begin.is_some() || self.compound_flag.is_some()
    }

    pub(crate) fn special_flag(&self, flag: SpecialFlag) -> Option<Flag> {
        match flag {
            SpecialFlag::Circumfix => self.circumfix,
            SpecialFlag::CompoundForbid => self.compound_forbid,
            SpecialFlag::CompoundPermit => self.compound_permit,
            SpecialFlag::NeedAffix => self.need_affix,
            SpecialFlag::OnlyInCompound => self.only_in_compound,
        }
    }
}

/// The part of a language tag before the country, for example `de` for `de_AT`.
pub(crate) fn language_code(language: &str) -> &str {
    language.split('_').next().unwrap_or(language)
}
