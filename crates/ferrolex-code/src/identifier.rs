//! Splits identifiers such as `parseHttpRequest2` into words and numbers.

use std::ops::Range;

use unicode_normalization::UnicodeNormalization as _;
use unicode_normalization::char::{decompose_canonical, is_combining_mark};

/// A source segment produced by [`split_identifier`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IdentifierSegment<'source> {
    text: &'source str,
    range: Range<usize>,
    is_number: bool,
}

impl<'source> IdentifierSegment<'source> {
    /// Returns the original segment text.
    #[must_use]
    pub fn text(&self) -> &'source str {
        self.text
    }

    /// Returns the UTF-8 byte range relative to the identifier input.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// Returns whether this segment contains only Unicode numbers.
    #[must_use]
    pub fn is_number(&self) -> bool {
        self.is_number
    }
}

/// Controls how a leading single-letter uppercase prefix is segmented.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SingleLetterPrefix {
    /// Keep `OAuth` as a single segment.
    #[default]
    Join,
    /// Split `OAuth` into `O` and `Auth`.
    Separate,
}

/// Identifier segmentation settings.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IdentifierSplitConfig {
    single_letter_prefix: SingleLetterPrefix,
}

impl IdentifierSplitConfig {
    /// Uses the supplied leading-prefix policy.
    #[must_use]
    pub const fn with_single_letter_prefix(single_letter_prefix: SingleLetterPrefix) -> Self {
        Self {
            single_letter_prefix,
        }
    }
}

/// Splits an identifier into Unicode-safe alphabetic and numeric segments.
///
/// Separators, symbols, and digit-to-letter boundaries terminate a segment.
/// Lowercase-to-uppercase and acronym-to-word boundaries create segments as
/// well. Combining marks belong to the character before them, so composed and
/// decomposed text is split at the same places. The returned text is borrowed
/// from `identifier` without normalization.
#[must_use]
pub fn split_identifier(
    identifier: &str,
    config: IdentifierSplitConfig,
) -> Vec<IdentifierSegment<'_>> {
    segments(identifier, config).collect()
}

/// Returns the segments of an identifier one after the other.
pub(crate) fn segments(identifier: &str, config: IdentifierSplitConfig) -> Segments<'_> {
    Segments {
        identifier,
        config,
        position: 0,
        run_end: 0,
    }
}

pub(crate) struct Segments<'source> {
    identifier: &'source str,
    config: IdentifierSplitConfig,
    /// Where the previous segment ended.
    position: usize,
    /// Where the current run of letters and digits ends.
    run_end: usize,
}

impl Segments<'_> {
    /// Finds the end of the segment that begins at `start` in the current run.
    fn segment_end(&self, start: usize) -> usize {
        let mut characters = self.identifier[start..self.run_end]
            .char_indices()
            .filter_map(|(offset, character)| Some((offset, base_character(character)?)))
            .peekable();
        let mut previous = None;
        while let Some((offset, current)) = characters.next() {
            let next = characters.peek().map(|(_, character)| *character);
            if previous.is_some_and(|previous| is_boundary(previous, current, next)) {
                return start + offset;
            }
            previous = Some(current);
        }
        self.run_end
    }
}

impl<'source> Iterator for Segments<'source> {
    type Item = IdentifierSegment<'source>;

    fn next(&mut self) -> Option<Self::Item> {
        let begins_run = self.position == self.run_end;
        if begins_run {
            let run = next_run(self.identifier, self.position)?;
            self.position = run.start;
            self.run_end = run.end;
        }
        let start = self.position;
        let mut end = self.segment_end(start);
        if begins_run
            && end < self.run_end
            && self.config.single_letter_prefix == SingleLetterPrefix::Join
            && is_uppercase_letter(&self.identifier[start..end])
        {
            let next_end = self.segment_end(end);
            if !is_number(&self.identifier[end..next_end]) {
                end = next_end;
            }
        }
        self.position = end;
        let text = &self.identifier[start..end];
        Some(IdentifierSegment {
            text,
            range: start..end,
            is_number: is_number(text),
        })
    }
}

/// Finds the next letters and digits without a separator between them.
fn next_run(text: &str, position: usize) -> Option<Range<usize>> {
    // A mark at the beginning belongs to the separator before it, as in a decomposed "≠".
    let start = position + text[position..].find(is_letter_or_digit)?;
    let mut characters = text[start..].char_indices().peekable();
    let mut follows_letter = false;
    while let Some((offset, character)) = characters.next() {
        let is_inner_apostrophe = matches!(character, '\'' | '’')
            && characters.peek().is_some_and(|(_, next)| is_letter(*next));
        let is_inner_joiner = follows_letter && is_joiner(character);
        let is_part = is_letter_or_digit(character) || is_combining_mark(character);
        if !is_part && !is_inner_apostrophe && !is_inner_joiner {
            return Some(start..start + offset);
        }
        // A mark belongs to the character before it, which can also be a digit.
        if !is_combining_mark(character) {
            follows_letter = is_letter(character) || is_inner_joiner;
        }
    }
    Some(start..text.len())
}

/// Whether a new segment begins with `current`.
fn is_boundary(previous: char, current: char, next: Option<char>) -> bool {
    previous.is_numeric() != current.is_numeric()
        || current.is_uppercase()
            && (previous.is_lowercase()
                || previous.is_uppercase() && next.is_some_and(char::is_lowercase))
}

fn is_uppercase_letter(text: &str) -> bool {
    let mut characters = base_characters(text);
    characters.next().is_some_and(char::is_uppercase) && characters.next().is_none()
}

fn is_number(text: &str) -> bool {
    let mut characters = base_characters(text).peekable();
    characters.peek().is_some() && characters.all(char::is_numeric)
}

/// The characters that decide on the case and the boundaries of a word.
///
/// Combining marks and joiners are left out, and composed letters are replaced by
/// their base letter. So the result is the same for composed and decomposed text,
/// except for letters without a case.
pub(crate) fn base_characters(text: &str) -> impl Iterator<Item = char> {
    text.chars().filter_map(base_character)
}

fn base_character(character: char) -> Option<char> {
    if is_combining_mark(character) || is_joiner(character) {
        return None;
    }
    let mut base = None;
    decompose_canonical(character, |part| {
        base.get_or_insert(part);
    });
    base
}

/// The length of a word as a reader counts it, no matter how it is encoded.
pub(crate) fn letter_count(word: &str) -> usize {
    word.nfc()
        .filter(|character| !is_combining_mark(*character) && !is_joiner(*character))
        .count()
}

/// Some combining marks, such as vowel signs, also count as alphabetic in Unicode.
pub(crate) fn is_letter(character: char) -> bool {
    character.is_alphabetic() && !is_combining_mark(character)
}

pub(crate) fn is_letter_or_digit(character: char) -> bool {
    is_letter(character) || character.is_numeric()
}

pub(crate) fn is_word_character(character: char) -> bool {
    character.is_alphabetic() || is_combining_mark(character)
}

/// The zero-width non-joiner and joiner control how the letters around them connect.
/// They occur inside words in Persian and in several Indian languages.
pub(crate) fn is_joiner(character: char) -> bool {
    matches!(character, '\u{200c}' | '\u{200d}')
}
