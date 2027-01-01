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

//! Reading of dictionary files.

use std::collections::hash_map::Entry;

use rustc_hash::{FxHashMap, FxHashSet};

use super::affix_file::{AliasIndex, Aliases};
use super::lines::Lines;
use super::{Loaded, Loader, MAX_PHONETIC_RULES_SIZE, TOO_LONG};
use crate::MAX_GROWTH;
use crate::chars::{is_letter, is_whitespace, strip, to_chars, trim};
use crate::dictionary::Dictionary;
use crate::error::{ImportError, SourceFile};
use crate::flags::{Flag, HIDDEN_FLAG};
use crate::rep_entry::RepEntry;
use crate::word_case::WordCase;
use crate::word_storage::{Builder, EntryFlags};

/// Flag separator after escaping.
const FLAG_SEPARATOR: char = '\u{1f}';
/// Separator for the boundary of an entry, possibly followed by morphological data.
const MORPH_SEPARATOR: char = '\u{1e}';
/// [`HIDDEN_FLAG`] as it appears in an escaped entry.
const HIDDEN_FLAG_CHAR: char = '\u{ffe7}';

/// The beginning of morphological data that tells how a word is pronounced.
const PRONUNCIATION: &str = "ph:";

/// The normalized lines of dictionary files, one after another in the same text.
#[derive(Default)]
pub(super) struct Entries {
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

    pub(super) fn sort(&mut self) {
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

/// The flags or the morphological data of an entry. Many entries can share an alias with
/// much data.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Source<'e> {
    Text(&'e str),
    Alias(AliasIndex),
}

impl<'e> Source<'e> {
    fn of_flags(aliases: &Aliases, flags: &'e str) -> Result<Self, String> {
        let flags = strip(flags);
        if aliases.is_empty() || flags.is_empty() {
            return Ok(Self::Text(flags));
        }
        aliases.index(flags).map(Self::Alias)
    }

    fn of_morph_data(aliases: &Aliases, data: &'e str) -> Result<Self, String> {
        if aliases.is_empty() {
            return Ok(Self::Text(data));
        }
        match aliases.find(trim(data)) {
            Some(alias) => alias.map(Self::Alias),
            None => Ok(Self::Text(data)),
        }
    }

    fn resolve<'t>(self, aliases: &'t Aliases) -> &'t str
    where
        'e: 't,
    {
        match self {
            Self::Text(text) => text,
            Self::Alias(alias) => aliases.get(alias),
        }
    }
}

/// The distinct morphological data of all entries.
struct MorphData<'e> {
    /// The first one is empty.
    texts: Vec<String>,
    ids: FxHashMap<String, u32>,
    /// The ids for data as it is written in an entry, unless the entry also has a
    /// pronunciation, which adds something for every word.
    ids_by_source: FxHashMap<Source<'e>, u32>,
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

impl Loader {
    /// Normalizes the entries of a dictionary file, so that they can be sorted.
    pub(super) fn collect_entries(&mut self, text: &str, entries: &mut Entries) -> Loaded<()> {
        entries.text.reserve(text.len() + text.len() / 4);
        let mut word = Vec::new();
        let mut aliases_without_custom_data = FxHashSet::default();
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
                && let Some((_, data)) = split_once(&entries.text[start..], MORPH_SEPARATOR)
                && !data.is_empty()
            {
                let source =
                    Source::of_morph_data(&self.morph_aliases, data).map_err(|message| {
                        ImportError::new(SourceFile::Dictionary, Some(lines.number), message)
                    })?;
                let is_new = match source {
                    Source::Text(_) => true,
                    Source::Alias(alias) => aliases_without_custom_data.insert(alias),
                };
                self.has_custom_morph_data = is_new
                    && morph_fields(source.resolve(&self.morph_aliases))
                        .any(|field| !field.starts_with(PRONUNCIATION));
            }
            self.collect_normalized_entry(entries, start, &mut word)
                .map_err(|message| {
                    ImportError::new(SourceFile::Dictionary, Some(lines.number), message)
                })?;
        }
        Ok(())
    }

    /// Normalizes the entry that starts at the given position of the text. `word` is a
    /// buffer for its characters.
    fn collect_normalized_entry(
        &self,
        entries: &mut Entries,
        start: usize,
        word: &mut Vec<char>,
    ) -> Result<(), String> {
        let line = &entries.text[start..];
        let flags = split_once(line, FLAG_SEPARATOR);
        let has_flags = flags.is_some();
        let (text, _) = flags
            .or_else(|| split_once(line, MORPH_SEPARATOR))
            .unwrap_or((line, ""));
        let mut end = start + text.len();
        if end == start {
            entries.text.truncate(start);
            return Ok(());
        }
        word.clear();
        word.extend(entries.text[start..end].chars());
        let cleaning = self.input_cleaning();
        if cleaning.is_needed(word) {
            *word = cleaning.clean(word).ok_or(TOO_LONG)?;
            let cleaned: String = word.iter().collect();
            entries.text.replace_range(start..end, &cleaned);
            end = start + cleaned.len();
        }
        entries.finish_line(start);
        let word_case = WordCase::of(word);
        if word_case == WordCase::Mixed || word_case == WordCase::Upper && has_flags {
            let hidden_start = entries.text.len();
            let title = self.directives.casing.to_title_case(word);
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
        Ok(())
    }

    pub(super) fn finish(mut self, entries: &Entries) -> Loaded<Dictionary> {
        let error = |message| ImportError::new(SourceFile::Dictionary, None, message);
        let mut words = Builder::new(entries.lines.len(), self.has_custom_morph_data);
        let mut flag_ids = FxHashMap::default();
        let mut morph_data = MorphData::default();
        let mut word_chars = Vec::new();
        for line in entries.iter() {
            let (entry, data) = split_once(line, MORPH_SEPARATOR).unwrap_or((line, ""));
            let (word, flags) = match split_once(entry, FLAG_SEPARATOR) {
                Some((word, flags)) => {
                    let (is_hidden, flags) = match flags.strip_prefix(HIDDEN_FLAG_CHAR) {
                        Some(flags) => (true, flags),
                        None => (false, flags),
                    };
                    let source = Source::of_flags(&self.aliases, flags).map_err(error)?;
                    let known = match flag_ids.entry((is_hidden, source)) {
                        Entry::Occupied(known) => *known.get(),
                        Entry::Vacant(new) => {
                            let flags = self.read_entry_flags(is_hidden, source);
                            *new.insert(flags.map_err(error)?)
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

    fn read_entry_flags(
        &mut self,
        is_hidden: bool,
        source: Source<'_>,
    ) -> Result<EntryFlags, String> {
        let flags = source.resolve(&self.aliases);
        let mut flags = self.directives.flag_parsing.parse_flags(flags)?;
        if is_hidden {
            flags.push(HIDDEN_FLAG);
        }
        let not_suggested = self.non_suggestible_flags();
        Ok(EntryFlags {
            is_hidden: flags.contains(&HIDDEN_FLAG),
            is_not_suggested: flags.iter().any(|flag| not_suggested.contains(flag)),
            flag_set: self.flags.add(flags)?,
        })
    }

    fn non_suggestible_flags(&self) -> Vec<Flag> {
        let directives = &self.directives;
        [
            Some(HIDDEN_FLAG),
            directives.no_suggest,
            directives.forbidden_word,
            directives.only_in_compound,
            directives.sub_standard,
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Returns the id of the morphological data of an entry.
    fn read_morph_data<'e>(
        &mut self,
        word: &str,
        data: &'e str,
        known: &mut MorphData<'e>,
    ) -> Result<u32, String> {
        let source = Source::of_morph_data(&self.morph_aliases, data)?;
        if let Some(&id) = known.ids_by_source.get(&source) {
            return Ok(id);
        }
        let (pronunciations, mut fields): (Vec<&str>, Vec<&str>) =
            morph_fields(source.resolve(&self.morph_aliases))
                .partition(|field| field.starts_with(PRONUNCIATION));
        fields.sort_unstable();
        let id = known.add(fields.join(" "));
        if pronunciations.is_empty() {
            known.ids_by_source.insert(source, id);
            return Ok(id);
        }
        let is_title = WordCase::of(&to_chars(word)) == WordCase::Title;
        let mut replacements = Vec::new();
        for field in pronunciations {
            let pronunciation = &field[PRONUNCIATION.len()..];
            let first = replacements.len();
            self.add_phonetic_replacements(word, is_title, pronunciation, &mut replacements);
            let sizes = replacements[first..].iter().map(RepEntry::size);
            self.phonetic_rules_size += sizes.sum::<usize>();
            if self.phonetic_rules_size > MAX_PHONETIC_RULES_SIZE {
                return Err("Too many pronunciations".to_owned());
            }
        }
        self.directives.rep_table.append(&mut replacements);
        Ok(id)
    }

    /// Adds replacements for a pronunciation, for example "pretty ph:prity
    /// ph:priti->pretti" to suggest both prity->pretty and pritier->prettiest.
    fn add_phonetic_replacements(
        &self,
        word: &str,
        is_title: bool,
        pronunciation: &str,
        replacements: &mut Vec<RepEntry>,
    ) {
        let (pattern, replacement) = match pronunciation.split_once("->") {
            Some((pattern, replacement)) if !pattern.is_empty() => (pattern, replacement),
            _ => (pronunciation, word),
        };
        // Such a rule is never used. A long word can have many pronunciations.
        let max_length = pattern.chars().count() + MAX_GROWTH;
        if replacement.chars().nth(max_length).is_some() {
            return;
        }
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
        let casing = self.directives.casing;
        // Capitalize lowercase patterns for capitalized words to support good
        // suggestions also for capitalized misspellings. For example, "Wednesday
        // ph:wendsay" results in wendsay -> Wednesday and Wendsay -> Wednesday.
        if is_title && WordCase::of(&pattern) == WordCase::Lower {
            // Add also the lowercase word in the case of German or Hungarian to
            // support lowercase suggestions lowercased by compound word generation or
            // derivational suffixes, for example by the adjectival suffix "-i" of
            // geographical names in Hungarian: Massachusetts ph:messzecsuzec
            // messzecsuzeci -> massachusettsi (adjective). For lowercasing by
            // conditional PFX rules, see for example the germancompounding test.
            if self.directives.has_language(&["de", "hu"]) {
                let lower = casing.to_lower_case(&replacement);
                let entry = RepEntry::new(&text(&pattern), &text(&lower));
                replacements.push(entry);
            }
            let title = casing.to_title_case(&pattern);
            let entry = RepEntry::new(&text(&title), &text(&replacement));
            replacements.push(entry);
        }
        let entry = RepEntry::new(&text(&pattern), &text(&replacement));
        replacements.push(entry);
    }
}

/// The valid parts of morphological data.
fn morph_fields(data: &str) -> impl Iterator<Item = &str> {
    data.split(is_whitespace).filter(|field| {
        let mut chars = field.chars();
        chars.next().is_some_and(is_letter)
            && chars.next().is_some_and(is_letter)
            && chars.next() == Some(':')
            && chars.next().is_some()
    })
}

/// Resolves escapes, marks the boundaries between word, flags, and morphological data,
/// and adds the result to the text.
fn unescape_entry(entry: &str, unescaped: &mut String) {
    let word_end = morph_boundary(entry);
    // All special characters are ASCII, so they cannot be a part of another one.
    let bytes = entry.as_bytes();
    let is_special = |&byte: &u8| matches!(byte, b'\\' | b'/') || is_boundary(byte);
    let mut copied = 0;
    let mut index = 0;
    // Most entries have at most one special character, the slash before the flags.
    while let Some(rest) = bytes.get(index..word_end)
        && let Some(offset) = rest.iter().position(is_special)
    {
        index += offset;
        let is_escape = bytes[index] == b'\\' && index + 1 < bytes.len();
        let is_separator = bytes[index] == b'/' && index > 0;
        if is_escape || is_separator || is_boundary(bytes[index]) {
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
    let data = &entry[word_end..];
    unescaped.extend(data.split([FLAG_SEPARATOR, MORPH_SEPARATOR]));
}

/// Whether the byte is a separator. Some dictionaries contain binary data, in which it is
/// left out.
fn is_boundary(byte: u8) -> bool {
    [FLAG_SEPARATOR, MORPH_SEPARATOR].contains(&char::from(byte))
}

/// Like [`str::split_once`], but faster for the few bytes of an entry.
fn split_once(text: &str, separator: char) -> Option<(&str, &str)> {
    let mut bytes = text.bytes();
    let position = bytes.position(|byte| char::from(byte) == separator)?;
    Some((&text[..position], &text[position + 1..]))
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
            ("Öl\\é/A/B", "Ölé\u{1f}A\u{1f}B\u{1e}"),
            ("a\\ po:b", "a \u{1e} po:b"),
            ("a\u{1e}/A po:b\u{1f}\u{1e}c", "a\u{1f}A\u{1e} po:bc"),
            // An escaped separator is a part of the word.
            ("a\\\u{1e}b/A", "a\u{1e}b\u{1f}A\u{1e}"),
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
