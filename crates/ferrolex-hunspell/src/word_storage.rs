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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/WordStorage.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Memory-efficient storage of the dictionary entries.

use std::borrow::Cow;

use crate::flag_enumerator::FlagSetId;
use crate::hash_filter::HashFilter;

const OFFSET_BITS: u32 = 25;
const OFFSET_MASK: u32 = (1 << OFFSET_BITS) - 1;
const COLLISION_MASK: u32 = 0x40;
const SUGGESTIBLE_MASK: u32 = 0x20;
const MAX_STORED_LENGTH: u32 = SUGGESTIBLE_MASK - 1;
const MAX_COLLISIONS: u8 = 20;

/// The inverse of 31 modulo 2^32.
const INVERSE_31: u32 = 0xbdef_7bdf;

/// Java's hash of a string: a polynomial in 31, so that it can follow changes at both
/// ends of the word.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(crate) struct WordHash(u32);

impl WordHash {
    pub(crate) fn of(word: &[char]) -> Self {
        Self::default().followed_by(word)
    }

    /// The hash of the word with more characters at the end.
    pub(crate) fn followed_by(self, chars: &[char]) -> Self {
        Self(chars.iter().fold(self.0, |hash, &c| {
            hash.wrapping_mul(31).wrapping_add(u32::from(c))
        }))
    }

    /// The hash of the word with another word of the given length at the end.
    pub(crate) fn followed_by_word(self, other: Self, length: usize) -> Self {
        let length = u32::try_from(length).unwrap_or(u32::MAX);
        let weight = 31_u32.wrapping_pow(length);
        Self(self.0.wrapping_mul(weight).wrapping_add(other.0))
    }

    /// The hash of the word followed by an ending.
    pub(crate) fn joined_with(self, ending: EndingHash) -> Self {
        Self(self.0.wrapping_mul(ending.weight).wrapping_add(ending.hash))
    }

    /// The hash of the word without its last character.
    pub(crate) fn without_last(self, c: char) -> Self {
        Self(self.0.wrapping_sub(u32::from(c)).wrapping_mul(INVERSE_31))
    }

    /// The hash with evenly distributed bits.
    pub(crate) fn mixed(self) -> u64 {
        let hash = u64::from(self.0).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        (hash ^ hash >> 32).wrapping_mul(0xd6e8_feb8_6659_fd93)
    }

    /// The index in a hash table.
    fn place(self, table_length: usize) -> usize {
        // Java's remainder has the sign of the hash, which Lucene then drops.
        self.0.cast_signed().unsigned_abs() as usize % table_length
    }
}

/// The hash of the ending of a word, which can be read backwards.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct EndingHash {
    hash: u32,
    /// The weight of the character before the ending.
    weight: u32,
}

impl EndingHash {
    pub(crate) const EMPTY: Self = Self { hash: 0, weight: 1 };

    pub(crate) fn preceded_by(self, c: char) -> Self {
        Self {
            hash: u32::from(c)
                .wrapping_mul(self.weight)
                .wrapping_add(self.hash),
            weight: self.weight.wrapping_mul(31),
        }
    }
}

/// A data structure for memory-efficient word storage and fast lookup and
/// enumeration. Each dictionary entry is stored as:
///
/// 1. the last character
/// 2. a pointer to a similar entry for the prefix (all characters except the last
///    one)
/// 3. value data: a list of numbers representing word flags and morphological
///    data, and a pointer to hash collisions, if any
///
/// There is only one entry for each prefix, so it is like a trie, but a reversed
/// one: each node points to a single previous node instead of several following
/// ones. For example, "abc" and "abd" point to the same prefix entry "ab" which
/// points to "a" which points to 0.
///
/// The order of the hash table decides in which order suggestions see the words, so
/// the table has the same layout as in Lucene.
#[derive(Debug)]
pub(crate) struct WordStorage {
    max_entry_length: usize,
    pub(crate) has_custom_morph_data: bool,
    /// A map from a word's hash (modulo the length) to a number with:
    ///
    /// - in the lower [`OFFSET_BITS`] the offset in `word_data` of the last entry
    ///   with this hash
    /// - in the remaining bits whether there are other entries with the same hash,
    ///   whether the entry makes sense in suggestions, and the length of the entry
    ///   or [`MAX_STORED_LENGTH`] if it is longer
    hash_table: Box<[u32]>,
    /// Rules out most of the words that are not in the dictionary.
    filter: HashFilter,
    /// The word entries, with all numbers in a variable-length format:
    ///
    /// - the word's last character
    /// - the distance to the entry for the same word without the last character, or
    ///   to 0 for single-character entries
    /// - for entries with a hash collision only: one byte with the upper bits of the
    ///   hash table for the previous entry with the same hash, and the distance to it
    /// - for entries with word forms only: the form data, preceded by its length
    word_data: Box<[u8]>,
}

/// A word in two parts, so that affixes can be exchanged without copying the word.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Joined<'w> {
    first: &'w [char],
    second: &'w [char],
    hash: WordHash,
}

impl<'w> Joined<'w> {
    pub(crate) fn new(first: &'w [char], second: &'w [char]) -> Self {
        Self::with_hash(first, second, WordHash::of(first).followed_by(second))
    }

    /// `hash` is the hash of the whole word.
    pub(crate) fn with_hash(first: &'w [char], second: &'w [char], hash: WordHash) -> Self {
        debug_assert_eq!(hash, WordHash::of(first).followed_by(second));
        Self {
            first,
            second,
            hash,
        }
    }

    pub(crate) fn hash(self) -> WordHash {
        self.hash
    }

    fn chars(self) -> impl DoubleEndedIterator<Item = char> + Clone + 'w {
        self.first.iter().chain(self.second).copied()
    }

    /// The word in one piece.
    pub(crate) fn to_word(self) -> Cow<'w, [char]> {
        match (self.first, self.second) {
            (word, []) | ([], word) => Cow::Borrowed(word),
            (first, second) => Cow::Owned([first, second].concat()),
        }
    }
}

/// The homonyms of a dictionary word.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Forms<'d> {
    data: &'d [u8],
    position: usize,
    count: u32,
    has_custom_morph_data: bool,
}

/// A homonym: the id of its flag set and the id of its morphological data, which is
/// 0 if there is none.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Form {
    pub(crate) flag_set: FlagSetId,
    pub(crate) morph_data_id: u32,
}

impl<'d> Forms<'d> {
    pub(crate) fn len(self) -> usize {
        self.count as usize
    }

    pub(crate) fn iter(self) -> impl Iterator<Item = Form> + 'd {
        let mut reader = Reader {
            data: self.data,
            position: self.position,
        };
        (0..self.count).map(move |_| Form {
            flag_set: FlagSetId(reader.read()),
            morph_data_id: if self.has_custom_morph_data {
                reader.read()
            } else {
                0
            },
        })
    }
}

/// A dictionary entry during enumeration.
pub(crate) struct Entry<'e> {
    pub(crate) root: &'e [char],
    pub(crate) forms: Forms<'e>,
}

impl WordStorage {
    /// Whether there can be a word with this hash.
    pub(crate) fn might_contain(&self, hash: WordHash) -> bool {
        self.filter.might_contain(hash)
    }

    /// The number of entries in the dictionary file, including homonyms, and of those that
    /// were added for other capitalizations.
    pub(crate) fn entry_count(&self) -> usize {
        self.hash_table.len()
    }

    /// The hashes of all words.
    pub(crate) fn filter(&self) -> &HashFilter {
        &self.filter
    }

    pub(crate) fn lookup(&self, word: Joined<'_>) -> Option<Forms<'_>> {
        if !self.filter.might_contain(word.hash) {
            return None;
        }
        let entry_code = self.hash_table[word.hash.place(self.hash_table.len())];
        let length = word.first.len() + word.second.len();
        let mut prefix = word.chars();
        let last_char = prefix.next_back()?;
        let mut position = entry_code & OFFSET_MASK;
        if position == 0 {
            // The filter can be wrong, no word has such a hash.
            return None;
        }
        let mut mask = entry_code >> OFFSET_BITS;
        loop {
            let mut reader = self.reader(position);
            let c = reader.read();
            let previous = position - reader.read();
            let is_last = mask & COLLISION_MASK == 0;
            let might_match = c == u32::from(last_char) && has_length(mask, length);
            if !is_last {
                mask = u32::from(reader.byte());
                position -= reader.read();
            }
            if might_match && self.is_same_text(prefix.clone(), previous) {
                return Some(self.forms(reader));
            }
            if is_last {
                return None;
            }
        }
    }

    /// Calls the processor for every dictionary entry with a length within the
    /// range, both ends inclusive.
    ///
    /// With `suggestible_only`, entries are left out that have no alternative
    /// without the flags NOSUGGEST, FORBIDDENWORD, or ONLYINCOMPOUND.
    pub(crate) fn process_words<E>(
        &self,
        min_length: usize,
        max_length: usize,
        suggestible_only: bool,
        mut processor: impl FnMut(Entry<'_>) -> Result<(), E>,
    ) -> Result<(), E> {
        let max_length = max_length.min(self.max_entry_length);
        let mut chars = vec!['\0'; max_length];
        for &entry_code in &self.hash_table {
            let mut position = entry_code & OFFSET_MASK;
            let mut mask = entry_code >> OFFSET_BITS;
            while position != 0 && max_length > 0 {
                let mut start = max_length - 1;
                let mut reader = self.reader(position);
                chars[start] = to_char(reader.read());
                let mut previous = position - reader.read();
                let is_last = mask & COLLISION_MASK == 0;
                let might_match = (!suggestible_only || mask & SUGGESTIBLE_MASK != 0)
                    && has_length_in_range(mask, min_length, max_length);
                if !is_last {
                    mask = u32::from(reader.byte());
                    position -= reader.read();
                }
                if might_match {
                    while previous != 0 && start > 0 {
                        let mut reader = self.reader(previous);
                        start -= 1;
                        chars[start] = to_char(reader.read());
                        previous -= reader.read();
                    }
                    if previous == 0 {
                        processor(Entry {
                            root: &chars[start..],
                            forms: self.forms(reader),
                        })?;
                    }
                }
                if is_last {
                    break;
                }
            }
        }
        Ok(())
    }

    /// All distinct beginnings of the entries, including the whole words. Each of them is a
    /// pair of its last letter and the hash of the text before it.
    pub(crate) fn beginnings(&self) -> Vec<(WordHash, char)> {
        let mut positions = Vec::new();
        for &entry_code in &self.hash_table {
            if entry_code == 0 {
                continue;
            }
            let mut position = entry_code & OFFSET_MASK;
            let mut mask = entry_code >> OFFSET_BITS;
            positions.push(position);
            while mask & COLLISION_MASK != 0 {
                let mut reader = self.reader(position);
                reader.read();
                reader.read();
                mask = u32::from(reader.byte());
                position -= reader.read();
                positions.push(position);
            }
        }
        // The entries were stored in alphabetical order. Each of them follows the data
        // for the characters that it does not share with the entry before.
        positions.sort_unstable();
        let mut beginnings = Vec::new();
        let mut path: Vec<(u32, WordHash)> = Vec::new();
        let mut added = Vec::new();
        let mut last_entry = 0;
        for entry in positions {
            let mut position = entry;
            while position > last_entry {
                let mut reader = self.reader(position);
                added.push((position, to_char(reader.read())));
                position -= reader.read();
            }
            while path.pop_if(|(shared, _)| *shared > position).is_some() {}
            let mut hash = path.last().map_or(WordHash::default(), |&(_, hash)| hash);
            for (position, c) in added.drain(..).rev() {
                beginnings.push((hash, c));
                hash = hash.followed_by(&[c]);
                path.push((position, hash));
            }
            last_entry = entry;
        }
        beginnings
    }

    fn reader(&self, position: u32) -> Reader<'_> {
        Reader {
            data: &self.word_data,
            position: position as usize,
        }
    }

    fn forms<'d>(&'d self, mut reader: Reader<'d>) -> Forms<'d> {
        let length = reader.read();
        let count = if self.has_custom_morph_data {
            length / 2
        } else {
            length
        };
        Forms {
            data: &self.word_data,
            position: reader.position,
            count,
            has_custom_morph_data: self.has_custom_morph_data,
        }
    }

    fn is_same_text(&self, text: impl DoubleEndedIterator<Item = char>, mut position: u32) -> bool {
        for expected in text.rev() {
            if position == 0 {
                return false;
            }
            // Most characters and distances take up one byte each.
            if let Some(&[c, distance]) = self.word_data[position as usize..].first_chunk()
                && (c | distance) & 0x80 == 0
            {
                if u32::from(c) != u32::from(expected) {
                    return false;
                }
                position -= u32::from(distance);
                continue;
            }
            let mut reader = self.reader(position);
            if reader.read() != u32::from(expected) {
                return false;
            }
            position -= reader.read();
        }
        position == 0
    }
}

struct Reader<'d> {
    data: &'d [u8],
    position: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> u8 {
        let byte = self.data[self.position];
        self.position += 1;
        byte
    }

    fn read(&mut self) -> u32 {
        let mut value = 0;
        let mut shift = 0;
        loop {
            let byte = self.byte();
            value |= u32::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return value;
            }
            shift += 7;
        }
    }
}

fn to_char(value: u32) -> char {
    char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER)
}

fn has_length(mask: u32, length: usize) -> bool {
    let stored = (mask & MAX_STORED_LENGTH) as usize;
    if stored == MAX_STORED_LENGTH as usize {
        length >= stored
    } else {
        length == stored
    }
}

fn has_length_in_range(mask: u32, min_length: usize, max_length: usize) -> bool {
    let stored = (mask & MAX_STORED_LENGTH) as usize;
    if stored == MAX_STORED_LENGTH as usize {
        max_length >= stored
    } else {
        (min_length..=max_length).contains(&stored)
    }
}

/// The flags of one homonym, as far as the storage needs to know them.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct EntryFlags {
    pub(crate) flag_set: FlagSetId,
    /// Whether the entry was only added for a different capitalization.
    pub(crate) is_hidden: bool,
    /// Whether the flags rule out that the word is suggested.
    pub(crate) is_not_suggested: bool,
}

pub(crate) struct Builder {
    has_custom_morph_data: bool,
    hash_table: Vec<u32>,
    filter: HashFilter,
    chain_lengths: Vec<u8>,
    word_data: Vec<u8>,
    current_entry: Vec<char>,
    /// The homonyms of the current entry with the ids of their morphological data.
    group: Vec<(EntryFlags, u32)>,
    common_prefix_length: usize,
    common_prefix_position: u32,
    max_entry_length: usize,
}

impl Builder {
    /// `word_count` is the number of the words in the resulting dictionary, used to
    /// size the hash table. It may be larger than the actual number, but not
    /// smaller.
    pub(crate) fn new(word_count: usize, has_custom_morph_data: bool) -> Self {
        Self {
            has_custom_morph_data,
            hash_table: vec![0; word_count.max(1)],
            filter: HashFilter::with_capacity(word_count),
            chain_lengths: vec![0; word_count.max(1)],
            // The zero position is the root and contains nothing.
            word_data: vec![0],
            current_entry: Vec::new(),
            group: Vec::new(),
            common_prefix_length: 0,
            common_prefix_position: 0,
            max_entry_length: 0,
        }
    }

    /// Adds a dictionary entry. The entries have to be sorted.
    ///
    /// Sorted lines have sorted entries, unless an entry contains control characters
    /// that sort before the separator that ends it.
    pub(crate) fn add(
        &mut self,
        entry: &[char],
        flags: EntryFlags,
        morph_data_id: u32,
    ) -> Result<(), String> {
        let common = common_prefix(&self.current_entry, entry);
        if common < self.current_entry.len().max(entry.len()) {
            if entry.get(common) < self.current_entry.get(common) {
                let describe = |entry: &[char]| entry.iter().collect::<String>();
                return Err(format!(
                    "out of order: {:?} < {:?}",
                    describe(entry),
                    describe(&self.current_entry)
                ));
            }
            if !self.current_entry.is_empty() {
                let mut position = self.flush_group()?;
                for _ in common..self.current_entry.len() {
                    let mut reader = Reader {
                        data: &self.word_data,
                        position: position as usize,
                    };
                    reader.read();
                    position -= reader.read();
                }
                self.common_prefix_length = common;
                self.common_prefix_position = position;
            }
            self.current_entry.truncate(common);
            self.current_entry.extend_from_slice(&entry[common..]);
            self.max_entry_length = self.max_entry_length.max(entry.len());
        }
        self.group.push((flags, morph_data_id));
        Ok(())
    }

    fn flush_group(&mut self) -> Result<u32, String> {
        let mut group = std::mem::take(&mut self.group);
        let is_suggestible = group.iter().any(|(flags, _)| !flags.is_not_suggested);
        let has_non_hidden = group.iter().any(|(flags, _)| !flags.is_hidden);
        if has_non_hidden {
            group.retain(|(flags, _)| !flags.is_hidden);
        }

        // The entries without forms for the characters after the shared prefix,
        // except the last one.
        let entry = std::mem::take(&mut self.current_entry);
        let mut last_position = self.common_prefix_position;
        let inner = self.common_prefix_length..entry.len() - 1;
        for &c in entry.get(inner).unwrap_or_default() {
            let position = self.position()?;
            self.write(u32::from(c));
            self.write(position - last_position);
            last_position = position;
        }

        let position = self.position()?;
        let hash = WordHash::of(&entry);
        self.filter.add(hash);
        let index = hash.place(self.hash_table.len());
        let previous_code = self.hash_table[index];
        let mask = if previous_code == 0 {
            0
        } else {
            COLLISION_MASK
        } | if is_suggestible { SUGGESTIBLE_MASK } else { 0 }
            | u32::try_from(entry.len()).map_or(MAX_STORED_LENGTH, |l| l.min(MAX_STORED_LENGTH));
        self.hash_table[index] = mask << OFFSET_BITS | position;
        self.chain_lengths[index] += 1;
        if self.chain_lengths[index] > MAX_COLLISIONS {
            return Err("Too many hash collisions in the word list".to_owned());
        }

        self.write(u32::from(entry[entry.len() - 1]));
        self.write(position - last_position);
        if previous_code != 0 {
            self.word_data
                .push(u8::try_from(previous_code >> OFFSET_BITS).unwrap_or(u8::MAX));
            self.write(position - (previous_code & OFFSET_MASK));
        }
        let numbers_per_form = if self.has_custom_morph_data { 2 } else { 1 };
        let count = u32::try_from(group.len() * numbers_per_form);
        self.write(count.map_err(|_| "Too many homonyms".to_owned())?);
        for (flags, morph_data_id) in group.drain(..) {
            self.write(flags.flag_set.0);
            if self.has_custom_morph_data {
                self.write(morph_data_id);
            }
        }
        self.current_entry = entry;
        self.group = group;
        Ok(position)
    }

    fn position(&self) -> Result<u32, String> {
        u32::try_from(self.word_data.len())
            .ok()
            .filter(|&position| position <= OFFSET_MASK)
            .ok_or_else(|| "Too much word data".to_owned())
    }

    fn write(&mut self, mut value: u32) {
        while value > 0x7f {
            self.word_data.push(value.to_le_bytes()[0] | 0x80);
            value >>= 7;
        }
        self.word_data.push(value.to_le_bytes()[0]);
    }

    pub(crate) fn finish(mut self) -> Result<WordStorage, String> {
        if !self.current_entry.is_empty() {
            self.flush_group()?;
        }
        Ok(WordStorage {
            max_entry_length: self.max_entry_length,
            has_custom_morph_data: self.has_custom_morph_data,
            hash_table: self.hash_table.into_boxed_slice(),
            filter: self.filter,
            word_data: self.word_data.into_boxed_slice(),
        })
    }
}

pub(crate) fn common_prefix(a: &[char], b: &[char]) -> usize {
    a.iter().zip(b).take_while(|(a, b)| a == b).count()
}
