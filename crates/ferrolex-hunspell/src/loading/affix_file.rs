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

//! Reading of affix files.

use std::collections::BTreeMap;

use rustc_hash::FxHashSet;

use super::lines::{Lines, first_word};
use super::{AffixRules, ImportOptions, Loaded, Loader, MAX_PROLOGUE_SCAN_WINDOW, TOO_LONG};
use crate::MAX_GROWTH;
use crate::affix_condition::{AffixCondition, AffixKind};
use crate::chars::{parse_int, split_by_space, to_chars, trim};
use crate::check_compound_pattern::CheckCompoundPattern;
use crate::compound_rule::CompoundRule;
use crate::conv_table::ConvTable;
use crate::dictionary::{Affix, AffixId, ConditionId, StripId};
use crate::directives::Breaks;
use crate::error::ImportError;
use crate::flag_enumerator::FlagSetId;
use crate::flags::{Flag, FlagParsing, SpecialFlags};
use crate::pattern::PatternError;
use crate::rep_entry::RepEntry;
use crate::word_case::Casing;

/// Numbered replacements of the `AF` and `AM` directives.
#[derive(Default)]
pub(super) struct Aliases {
    /// The announced number of aliases, or `None` before the first directive.
    capacity: Option<usize>,
    values: Vec<String>,
}

/// The position of an alias in the table. The same number can be written in many ways, for
/// example with zeros at the start, so only this can tell whether an alias is known.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct AliasIndex(usize);

impl Aliases {
    pub(super) fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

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

    pub(super) fn get(&self, index: AliasIndex) -> &str {
        &self.values[index.0]
    }

    /// The alias with a number.
    pub(super) fn index(&self, number: &str) -> Result<AliasIndex, String> {
        self.find(number)
            .unwrap_or_else(|| Err(format!("Alias number expected: {number}")))
    }

    /// The alias with a number, or `None` if the text is not a number.
    pub(super) fn find(&self, number: &str) -> Option<Result<AliasIndex, String>> {
        let id = parse_int(number)?;
        let index = usize::try_from(id)
            .ok()
            .and_then(|id| id.checked_sub(1))
            .filter(|&index| index < self.values.len());
        Some(index.map_or_else(
            || Err(format!("Bad alias number: {id}")),
            |index| Ok(AliasIndex(index)),
        ))
    }
}

impl Loader {
    pub(super) fn read_affix_file(&mut self, text: &str) -> Loaded<()> {
        let mut lines = Lines::new(text.strip_prefix('\u{feff}').unwrap_or(text));
        while let Some(line) = lines.next() {
            let line = trim(line);
            if !line.is_empty() {
                self.read_directive(line, &mut lines)?;
            }
        }
        Ok(())
    }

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
                directives.casing = Casing::of_language(language);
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

    /// The flags after the text of an affix.
    fn continuation_class(&mut self, kind: AffixKind, flags: &str) -> Result<FlagSetId, String> {
        let flag_parsing = self.directives.flag_parsing;
        if self.aliases.is_empty() {
            return self.add_continuation_class(kind, flag_parsing.parse_flags(flags)?);
        }
        // Many affixes can share an alias with many flags.
        let alias = self.aliases.index(flags)?;
        let key = (kind, flag_parsing, alias);
        if let Some(&known) = self.continuation_classes.get(&key) {
            return Ok(known);
        }
        let flags = flag_parsing.parse_flags(self.aliases.get(alias))?;
        let id = self.add_continuation_class(kind, flags)?;
        self.continuation_classes.insert(key, id);
        Ok(id)
    }

    fn add_continuation_class(
        &mut self,
        kind: AffixKind,
        flags: Vec<Flag>,
    ) -> Result<FlagSetId, String> {
        self.rules_mut(kind).continuation_flags.extend(&flags);
        self.flags.add(flags)
    }

    fn parse_affix_rule(
        &mut self,
        arguments: &[&str],
        kind: AffixKind,
        is_cross_product: bool,
    ) -> Result<(), String> {
        let flag_parsing = self.directives.flag_parsing;
        let flag = flag_parsing.parse_flag(arguments[1])?;
        let without_zero = |text| if text == "0" { "" } else { text };
        let strip = without_zero(arguments[2]);
        // First parse the continuation classes out of the affix.
        let (text, append) = match arguments[3].rsplit_once('/') {
            Some((text, flags)) => (text, self.continuation_class(kind, flags)?),
            None => (arguments[3], FlagSetId::EMPTY),
        };

        let condition = arguments.get(4).copied().unwrap_or(".");
        let condition = self.condition_id(kind, strip, condition)?;
        let strip = self.strip_id(strip)?;
        if to_java_short(append.0 as usize).is_none() {
            return Err("Too many unique append flags".to_owned());
        }

        let mut text = to_chars(without_zero(text));
        let cleaning = self.input_cleaning();
        if cleaning.is_needed(&text) {
            text = cleaning.clean(&text).ok_or(TOO_LONG)?;
        }
        // Affixes are removed from a word again and again.
        if text.len() > MAX_GROWTH {
            return Err("The affix is too long".to_owned());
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
        self.rules_mut(kind)
            .by_text
            .entry(text)
            .or_default()
            .push(AffixId(id));
        Ok(())
    }

    fn rules_mut(&mut self, kind: AffixKind) -> &mut AffixRules {
        match kind {
            AffixKind::Prefix => &mut self.prefixes,
            AffixKind::Suffix => &mut self.suffixes,
        }
    }

    fn condition_id(
        &mut self,
        kind: AffixKind,
        strip: &str,
        condition: &str,
    ) -> Result<ConditionId, String> {
        let key = AffixCondition::unique_key(kind, strip, condition);
        if let Some(&id) = self.condition_ids.get(&key) {
            return Ok(id);
        }
        let id = to_java_short(self.conditions.len()).ok_or("Too many patterns")?;
        let id = ConditionId(id);
        let condition = AffixCondition::compile(kind, strip, condition)
            .map_err(|PatternError(message)| format!("Invalid condition: {message}"))?;
        self.conditions.push(condition);
        self.condition_ids.insert(key, id);
        Ok(id)
    }

    fn strip_id(&mut self, strip: &str) -> Result<StripId, String> {
        if let Some(&id) = self.strip_ids.get(strip) {
            return Ok(id);
        }
        let id = u16::try_from(self.strip_ids.len()).map_err(|_| "Too many unique strips")?;
        let id = StripId(id);
        if strip.chars().count() > MAX_GROWTH {
            return Err("The text that the affix replaces is too long".to_owned());
        }
        self.strip_data.extend(strip.chars());
        self.strip_offsets.push(self.strip_data.len());
        self.strip_ids.insert(strip.to_owned(), id);
        Ok(id)
    }
}

/// Lucene stores some ids in a signed 16-bit number, which limits what it can load.
fn to_java_short(id: usize) -> Option<u16> {
    i16::try_from(id).ok().map(i16::unsigned_abs)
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
    let mut known = FxHashSet::default();
    for _ in 0..lines.count(line)? {
        let line = lines.require()?;
        let text = lines.single_argument(line)?;
        if !known.insert(text) {
            continue;
        }
        let (list, text) = if let Some(text) = text.strip_prefix('^') {
            (&mut breaks.starting, text)
        } else if let Some(text) = text.strip_suffix('$') {
            (&mut breaks.ending, text)
        } else {
            (&mut breaks.middle, text)
        };
        let text = to_chars(text);
        // An empty break would be tried again and again.
        if !text.is_empty() {
            list.push(text);
        }
    }
    Ok(breaks)
}
