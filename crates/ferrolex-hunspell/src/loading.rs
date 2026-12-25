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

use std::borrow::Cow;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustc_hash::FxHashMap;

use crate::affix_condition::{ALWAYS_TRUE_KEY, AffixCondition, AffixKind};
use crate::affix_trie::AffixTrie;
use crate::chars::{
    is_blank, is_letter, is_regex_space, is_whitespace, parse_int, split_by_space, strip, trim,
};
use crate::check_compound_pattern::CheckCompoundPattern;
use crate::compound_rule::CompoundRule;
use crate::conv_table::ConvTable;
use crate::decoding::Charset;
use crate::dictionary::{
    Affix, Breaks, Dictionary, InputCleaning, case_fold, has_language, to_title_case,
};
use crate::error::{ImportError, SourceFile};
use crate::flag_enumerator::FlagEnumerator;
use crate::flags::{FLAG_UNSET, Flag, FlagParsing, HIDDEN_FLAG, SpecialFlags};
use crate::pattern::PatternError;
use crate::rep_entry::RepEntry;
use crate::word_case::WordCase;
use crate::word_storage::{Builder, EntryFlags, WordStorage};

/// `SET` and `FLAG` have to occur within this many bytes. Lucene derived the value
/// from the dictionaries of `LibreOffice`.
const MAX_PROLOGUE_SCAN_WINDOW: usize = 30 * 1024;
const BOM_UTF8: &[u8] = b"\xef\xbb\xbf";

/// Flag separator after escaping.
const FLAG_SEPARATOR: char = '\u{1f}';
/// Separator for the boundary of an entry, possibly followed by morphological data.
const MORPH_SEPARATOR: char = '\u{1e}';
/// [`HIDDEN_FLAG`] as it appears in an escaped entry.
const HIDDEN_FLAG_CHAR: char = '\u{ffe7}';

/// Options for loading a Hunspell dictionary.
///
/// All of them are off by default.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
#[allow(clippy::struct_excessive_bools, reason = "independent switches")]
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

/// The lines of a file.
struct Lines<'t> {
    rest: &'t str,
    number: usize,
}

impl<'t> Lines<'t> {
    fn new(text: &'t str) -> Self {
        Self {
            rest: text,
            number: 0,
        }
    }

    /// The next line. Lines end with `\n`, `\r`, or `\r\n`.
    fn next(&mut self) -> Option<&'t str> {
        if self.rest.is_empty() {
            return None;
        }
        self.number += 1;
        let mut bytes = self.rest.bytes();
        let Some(end) = bytes.position(|byte| matches!(byte, b'\n' | b'\r')) else {
            return Some(std::mem::take(&mut self.rest));
        };
        let (line, rest) = self.rest.split_at(end);
        self.rest = rest.strip_prefix("\r\n").unwrap_or(&rest[1..]);
        Some(line)
    }

    /// The next line, which belongs to the current directive.
    fn require(&mut self) -> Loaded<&'t str> {
        self.next()
            .ok_or_else(|| self.error("Premature end of file"))
    }

    fn error(&self, message: impl Into<String>) -> ImportError {
        ImportError::new(SourceFile::Affix, Some(self.number), message)
    }

    fn check<T>(&self, result: Result<T, String>) -> Loaded<T> {
        result.map_err(|message| self.error(message))
    }

    fn split_by_space<'l>(
        &self,
        line: &'l str,
        min_parts: usize,
        max_parts: usize,
    ) -> Loaded<Vec<&'l str>> {
        let parts = split_by_space(line);
        if parts.len() < min_parts || parts.get(max_parts).is_some_and(|p| !p.starts_with('#')) {
            return Err(self.error(format!("Invalid syntax: {line}")));
        }
        Ok(parts)
    }

    fn number(&self, text: &str) -> Loaded<i32> {
        parse_int(text).ok_or_else(|| self.error(format!("Number expected; got {text:?}")))
    }

    fn count(&self, line: &str) -> Loaded<i32> {
        self.number(self.first_argument(line)?)
    }

    fn single_argument<'l>(&self, line: &'l str) -> Loaded<&'l str> {
        Ok(self.split_by_space(line, 2, 2)?[1])
    }

    fn first_argument<'l>(&self, line: &'l str) -> Loaded<&'l str> {
        Ok(self.split_by_space(line, 2, usize::MAX)?[1])
    }

    fn flag(&self, line: &str, flag_parsing: FlagParsing) -> Loaded<Flag> {
        self.check(flag_parsing.parse_flag(self.single_argument(line)?))
    }

    fn charset(&self, line: &str) -> Loaded<Charset> {
        let name = self.single_argument(line)?;
        Charset::named(name).ok_or_else(|| self.error(format!("Unsupported charset: {name}")))
    }

    fn flag_parsing(&self, line: &str, charset: Charset) -> Loaded<FlagParsing> {
        let [_, kind] = split_by_space(line)[..] else {
            return Err(self.error(format!("Illegal FLAG specification: {line}")));
        };
        match kind {
            "num" => Ok(FlagParsing::Num),
            "UTF-8" if charset.reported_name() == "ISO-8859-1" => Ok(FlagParsing::DefaultAsUtf8),
            "UTF-8" => Ok(FlagParsing::Simple),
            "long" => Ok(FlagParsing::Long),
            _ => Err(self.error(format!("Unknown flag type: {kind}"))),
        }
    }
}

fn first_word(line: &str) -> &str {
    line.split(is_regex_space).next().unwrap_or(line)
}

fn to_chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

/// Numbered replacements of the `AF` and `AM` directives.
#[derive(Default)]
struct Aliases {
    /// The announced number of aliases, or `None` before the first directive.
    capacity: Option<usize>,
    values: Vec<String>,
}

impl Aliases {
    fn declare(&mut self, count: i32) -> Result<(), String> {
        let count = usize::try_from(count).map_err(|_| format!("Bad alias count: {count}"))?;
        self.capacity = Some(count);
        Ok(())
    }

    fn add(&mut self, value: &str) -> Result<(), String> {
        if Some(self.values.len()) == self.capacity {
            return Err("More aliases than announced".to_owned());
        }
        self.values.push(value.to_owned());
        Ok(())
    }

    fn get(&self, number: &str) -> Result<&str, String> {
        let id = parse_int(number).ok_or_else(|| format!("Alias number expected: {number}"))?;
        self.get_by_id(id)
    }

    fn get_by_id(&self, id: i32) -> Result<&str, String> {
        usize::try_from(id)
            .ok()
            .and_then(|id| self.values.get(id.checked_sub(1)?))
            .map(String::as_str)
            .ok_or_else(|| format!("Bad alias number: {id}"))
    }
}

/// The normalized lines of dictionary files, one after another in the same text.
#[derive(Default)]
struct Entries {
    text: String,
    lines: Vec<EntryLine>,
}

#[derive(Clone, Copy)]
struct EntryLine {
    /// The first bytes of the line, which are usually enough to compare two lines.
    key: u64,
    start: usize,
    end: usize,
}

impl Entries {
    /// Adds everything from `start` to the end of the text as a line.
    fn finish_line(&mut self, start: usize) {
        let line = &self.text.as_bytes()[start..];
        let mut key = [0; 8];
        let length = line.len().min(key.len());
        key[..length].copy_from_slice(&line[..length]);
        self.lines.push(EntryLine {
            key: u64::from_be_bytes(key),
            start,
            end: self.text.len(),
        });
    }

    fn sort(&mut self) {
        let text = self.text.as_bytes();
        self.lines.sort_unstable_by(|a, b| {
            a.key
                .cmp(&b.key)
                .then_with(|| text[a.start..a.end].cmp(&text[b.start..b.end]))
        });
    }

    fn iter(&self) -> impl ExactSizeIterator<Item = &str> {
        self.lines
            .iter()
            .map(|line| &self.text[line.start..line.end])
    }
}

/// The distinct morphological data of all entries.
struct MorphData<'e> {
    /// The first one is empty.
    texts: Vec<String>,
    ids: FxHashMap<String, u32>,
    /// The ids for data as it is written in an entry, unless the entry also has a
    /// pronunciation, which adds something for every word.
    ids_by_source: FxHashMap<&'e str, u32>,
}

impl Default for MorphData<'_> {
    fn default() -> Self {
        Self {
            texts: vec![String::new()],
            ids: FxHashMap::from_iter([(String::new(), 0)]),
            ids_by_source: FxHashMap::default(),
        }
    }
}

impl MorphData<'_> {
    fn add(&mut self, text: String) -> u32 {
        if let Some(&id) = self.ids.get(&text) {
            return id;
        }
        let id = u32::try_from(self.texts.len()).expect("fewer texts than bytes");
        self.texts.push(text.clone());
        self.ids.insert(text, id);
        id
    }
}

/// Collects the affix rules of one kind.
#[derive(Default)]
struct AffixRules {
    by_text: BTreeMap<Vec<char>, Vec<u32>>,
    continuation_flags: BTreeSet<Flag>,
}

/// State that is only needed while the files are read.
struct Loader {
    options: ImportOptions,
    charset: Charset,
    aliases: Aliases,
    morph_aliases: Aliases,
    condition_ids: HashMap<String, u16>,
    strip_ids: HashMap<String, u16>,
    flags: FlagEnumerator,
    has_custom_morph_data: bool,
    prefixes: AffixRules,
    suffixes: AffixRules,
    conditions: Vec<AffixCondition>,
    strip_data: Vec<char>,
    strip_offsets: Vec<usize>,
    affixes: Vec<Affix>,
    directives: Directives,
}

/// Values of the simple directives.
#[allow(
    clippy::struct_excessive_bools,
    reason = "one field per directive of the affix file"
)]
struct Directives {
    flag_parsing: FlagParsing,
    breaks: Breaks,
    word_chars: String,
    check_sharp_s: bool,
    complex_prefixes: bool,
    circumfix: Flag,
    keep_case: Flag,
    force_upper_case: Flag,
    need_affix: Flag,
    forbidden_word: Flag,
    only_in_compound: Flag,
    compound_begin: Flag,
    compound_middle: Flag,
    compound_end: Flag,
    compound_flag: Flag,
    compound_permit: Flag,
    compound_forbid: Flag,
    check_compound_case: bool,
    check_compound_dup: bool,
    check_compound_rep: bool,
    check_compound_triple: bool,
    simplified_triple: bool,
    compound_min: usize,
    compound_max: usize,
    compound_rules: Option<Vec<CompoundRule>>,
    check_compound_patterns: Vec<CheckCompoundPattern>,
    ignore: Option<Vec<char>>,
    try_chars: Vec<char>,
    neighbor_key_groups: Vec<Vec<char>>,
    enable_split_suggestions: bool,
    rep_table: Vec<RepEntry>,
    map_table: Vec<Vec<Vec<char>>>,
    max_diff: i32,
    max_ngram_suggestions: i32,
    only_max_diff: bool,
    no_suggest: Flag,
    sub_standard: Flag,
    iconv: Option<ConvTable>,
    oconv: Option<ConvTable>,
    full_strip: bool,
    language: Option<String>,
    alternate_casing: bool,
}

impl Default for Directives {
    fn default() -> Self {
        Self {
            flag_parsing: FlagParsing::default(),
            breaks: Breaks::default(),
            word_chars: String::new(),
            check_sharp_s: false,
            complex_prefixes: false,
            circumfix: FLAG_UNSET,
            keep_case: FLAG_UNSET,
            force_upper_case: FLAG_UNSET,
            need_affix: FLAG_UNSET,
            forbidden_word: FLAG_UNSET,
            only_in_compound: FLAG_UNSET,
            compound_begin: FLAG_UNSET,
            compound_middle: FLAG_UNSET,
            compound_end: FLAG_UNSET,
            compound_flag: FLAG_UNSET,
            compound_permit: FLAG_UNSET,
            compound_forbid: FLAG_UNSET,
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
            no_suggest: FLAG_UNSET,
            sub_standard: FLAG_UNSET,
            iconv: None,
            oconv: None,
            full_strip: false,
            language: None,
            alternate_casing: false,
        }
    }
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
        condition_ids: HashMap::from([(ALWAYS_TRUE_KEY.to_owned(), 0)]),
        strip_ids: HashMap::from([(String::new(), 0)]),
        flags: FlagEnumerator::new(),
        has_custom_morph_data: false,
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

/// Lucene stores some ids in a signed 16-bit number, which limits what it can load.
fn to_java_short(id: usize) -> Option<u16> {
    i16::try_from(id).ok().map(i16::unsigned_abs)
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
    fn read_affix_file(&mut self, text: &str) -> Loaded<()> {
        let mut lines = Lines::new(text.strip_prefix('\u{feff}').unwrap_or(text));
        while let Some(line) = lines.next() {
            let line = trim(line);
            if !line.is_empty() {
                self.read_directive(line, &mut lines)?;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_lines, reason = "one branch per directive")]
    fn read_directive(&mut self, line: &str, lines: &mut Lines<'_>) -> Loaded<()> {
        let options = self.options;
        let flag_parsing = self.directives.flag_parsing;
        let directives = &mut self.directives;
        match first_word(line) {
            "AF" => self.parse_alias(line, lines)?,
            "AM" => self.parse_morph_alias(line, lines)?,
            "PFX" => self.parse_affix(line, lines, AffixKind::Prefix)?,
            "SFX" => self.parse_affix(line, lines, AffixKind::Suffix)?,
            // Two-stage prefixes and one-stage suffixes instead of two-stage suffixes
            // and one-stage prefixes.
            "COMPLEXPREFIXES" if line == "COMPLEXPREFIXES" => directives.complex_prefixes = true,
            "CIRCUMFIX" => directives.circumfix = lines.flag(line, flag_parsing)?,
            "KEEPCASE" => directives.keep_case = lines.flag(line, flag_parsing)?,
            "FORCEUCASE" => directives.force_upper_case = lines.flag(line, flag_parsing)?,
            "NEEDAFFIX" | "PSEUDOROOT" => directives.need_affix = lines.flag(line, flag_parsing)?,
            "ONLYINCOMPOUND" => directives.only_in_compound = lines.flag(line, flag_parsing)?,
            "CHECKSHARPS" => directives.check_sharp_s = true,
            "IGNORE" => {
                let mut ignore = to_chars(lines.single_argument(line)?);
                ignore.sort_unstable();
                directives.ignore = Some(ignore);
            }
            "ICONV" => directives.iconv = Some(parse_conversions(line, lines, options)?),
            "OCONV" => directives.oconv = Some(parse_conversions(line, lines, options)?),
            "FULLSTRIP" => directives.full_strip = true,
            "LANG" => {
                let language = lines.single_argument(line)?;
                directives.alternate_casing = has_language(Some(language), &["tr", "az"]);
                directives.language = Some(language.to_owned());
            }
            "BREAK" => directives.breaks = parse_breaks(line, lines)?,
            "WORDCHARS" => lines
                .first_argument(line)?
                .clone_into(&mut directives.word_chars),
            "TRY" => directives.try_chars = to_chars(lines.first_argument(line)?),
            "REP" => self.parse_replacements(line, lines)?,
            "MAP" => {
                for _ in 0..lines.count(line)? {
                    let line = lines.require()?;
                    directives.map_table.push(parse_map_entry(line, lines)?);
                }
            }
            "KEY" => {
                directives.neighbor_key_groups = parse_key_groups(lines.single_argument(line)?);
            }
            "NOSPLITSUGS" => directives.enable_split_suggestions = false,
            "MAXNGRAMSUGS" => {
                directives.max_ngram_suggestions = lines.number(lines.single_argument(line)?)?;
            }
            "MAXDIFF" => {
                let max_diff = lines.number(lines.single_argument(line)?)?;
                if !(0..=10).contains(&max_diff) {
                    return Err(lines.error("MAXDIFF should be between 0 and 10"));
                }
                directives.max_diff = max_diff;
            }
            "ONLYMAXDIFF" => directives.only_max_diff = true,
            "FORBIDDENWORD" => directives.forbidden_word = lines.flag(line, flag_parsing)?,
            "NOSUGGEST" => directives.no_suggest = lines.flag(line, flag_parsing)?,
            "SUBSTANDARD" => directives.sub_standard = lines.flag(line, flag_parsing)?,
            "COMPOUNDMIN" => directives.compound_min = at_least_one(lines.count(line)?),
            "COMPOUNDWORDMAX" => directives.compound_max = at_least_one(lines.count(line)?),
            "COMPOUNDRULE" => {
                directives.compound_rules = Some(parse_compound_rules(line, lines, flag_parsing)?);
            }
            "COMPOUNDFLAG" => directives.compound_flag = lines.flag(line, flag_parsing)?,
            "COMPOUNDBEGIN" => directives.compound_begin = lines.flag(line, flag_parsing)?,
            "COMPOUNDMIDDLE" => directives.compound_middle = lines.flag(line, flag_parsing)?,
            "COMPOUNDEND" => directives.compound_end = lines.flag(line, flag_parsing)?,
            "COMPOUNDPERMITFLAG" => directives.compound_permit = lines.flag(line, flag_parsing)?,
            "COMPOUNDFORBIDFLAG" => directives.compound_forbid = lines.flag(line, flag_parsing)?,
            "CHECKCOMPOUNDCASE" => directives.check_compound_case = true,
            "CHECKCOMPOUNDDUP" => directives.check_compound_dup = true,
            "CHECKCOMPOUNDREP" => directives.check_compound_rep = true,
            "CHECKCOMPOUNDTRIPLE" => directives.check_compound_triple = true,
            "SIMPLIFIEDTRIPLE" => directives.simplified_triple = true,
            "CHECKCOMPOUNDPATTERN" => {
                for _ in 0..lines.count(line)? {
                    let pattern = CheckCompoundPattern::new(lines.require()?, flag_parsing);
                    let pattern = lines.check(pattern)?;
                    directives.check_compound_patterns.push(pattern);
                }
            }
            "SET" => {
                let charset = lines.charset(line)?;
                if charset.reported_name() != self.charset.reported_name() {
                    return Err(late_directive("SET", lines));
                }
            }
            "FLAG" if lines.flag_parsing(line, self.charset)? != flag_parsing => {
                return Err(late_directive("FLAG", lines));
            }
            _ => {}
        }
        Ok(())
    }

    fn parse_alias(&mut self, line: &str, lines: &Lines<'_>) -> Loaded<()> {
        let parts = split_by_space(line);
        let argument = parts.get(1).copied();
        if self.aliases.capacity.is_none() {
            // The first line is the number of aliases.
            let count = argument.ok_or_else(|| lines.error("Alias count expected"))?;
            let count = lines.number(count)?;
            lines.check(self.aliases.declare(count))
        } else {
            // An alias can map to no flags.
            lines.check(self.aliases.add(argument.unwrap_or_default()))
        }
    }

    fn parse_morph_alias(&mut self, line: &str, lines: &Lines<'_>) -> Loaded<()> {
        // Everything after the keyword, including the space.
        let argument = &line["AM".len()..];
        if self.morph_aliases.capacity.is_none() {
            let mut count = argument.chars();
            count.next();
            let count = lines.number(count.as_str())?;
            lines.check(self.morph_aliases.declare(count))
        } else {
            lines.check(self.morph_aliases.add(argument))
        }
    }

    fn parse_replacements(&mut self, line: &str, lines: &mut Lines<'_>) -> Loaded<()> {
        let table = &mut self.directives.rep_table;
        if self.options.tolerate_rep_rule_count_mismatches {
            // Ignore the header, as the actual count may be different.
            if let [_, pattern, replacement, ..] =
                lines.split_by_space(line, 2, usize::MAX)?.as_slice()
            {
                table.push(RepEntry::new(pattern, replacement));
            }
            return Ok(());
        }
        for _ in 0..lines.count(line)? {
            let line = lines.require()?;
            let parts = lines.split_by_space(line, 3, usize::MAX)?;
            table.push(RepEntry::new(parts[1], parts[2]));
        }
        Ok(())
    }

    /// Parses the rules of one affix flag.
    fn parse_affix(&mut self, header: &str, lines: &mut Lines<'_>, kind: AffixKind) -> Loaded<()> {
        let is_tolerant = self.options.tolerate_affix_rule_count_mismatches;
        let header_error =
            |lines: &Lines<'_>| lines.error(format!("Affix rule header expected; got {header}"));
        let [_, flag, cross_product, count, ..] = split_by_space(header)[..] else {
            return Err(header_error(lines));
        };
        let Some(count) = parse_int(count) else {
            return if is_tolerant {
                Ok(())
            } else {
                Err(header_error(lines))
            };
        };
        for _ in 0..count {
            let (rest, number) = (lines.rest, lines.number);
            let Some(line) = lines.next() else {
                if is_tolerant {
                    return Ok(());
                }
                return Err(lines.error(format!("Premature end of rules for {header}")));
            };
            // From the manual: PFX flag stripping prefix [condition [morphological_fields...]]
            let arguments = lines.split_by_space(line, 4, usize::MAX)?;
            if arguments[1] != flag {
                if is_tolerant {
                    (lines.rest, lines.number) = (rest, number);
                    return Ok(());
                }
                let message = format!("Affix rule mismatch. Header: {header}; rule: {line}");
                return Err(lines.error(message));
            }
            self.parse_affix_rule(&arguments, kind, cross_product == "Y")
                .map_err(|message| lines.error(message))?;
        }
        Ok(())
    }

    fn parse_affix_rule(
        &mut self,
        arguments: &[&str],
        kind: AffixKind,
        is_cross_product: bool,
    ) -> Result<(), String> {
        let flag_parsing = self.directives.flag_parsing;
        let flag = flag_parsing.parse_flag(arguments[1])?;
        let strip = if arguments[2] == "0" {
            ""
        } else {
            arguments[2]
        };
        // First parse the continuation classes out of the affix.
        let (mut text, append) = match arguments[3].rsplit_once('/') {
            Some((text, flags)) => {
                let flags = if self.aliases.values.is_empty() {
                    flags
                } else {
                    self.aliases.get(flags)?
                };
                (text, flag_parsing.parse_flags(flags)?)
            }
            None => (arguments[3], Vec::new()),
        };
        if text == "0" {
            text = "";
        }
        let rules = match kind {
            AffixKind::Prefix => &mut self.prefixes,
            AffixKind::Suffix => &mut self.suffixes,
        };
        rules.continuation_flags.extend(&append);

        let condition = arguments.get(4).copied().unwrap_or(".");
        let condition = self.condition_id(kind, strip, condition)?;
        let strip = self.strip_id(strip)?;
        let append = to_java_short(self.flags.add(append)? as usize)
            .ok_or("Too many unique append flags")?;

        let mut text = to_chars(text);
        let cleaning = self.input_cleaning();
        if cleaning.is_needed(&text) {
            text = cleaning.clean(&text);
        }
        if kind == AffixKind::Suffix {
            text.reverse();
        }
        let id = u32::try_from(self.affixes.len()).map_err(|_| "Too many affixes")?;
        self.affixes.push(Affix {
            flag,
            strip,
            condition,
            is_cross_product,
            append,
            special_flags: SpecialFlags::default(),
            has_second_stage: false,
        });
        let rules = match kind {
            AffixKind::Prefix => &mut self.prefixes,
            AffixKind::Suffix => &mut self.suffixes,
        };
        rules.by_text.entry(text).or_default().push(id);
        Ok(())
    }

    fn condition_id(
        &mut self,
        kind: AffixKind,
        strip: &str,
        condition: &str,
    ) -> Result<u16, String> {
        let key = AffixCondition::unique_key(kind, strip, condition);
        if let Some(&id) = self.condition_ids.get(&key) {
            return Ok(id);
        }
        let id = to_java_short(self.conditions.len()).ok_or("Too many patterns")?;
        let condition = AffixCondition::compile(kind, strip, condition)
            .map_err(|PatternError(message)| format!("Invalid condition: {message}"))?;
        self.conditions.push(condition);
        self.condition_ids.insert(key, id);
        Ok(id)
    }

    fn strip_id(&mut self, strip: &str) -> Result<u16, String> {
        if let Some(&id) = self.strip_ids.get(strip) {
            return Ok(id);
        }
        let id = u16::try_from(self.strip_ids.len()).map_err(|_| "Too many unique strips")?;
        self.strip_data.extend(strip.chars());
        self.strip_offsets.push(self.strip_data.len());
        self.strip_ids.insert(strip.to_owned(), id);
        Ok(id)
    }

    fn input_cleaning(&self) -> InputCleaning<'_> {
        InputCleaning {
            ignore_case: self.options.ignore_case,
            alternate_casing: self.directives.alternate_casing,
            ignore: self.directives.ignore.as_deref(),
            iconv: self.directives.iconv.as_ref(),
        }
    }

    /// Normalizes the entries of a dictionary file, so that they can be sorted.
    fn collect_entries(&mut self, text: &str, entries: &mut Entries) -> Loaded<()> {
        entries.text.reserve(text.len() + text.len() / 4);
        let mut word = Vec::new();
        let mut lines = Lines::new(text);
        // The first line is the number of entries (approximately, sometimes).
        lines.next();
        while let Some(line) = lines.next() {
            // Wild and unpredictable code comment rules.
            if line.is_empty() || line.starts_with(['#', '\t']) {
                continue;
            }
            let start = entries.text.len();
            unescape_entry(line, &mut entries.text);
            // If we have not seen any custom morphological data, try to parse some.
            if !self.has_custom_morph_data
                && let Some((_, data)) = entries.text[start..].split_once(MORPH_SEPARATOR)
                && !data.is_empty()
            {
                let fields = self.split_morph_data(data).map_err(|message| {
                    ImportError::new(SourceFile::Dictionary, Some(lines.number), message)
                })?;
                self.has_custom_morph_data = fields.iter().any(|field| !field.starts_with("ph:"));
            }
            self.collect_normalized_entry(entries, start, &mut word);
        }
        Ok(())
    }

    /// Normalizes the entry that starts at the given position of the text. `word` is a
    /// buffer for its characters.
    fn collect_normalized_entry(&self, entries: &mut Entries, start: usize, word: &mut Vec<char>) {
        let line = &entries.text[start..];
        let has_flags = line.contains(FLAG_SEPARATOR);
        let separator = if has_flags {
            FLAG_SEPARATOR
        } else {
            MORPH_SEPARATOR
        };
        let mut end = start + line.find(separator).unwrap_or(line.len());
        if end == start {
            entries.text.truncate(start);
            return;
        }
        word.clear();
        word.extend(entries.text[start..end].chars());
        let cleaning = self.input_cleaning();
        if cleaning.is_needed(word) {
            *word = cleaning.clean(word);
            let cleaned: String = word.iter().collect();
            entries.text.replace_range(start..end, &cleaned);
            end = start + cleaned.len();
        }
        entries.finish_line(start);
        let word_case = WordCase::of(word);
        if word_case == WordCase::Mixed || word_case == WordCase::Upper && has_flags {
            let hidden_start = entries.text.len();
            let title = to_title_case(self.directives.alternate_casing, word);
            entries.text.extend(title);
            entries.text.push(FLAG_SEPARATOR);
            entries.text.push(HIDDEN_FLAG_CHAR);
            let data_start = if has_flags {
                end + FLAG_SEPARATOR.len_utf8()
            } else {
                end
            };
            entries.text.extend_from_within(data_start..hidden_start);
            entries.finish_line(hidden_start);
        }
    }

    fn finish(mut self, entries: &Entries) -> Loaded<Dictionary> {
        let error = |message| ImportError::new(SourceFile::Dictionary, None, message);
        let mut words = Builder::new(entries.lines.len(), self.has_custom_morph_data);
        let mut flag_ids = FxHashMap::default();
        let mut morph_data = MorphData::default();
        let mut word_chars = Vec::new();
        for line in entries.iter() {
            let (entry, data) = line.split_once(MORPH_SEPARATOR).unwrap_or((line, ""));
            let (word, flags) = match entry.split_once(FLAG_SEPARATOR) {
                Some((word, flags)) => {
                    let known = match flag_ids.entry(flags) {
                        Entry::Occupied(known) => *known.get(),
                        Entry::Vacant(new) => {
                            *new.insert(self.read_entry_flags(flags).map_err(error)?)
                        }
                    };
                    (word, known)
                }
                None => (entry, EntryFlags::default()),
            };
            if word.is_empty() {
                continue;
            }
            let morph_data_id = if data.is_empty() {
                0
            } else {
                self.read_morph_data(word, data, &mut morph_data)
                    .map_err(error)?
            };
            word_chars.clear();
            word_chars.extend(word.chars());
            words
                .add(&word_chars, flags, morph_data_id)
                .map_err(error)?;
        }
        let words = words.finish().map_err(error)?;
        Ok(self.into_dictionary(words, morph_data.texts))
    }

    fn read_entry_flags(&mut self, flags: &str) -> Result<EntryFlags, String> {
        let flags = self.parse_entry_flags(flags)?;
        let not_suggested = self.non_suggestible_flags();
        Ok(EntryFlags {
            is_hidden: flags.contains(&HIDDEN_FLAG),
            is_not_suggested: flags.iter().any(|flag| not_suggested.contains(flag)),
            id: self.flags.add(flags)?,
        })
    }

    fn parse_entry_flags(&self, flags: &str) -> Result<Vec<Flag>, String> {
        let (is_hidden, flags) = match flags.strip_prefix(HIDDEN_FLAG_CHAR) {
            Some(flags) => (true, flags),
            None => (false, flags),
        };
        let mut flags = strip(flags);
        if !self.aliases.values.is_empty() && !flags.is_empty() {
            flags = self.aliases.get(flags)?;
        }
        let mut flags = self.directives.flag_parsing.parse_flags(flags)?;
        if is_hidden {
            flags.push(HIDDEN_FLAG);
        }
        Ok(flags)
    }

    fn non_suggestible_flags(&self) -> Vec<Flag> {
        let directives = &self.directives;
        [
            HIDDEN_FLAG,
            directives.no_suggest,
            directives.forbidden_word,
            directives.only_in_compound,
            directives.sub_standard,
        ]
        .into_iter()
        .filter(|&flag| flag != FLAG_UNSET)
        .collect()
    }

    /// Returns the id of the morphological data of an entry.
    fn read_morph_data<'e>(
        &mut self,
        word: &str,
        data: &'e str,
        known: &mut MorphData<'e>,
    ) -> Result<u32, String> {
        if let Some(&id) = known.ids_by_source.get(data) {
            return Ok(id);
        }
        let mut fields = Vec::new();
        let mut has_pronunciation = false;
        for field in self.split_morph_data(data)? {
            match field.strip_prefix("ph:") {
                Some(pronunciation) => {
                    has_pronunciation = true;
                    self.add_phonetic_replacements(word, pronunciation);
                }
                None => fields.push(field),
            }
        }
        fields.sort_unstable();
        let id = known.add(fields.join(" "));
        if !has_pronunciation {
            known.ids_by_source.insert(data, id);
        }
        Ok(id)
    }

    fn split_morph_data(&self, data: &str) -> Result<Vec<String>, String> {
        let mut data = data;
        // First see if it is an alias.
        if !self.morph_aliases.values.is_empty()
            && let Some(id) = parse_int(trim(data))
        {
            data = self.morph_aliases.get_by_id(id)?;
        }
        Ok(data
            .split(is_whitespace)
            .filter(|field| {
                let mut chars = field.chars();
                chars.next().is_some_and(is_letter)
                    && chars.next().is_some_and(is_letter)
                    && chars.next() == Some(':')
                    && chars.next().is_some()
            })
            .map(str::to_owned)
            .collect())
    }

    /// Adds replacements for a pronunciation, for example "pretty ph:prity
    /// ph:priti->pretti" to suggest both prity->pretty and pritier->prettiest.
    fn add_phonetic_replacements(&mut self, word: &str, pronunciation: &str) {
        let (pattern, replacement) = match pronunciation.split_once("->") {
            Some((pattern, replacement)) if !pattern.is_empty() => (pattern, replacement),
            _ => (pronunciation, word),
        };
        let mut pattern = to_chars(pattern);
        let mut replacement = to_chars(replacement);
        // When the ph: field ends with *, strip the last character of pattern and
        // replacement. For example, "pretty ph:prity*" results in a "prit->prett"
        // replacement instead of "prity->pretty", to get both prity->pretty and
        // pritiest->prettiest suggestions.
        if pattern.ends_with(&['*']) && pattern.len() > 2 && replacement.len() > 1 {
            pattern.truncate(pattern.len() - 2);
            replacement.pop();
        }
        let text = |chars: &[char]| chars.iter().collect::<String>();
        let alternate_casing = self.directives.alternate_casing;
        // Capitalize lowercase patterns for capitalized words to support good
        // suggestions also for capitalized misspellings. For example, "Wednesday
        // ph:wendsay" results in wendsay -> Wednesday and Wendsay -> Wednesday.
        if WordCase::of(&to_chars(word)) == WordCase::Title
            && WordCase::of(&pattern) == WordCase::Lower
        {
            // Add also the lowercase word in the case of German or Hungarian to
            // support lowercase suggestions lowercased by compound word generation or
            // derivational suffixes, for example by the adjectival suffix "-i" of
            // geographical names in Hungarian: Massachusetts ph:messzecsuzec
            // messzecsuzeci -> massachusettsi (adjective). For lowercasing by
            // conditional PFX rules, see for example the germancompounding test.
            if has_language(self.directives.language.as_deref(), &["de", "hu"]) {
                let lower: Vec<char> = replacement
                    .iter()
                    .map(|&c| case_fold(alternate_casing, c))
                    .collect();
                let entry = RepEntry::new(&text(&pattern), &text(&lower));
                self.directives.rep_table.push(entry);
            }
            let title = to_title_case(alternate_casing, &pattern);
            let entry = RepEntry::new(&text(&title), &text(&replacement));
            self.directives.rep_table.push(entry);
        }
        let entry = RepEntry::new(&text(&pattern), &text(&replacement));
        self.directives.rep_table.push(entry);
    }

    fn into_dictionary(self, words: WordStorage, morph_data: Vec<String>) -> Dictionary {
        let directives = self.directives;
        let mut dictionary = Dictionary {
            prefixes: AffixTrie::new(&self.prefixes.by_text),
            suffixes: AffixTrie::new(&self.suffixes.by_text),
            breaks: directives.breaks,
            conditions: self.conditions,
            words,
            flag_lookup: self.flags.finish(),
            strip_data: self.strip_data,
            strip_offsets: self.strip_offsets,
            word_chars: directives.word_chars,
            affixes: self.affixes,
            flag_parsing: directives.flag_parsing,
            morph_data,
            ignore_case: self.options.ignore_case,
            check_sharp_s: directives.check_sharp_s,
            complex_prefixes: directives.complex_prefixes,
            circumfix: directives.circumfix,
            keep_case: directives.keep_case,
            force_upper_case: directives.force_upper_case,
            need_affix: directives.need_affix,
            forbidden_word: directives.forbidden_word,
            only_in_compound: directives.only_in_compound,
            compound_begin: directives.compound_begin,
            compound_middle: directives.compound_middle,
            compound_end: directives.compound_end,
            compound_flag: directives.compound_flag,
            compound_permit: directives.compound_permit,
            compound_forbid: directives.compound_forbid,
            check_compound_case: directives.check_compound_case,
            check_compound_dup: directives.check_compound_dup,
            check_compound_rep: directives.check_compound_rep,
            check_compound_triple: directives.check_compound_triple,
            simplified_triple: directives.simplified_triple,
            compound_min: directives.compound_min,
            compound_max: directives.compound_max,
            compound_rules: directives.compound_rules,
            compound_replacement_starts: directives
                .check_compound_patterns
                .iter()
                .filter_map(CheckCompoundPattern::replacement_start)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
            check_compound_patterns: directives.check_compound_patterns,
            ignore: directives.ignore,
            try_chars: directives.try_chars,
            neighbor_key_groups: directives.neighbor_key_groups,
            enable_split_suggestions: directives.enable_split_suggestions,
            rep_table: directives.rep_table,
            map_table: directives.map_table,
            max_diff: directives.max_diff,
            max_ngram_suggestions: directives.max_ngram_suggestions,
            only_max_diff: directives.only_max_diff,
            no_suggest: directives.no_suggest,
            sub_standard: directives.sub_standard,
            iconv: directives.iconv,
            oconv: directives.oconv,
            full_strip: directives.full_strip,
            language: directives.language,
            alternate_casing: directives.alternate_casing,
        };
        dictionary.summarize_affixes(if dictionary.complex_prefixes {
            &self.prefixes.continuation_flags
        } else {
            &self.suffixes.continuation_flags
        });
        dictionary
    }
}

fn late_directive(directive: &str, lines: &Lines<'_>) -> ImportError {
    lines.error(format!(
        "{directive} directive should occur at most once, and in the first \
         {MAX_PROLOGUE_SCAN_WINDOW} bytes of the *.aff file"
    ))
}

fn at_least_one(number: i32) -> usize {
    usize::try_from(number).unwrap_or(0).max(1)
}

fn parse_key_groups(argument: &str) -> Vec<Vec<char>> {
    let mut groups: Vec<Vec<char>> = argument.split('|').map(to_chars).collect();
    while groups.last().is_some_and(Vec::is_empty) {
        groups.pop();
    }
    groups
}

fn parse_map_entry(line: &str, lines: &Lines<'_>) -> Loaded<Vec<Vec<char>>> {
    let mut entry = Vec::new();
    let mut rest = lines.first_argument(line)?;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        if c == '(' {
            let (text, after) = rest
                .split_once(')')
                .ok_or_else(|| lines.error(format!("Unclosed parenthesis: {line}")))?;
            entry.push(to_chars(text));
            rest = after;
        } else {
            entry.push(vec![c]);
        }
    }
    Ok(entry)
}

fn parse_compound_rules(
    line: &str,
    lines: &mut Lines<'_>,
    flag_parsing: FlagParsing,
) -> Loaded<Vec<CompoundRule>> {
    let count = lines.count(line)?;
    if count < 0 {
        return Err(lines.error(format!("Bad rule count: {count}")));
    }
    let mut rules = Vec::new();
    for _ in 0..count {
        let line = lines.require()?;
        let rule = CompoundRule::new(lines.single_argument(line)?, flag_parsing);
        rules.push(lines.check(rule)?);
    }
    Ok(rules)
}

fn parse_conversions(
    line: &str,
    lines: &mut Lines<'_>,
    options: ImportOptions,
) -> Loaded<ConvTable> {
    let mut mappings = BTreeMap::new();
    for _ in 0..lines.count(line)? {
        let line = lines.require()?;
        let parts = lines.split_by_space(line, 3, 3)?;
        let previous = mappings.insert(to_chars(parts[1]), to_chars(parts[2]));
        if previous.is_some() && !options.tolerate_duplicate_conversion_mappings {
            let message = format!("duplicate mapping specified for: {}", parts[1]);
            return Err(lines.error(message));
        }
    }
    Ok(ConvTable::new(mappings))
}

fn parse_breaks(line: &str, lines: &mut Lines<'_>) -> Loaded<Breaks> {
    let mut breaks = Breaks {
        starting: Vec::new(),
        ending: Vec::new(),
        middle: Vec::new(),
    };
    for _ in 0..lines.count(line)? {
        let line = lines.require()?;
        let text = lines.single_argument(line)?;
        let (list, text) = if let Some(text) = text.strip_prefix('^') {
            (&mut breaks.starting, text)
        } else if let Some(text) = text.strip_suffix('$') {
            (&mut breaks.ending, text)
        } else {
            (&mut breaks.middle, text)
        };
        let text = to_chars(text);
        // An empty break would be tried again and again.
        if !text.is_empty() && !list.contains(&text) {
            list.push(text);
        }
    }
    Ok(breaks)
}

/// Resolves escapes, marks the boundaries between word, flags, and morphological data,
/// and adds the result to the text.
fn unescape_entry(entry: &str, unescaped: &mut String) {
    let word_end = morph_boundary(entry);
    // All special characters are ASCII, so they cannot be a part of another one.
    let bytes = entry.as_bytes();
    let mut copied = 0;
    let mut index = 0;
    while index < word_end {
        let c = char::from(bytes[index]);
        let is_escape = c == '\\' && index + 1 < bytes.len();
        let is_separator = c == '/' && index > 0;
        if is_escape || is_separator || should_skip(c) {
            unescaped.push_str(&entry[copied..index]);
            copied = index + 1;
        }
        if is_separator {
            unescaped.push(FLAG_SEPARATOR);
        }
        // The character after an escape stands for itself.
        index += if is_escape { 2 } else { 1 };
    }
    unescaped.push_str(&entry[copied..index.max(word_end)]);
    unescaped.push(MORPH_SEPARATOR);
    unescaped.extend(entry[word_end..].split(should_skip));
}

/// Some dictionaries contain binary data.
fn should_skip(c: char) -> bool {
    c == FLAG_SEPARATOR || c == MORPH_SEPARATOR
}

/// The position of the white space before the morphological data.
fn morph_boundary(line: &str) -> usize {
    let mut start = 0;
    while let Some(found) = line[start..]
        .bytes()
        .position(|b| matches!(b, b' ' | b'\t'))
    {
        let position = start + found;
        if line.as_bytes()[position] == b'\t' {
            return position;
        }
        let mut next = line[position + 1..].chars();
        if position > 0
            && next.next().is_some_and(is_letter)
            && next.next().is_some_and(is_letter)
            && next.next() == Some(':')
        {
            return position;
        }
        start = position + 1;
    }
    line.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_end_like_in_java() {
        let mut lines = Lines::new("a\r\nb\rc\n\nd");
        let mut all = Vec::new();
        while let Some(line) = lines.next() {
            all.push(line);
        }
        assert_eq!(all, ["a", "b", "c", "", "d"]);
        assert_eq!(lines.number, 5);
        assert_eq!(Lines::new("").next(), None);
    }

    #[test]
    fn unescapes_entries() {
        for (entry, expected) in [
            ("word", "word\u{1e}"),
            ("word/AB", "word\u{1f}AB\u{1e}"),
            ("/word", "/word\u{1e}"),
            ("km\\/h/A", "km/h\u{1f}A\u{1e}"),
            ("a b/A po:noun", "a b\u{1f}A\u{1e} po:noun"),
            ("word\tany thing", "word\u{1e}\tany thing"),
            ("word\\", "word\\\u{1e}"),
            ("w\u{1f}ord", "word\u{1e}"),
        ] {
            let mut unescaped = String::new();
            unescape_entry(entry, &mut unescaped);
            assert_eq!(unescaped, expected, "{entry}");
        }
    }

    #[test]
    fn control_characters_can_break_the_order() {
        // A separator ends each entry, so the line of `a` sorts after that of `a\0`.
        let error = crate::import(b"", b"2\nab\na\0\na\n").expect_err("the order is wrong");
        assert_eq!(error.message(), "out of order: \"a\" < \"a\\0\"");
    }
}
