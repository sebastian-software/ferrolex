//! Quick rejection of characters that cannot follow the beginning of a word.

use super::WordBeginnings;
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
    open: Vec<Open>,
    /// Where the open texts of each position end.
    ends: Vec<usize>,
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
            open: Vec::new(),
            ends: Vec::with_capacity(word.len() + 1),
            unknown_from: first_replaced
                .map(|index| index + 1)
                .into_iter()
                .chain(rule_end)
                .min()
                .unwrap_or(usize::MAX),
            rule_positions,
        };
        let mut previous = 0;
        for position in 0..=word.len() {
            let first = result.open.len();
            if let Some(last) = position.checked_sub(1) {
                result.advance(previous..first, word[last]);
            }
            if position == 0 || part_ends.contains(&position) {
                result.open.push(Open::Entry(WordHash::default()));
                result.open.push(Open::Prefix(AffixNode::ROOT));
            }
            result.replace_prefixes(first)?;
            result.begin_suffixes(first);
            result.ends.push(result.open.len());
            previous = first;
            spend(time_limit, 1 + result.open.len() - first)?;
        }
        Ok(result)
    }

    /// Whether an accepted word can start with the first characters of the word,
    /// followed by the given one.
    pub(crate) fn might_follow(&self, position: usize, c: char) -> Checked<bool> {
        let start = position.checked_sub(1).map_or(0, |last| self.ends[last]);
        let open = &self.open[start..self.ends[position]];
        spend(self.time_limit, 1 + open.len())?;
        if position >= self.unknown_from
            || self.dictionary.compound_replacement_starts.contains(&c)
            || open.iter().any(|&open| self.next(open, c).is_some())
        {
            return Ok(true);
        }
        Ok(position < self.rule_positions
            && self
                .beginnings
                .begins_compound_rule(&[&self.word[..position], &[c]].concat()))
    }

    fn next(&self, open: Open, c: char) -> Option<Open> {
        let WordBeginnings {
            entries,
            suffixes,
            outer_suffixes,
            ..
        } = self.beginnings;
        let after = |hash: WordHash| hash.followed_by(&[c]);
        match open {
            Open::Entry(hash) => {
                let hash = after(hash);
                entries.might_contain(hash).then_some(Open::Entry(hash))
            }
            Open::Suffix(hash) => {
                let hash = after(hash);
                suffixes.might_contain(hash).then_some(Open::Suffix(hash))
            }
            Open::OuterSuffix(hash) => {
                let hash = after(hash);
                let is_known = outer_suffixes.might_contain(hash);
                is_known.then_some(Open::OuterSuffix(hash))
            }
            Open::Prefix(node) => self.dictionary.prefixes.next(node, c).map(Open::Prefix),
        }
    }

    fn advance(&mut self, from: std::ops::Range<usize>, c: char) {
        for index in from {
            if let Some(next) = self.next(self.open[index], c) {
                self.open.push(next);
            }
        }
    }

    /// Goes on with the strip texts of the prefixes that are complete here.
    fn replace_prefixes(&mut self, first: usize) -> Checked<()> {
        let dictionary = self.dictionary;
        let mut has_new_entry = false;
        for index in first..self.open.len() {
            match self.open[index] {
                Open::Entry(hash) => has_new_entry |= hash == WordHash::default(),
                Open::Prefix(node) => {
                    let strips = dictionary.prefixes.group(node).map(|group| group.strips);
                    for &strip in strips.unwrap_or_default() {
                        let strip = dictionary.strip_text(strip);
                        if !strip.is_empty() {
                            self.restore(strip)?;
                        } else if !has_new_entry {
                            has_new_entry = true;
                            self.open.push(Open::Entry(WordHash::default()));
                        }
                    }
                }
                Open::Suffix(_) | Open::OuterSuffix(_) => {}
            }
        }
        Ok(())
    }

    /// Adds what is open after a text at the beginning of an entry. A suffix can begin
    /// within the text.
    fn restore(&mut self, text: &[char]) -> Checked<()> {
        let result = self.open.len();
        self.open.push(Open::Entry(WordHash::default()));
        let mut first = result;
        for &c in text {
            self.begin_suffixes(first);
            let end = self.open.len();
            spend(self.time_limit, 1 + end - first)?;
            self.advance(first..end, c);
            first = end;
        }
        self.open.drain(result..first);
        Ok(())
    }

    /// Adds the suffixes that can begin after what is open since `first`.
    fn begin_suffixes(&mut self, first: usize) {
        let open = &self.open[first..];
        let after_entry = open.iter().any(|open| matches!(open, Open::Entry(_)));
        let after_suffix = open.iter().any(|open| matches!(open, Open::Suffix(_)));
        if after_entry {
            self.open.push(Open::Suffix(WordHash::default()));
        }
        if after_suffix {
            self.open.push(Open::OuterSuffix(WordHash::default()));
        }
    }
}
