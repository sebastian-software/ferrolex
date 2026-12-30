//! Quick rejection of characters that cannot follow the beginning of a word.

use super::WordBeginnings;
use super::next_letters::Letters;
use crate::affix_trie::AffixNode;
use crate::dictionary::Dictionary;
use crate::timeout::{Checked, TimeLimit, spend};
use crate::word_storage::WordHash;

/// Something incomplete at the end of a text that more characters can complete.
#[derive(Clone, Copy)]
enum Open {
    Entry(WordHash),
    Suffix(WordHash),
    /// A suffix that follows another one.
    OuterSuffix(WordHash),
    Prefix(AffixNode),
}

/// Knows for each position in a word which characters can follow there.
///
/// It gives the same answers as [`WordBeginnings::might_start_with`] and the check of
/// compounds for a text that ends with the character, but without reading the same
/// beginning again for each of them.
pub(crate) struct NextChars<'b> {
    dictionary: &'b Dictionary,
    beginnings: &'b WordBeginnings,
    time_limit: Option<&'b TimeLimit>,
    word: &'b [char],
    /// The letters that can complete something at each position.
    letters: Vec<Letters>,
    /// The first position after which every character is possible.
    unknown_from: usize,
    /// How many of the first positions can be within an entry for `COMPOUNDRULE`.
    rule_positions: usize,
}

impl<'b> NextChars<'b> {
    /// `part_ends` are the positions in the word where another part of a compound can
    /// begin.
    pub(crate) fn new(
        dictionary: &'b Dictionary,
        beginnings: &'b WordBeginnings,
        time_limit: Option<&'b TimeLimit>,
        word: &'b [char],
        part_ends: &[usize],
    ) -> Checked<Self> {
        let is_replaced = |c| dictionary.compound_replacement_starts.contains(c);
        let first_replaced = word.iter().position(is_replaced);
        let rules = &beginnings.compound_starts;
        let begins_rule = |length: usize| beginnings.begins_compound_rule(&word[..length]);
        let rule_positions = (0..=word.len().min(WordBeginnings::RULE_LENGTH))
            .take_while(|&length| !rules.is_empty() && begins_rule(length))
            .count();
        // A short entry can end here. Longer ones are only known by their beginning.
        let rule_end = (1..rule_positions).find(|&length| {
            length == WordBeginnings::RULE_LENGTH || rules.contains(&word[..length])
        });
        let mut result = Self {
            dictionary,
            beginnings,
            time_limit,
            word,
            letters: Vec::with_capacity(word.len() + 1),
            unknown_from: first_replaced
                .map(|index| index + 1)
                .into_iter()
                .chain(rule_end)
                .min()
                .unwrap_or(usize::MAX),
            rule_positions,
        };
        let mut open = Vec::new();
        for position in 0..=word.len() {
            if let Some(last) = position.checked_sub(1) {
                result.advance(&mut open, word[last]);
            }
            if position == 0 || part_ends.contains(&position) {
                open.push(Open::Entry(WordHash::default()));
                open.push(Open::Prefix(AffixNode::ROOT));
            }
            result.replace_prefixes(&mut open)?;
            begin_suffixes(&mut open);
            spend(time_limit, 1 + open.len())?;
            let letters = open.iter().map(|&open| result.letters_after(open));
            let letters = letters.fold(Letters::default(), Letters::union);
            result.letters.push(letters);
        }
        Ok(result)
    }

    /// Whether an accepted word can start with the first characters of the word,
    /// followed by the given one.
    pub(crate) fn might_follow(&self, position: usize, c: char) -> Checked<bool> {
        spend(self.time_limit, 1)?;
        if position >= self.unknown_from
            || self.dictionary.compound_replacement_starts.contains(&c)
            || self.letters[position].contains(self.beginnings.classes.of(c))
        {
            return Ok(true);
        }
        Ok(position < self.rule_positions
            && self
                .beginnings
                .begins_compound_rule(&[&self.word[..position], &[c]].concat()))
    }

    /// The letters that can come next.
    fn letters_after(&self, open: Open) -> Letters {
        match open {
            Open::Entry(text) => self.beginnings.entry_letters.after(text),
            Open::Suffix(text) => self.beginnings.suffix_letters.after(text),
            Open::OuterSuffix(text) => self.beginnings.outer_suffix_letters.after(text),
            Open::Prefix(node) => {
                let mut letters = Letters::default();
                for &c in self.dictionary.prefixes.next_chars(node) {
                    letters.add(self.beginnings.classes.of(c));
                }
                letters
            }
        }
    }

    fn next(&self, open: Open, c: char) -> Option<Open> {
        let next = match open {
            Open::Prefix(node) => {
                return self.dictionary.prefixes.next(node, c).map(Open::Prefix);
            }
            Open::Entry(text) => Open::Entry(text.followed_by(&[c])),
            Open::Suffix(text) => Open::Suffix(text.followed_by(&[c])),
            Open::OuterSuffix(text) => Open::OuterSuffix(text.followed_by(&[c])),
        };
        let class = self.beginnings.classes.of(c);
        self.letters_after(open).contains(class).then_some(next)
    }

    fn advance(&self, open: &mut Vec<Open>, c: char) {
        *open = open.iter().filter_map(|&open| self.next(open, c)).collect();
    }

    /// Goes on with the strip texts of the prefixes that are complete here.
    fn replace_prefixes(&self, open: &mut Vec<Open>) -> Checked<()> {
        let dictionary = self.dictionary;
        let mut has_new_entry = false;
        for index in 0..open.len() {
            match open[index] {
                Open::Entry(hash) => has_new_entry |= hash == WordHash::default(),
                Open::Prefix(node) => {
                    let strips = dictionary.prefixes.group(node).map(|group| group.strips);
                    for &strip in strips.unwrap_or_default() {
                        let strip = dictionary.strip_text(strip);
                        if !strip.is_empty() {
                            open.append(&mut self.restore(strip)?);
                        } else if !has_new_entry {
                            has_new_entry = true;
                            open.push(Open::Entry(WordHash::default()));
                        }
                    }
                }
                Open::Suffix(_) | Open::OuterSuffix(_) => {}
            }
        }
        Ok(())
    }

    /// What is open after a text at the beginning of an entry. A suffix can begin within
    /// the text.
    fn restore(&self, text: &[char]) -> Checked<Vec<Open>> {
        let mut open = vec![Open::Entry(WordHash::default())];
        for &c in text {
            begin_suffixes(&mut open);
            spend(self.time_limit, 1 + open.len())?;
            self.advance(&mut open, c);
        }
        Ok(open)
    }
}

/// Adds the suffixes that can begin after what is open.
fn begin_suffixes(open: &mut Vec<Open>) {
    let after_entry = open.iter().any(|open| matches!(open, Open::Entry(_)));
    let after_suffix = open.iter().any(|open| matches!(open, Open::Suffix(_)));
    if after_entry {
        open.push(Open::Suffix(WordHash::default()));
    }
    if after_suffix {
        open.push(Open::OuterSuffix(WordHash::default()));
    }
}
