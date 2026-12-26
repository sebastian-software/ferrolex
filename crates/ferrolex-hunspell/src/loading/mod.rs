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

//! Reading of affix and dictionary files.

mod affix_file;
mod entries;
mod lines;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustc_hash::FxHashMap;

use self::affix_file::{AliasIndex, Aliases};
use self::entries::Entries;
use self::lines::{Lines, first_word};
use crate::affix_condition::{ALWAYS_TRUE_KEY, AffixCondition, AffixKind};
use crate::affix_trie::AffixTrie;
use crate::chars::is_blank;
use crate::check_compound_pattern::CheckCompoundPattern;
use crate::decoding::Charset;
use crate::dictionary::{Affix, AffixId, ConditionId, Dictionary, InputCleaning, StripId};
use crate::directives::Directives;
use crate::error::{ImportError, SourceFile};
use crate::flag_enumerator::{FlagEnumerator, FlagSetId};
use crate::flags::{Flag, FlagParsing};
use crate::word_storage::WordStorage;

/// `SET` and `FLAG` have to occur within this many bytes. Lucene derived the value
/// from the dictionaries of `LibreOffice`.
const MAX_PROLOGUE_SCAN_WINDOW: usize = 30 * 1024;
const BOM_UTF8: &[u8] = b"\xef\xbb\xbf";

/// The error for entries and affixes that exceed [`crate::MAX_GROWTH`].
const TOO_LONG: &str = "'ICONV' makes the text too long";

/// How much memory the rules from `ph:` fields can need, in characters. Every field adds
/// rules with a copy of its word, and entries can share the fields of an alias, so that a
/// small hostile file could fill the memory.
const MAX_PHONETIC_RULES_SIZE: usize = 10_000_000;

/// Options for loading a Hunspell dictionary.
///
/// All of them are off by default.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
#[expect(clippy::struct_excessive_bools, reason = "independent switches")]
pub struct ImportOptions {
    /// Ignores case in the dictionary and in checked words.
    pub ignore_case: bool,
    /// Accepts `PFX` and `SFX` headers whose rule count is wrong.
    pub tolerate_affix_rule_count_mismatches: bool,
    /// Accepts `REP` tables whose rule count is wrong.
    pub tolerate_rep_rule_count_mismatches: bool,
    /// Accepts repeated `ICONV` and `OCONV` mappings; the last one wins.
    pub tolerate_duplicate_conversion_mappings: bool,
}

impl ImportOptions {
    /// Ignores all kinds of wrong counts and duplicates that Lucene can tolerate.
    #[must_use]
    pub const fn tolerant() -> Self {
        Self {
            ignore_case: false,
            tolerate_affix_rule_count_mismatches: true,
            tolerate_rep_rule_count_mismatches: true,
            tolerate_duplicate_conversion_mappings: true,
        }
    }
}

type Loaded<T> = Result<T, ImportError>;

/// Collects the affix rules of one kind.
#[derive(Default)]
struct AffixRules {
    by_text: BTreeMap<Vec<char>, Vec<AffixId>>,
    continuation_flags: BTreeSet<Flag>,
}

/// State that is only needed while the files are read.
struct Loader {
    options: ImportOptions,
    charset: Charset,
    aliases: Aliases,
    morph_aliases: Aliases,
    /// The known flags of affixes that are written as an alias.
    continuation_classes: FxHashMap<(AffixKind, FlagParsing, AliasIndex), FlagSetId>,
    condition_ids: HashMap<String, ConditionId>,
    strip_ids: HashMap<String, StripId>,
    flags: FlagEnumerator,
    has_custom_morph_data: bool,
    /// How much memory the rules from `ph:` fields need, in characters.
    phonetic_rules_size: usize,
    prefixes: AffixRules,
    suffixes: AffixRules,
    conditions: Vec<AffixCondition>,
    strip_data: Vec<char>,
    strip_offsets: Vec<usize>,
    affixes: Vec<Affix>,
    directives: Directives,
}

/// Reads an affix file and the dictionary files that belong to it.
pub(crate) fn load(
    affix: &[u8],
    dictionaries: &[&[u8]],
    options: ImportOptions,
) -> Loaded<Dictionary> {
    let (affix, stream_charset) = match affix.strip_prefix(BOM_UTF8) {
        Some(rest) => (rest, Charset::Utf8),
        None => (affix, Charset::iso_8859_1()),
    };
    // Pass 1: look for the encoding and the flag format in the beginning.
    let prologue = &affix[..affix.len().min(MAX_PROLOGUE_SCAN_WINDOW - 1)];
    let (charset, flag_parsing) = read_config(prologue, stream_charset)?;
    // Pass 2: parse the affixes.
    let mut loader = Loader {
        options,
        charset,
        aliases: Aliases::default(),
        morph_aliases: Aliases::default(),
        continuation_classes: FxHashMap::default(),
        condition_ids: HashMap::from([(ALWAYS_TRUE_KEY.to_owned(), ConditionId::ALWAYS_TRUE)]),
        strip_ids: HashMap::from([(String::new(), StripId::EMPTY)]),
        flags: FlagEnumerator::new(),
        has_custom_morph_data: false,
        phonetic_rules_size: 0,
        prefixes: AffixRules::default(),
        suffixes: AffixRules::default(),
        conditions: vec![AffixCondition::AlwaysTrue],
        strip_data: Vec::new(),
        strip_offsets: vec![0, 0],
        affixes: Vec::new(),
        directives: Directives {
            flag_parsing,
            ..Directives::default()
        },
    };
    let affix = decode(charset, affix, SourceFile::Affix)?;
    loader.read_affix_file(&affix)?;

    let mut entries = Entries::default();
    for dictionary in dictionaries {
        let dictionary = decode(charset, dictionary, SourceFile::Dictionary)?;
        loader.collect_entries(&dictionary, &mut entries)?;
    }
    entries.sort();
    loader.finish(&entries)
}

fn decode(charset: Charset, bytes: &[u8], file: SourceFile) -> Loaded<Cow<'_, str>> {
    charset.decode(bytes).map_err(|undefined| {
        let before = &bytes[..undefined.offset];
        let line = before.split(|&byte| byte == b'\n').count();
        let message = format!(
            "The byte 0x{:02X} is undefined in {}",
            undefined.byte,
            charset.reported_name()
        );
        ImportError::new(file, Some(line), message)
    })
}

/// Finds the encoding and the flag format.
fn read_config(prologue: &[u8], stream_charset: Charset) -> Loaded<(Charset, FlagParsing)> {
    let text = decode(stream_charset, prologue, SourceFile::Affix)?;
    let mut lines = Lines::new(&text);
    let mut charset = None;
    let mut flag_line = None;
    while let Some(line) = lines.next() {
        if is_blank(line) {
            continue;
        }
        match first_word(line) {
            "SET" => charset = Some(lines.charset(line)?),
            // Preserve the flag line for parsing later since we need the charset and
            // just in case they come out of order.
            "FLAG" => flag_line = Some(line),
            _ => continue,
        }
        if charset.is_some() && flag_line.is_some() {
            break;
        }
    }
    let charset = charset.unwrap_or_else(Charset::iso_8859_1);
    let flag_parsing = match flag_line {
        Some(line) => lines.flag_parsing(line, charset)?,
        None => FlagParsing::default(),
    };
    Ok((charset, flag_parsing))
}

impl Loader {
    fn input_cleaning(&self) -> InputCleaning<'_> {
        InputCleaning {
            ignore_case: self.options.ignore_case,
            directives: &self.directives,
        }
    }

    fn into_dictionary(self, words: WordStorage, morph_data: Vec<String>) -> Dictionary {
        let directives = self.directives;
        let second_stage_flags = if directives.complex_prefixes {
            &self.prefixes.continuation_flags
        } else {
            &self.suffixes.continuation_flags
        };
        let compound_replacement_starts: BTreeSet<char> = directives
            .check_compound_patterns
            .iter()
            .filter_map(CheckCompoundPattern::replacement_start)
            .collect();
        let mut dictionary = Dictionary {
            directives,
            ignore_case: self.options.ignore_case,
            prefixes: AffixTrie::new(&self.prefixes.by_text),
            suffixes: AffixTrie::new(&self.suffixes.by_text),
            affixes: self.affixes,
            conditions: self.conditions,
            strip_data: self.strip_data,
            strip_offsets: self.strip_offsets,
            compound_replacement_starts: compound_replacement_starts.into_iter().collect(),
            words,
            flag_lookup: self.flags.finish(),
            morph_data,
        };
        dictionary.summarize_affixes(second_stage_flags);
        dictionary
    }
}
