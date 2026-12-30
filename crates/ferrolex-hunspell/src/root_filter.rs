//! Quick rejection of words that cannot be derived from a dictionary entry.

use crate::affix_trie::{AffixGroup, AffixNode};
use crate::dictionary::Dictionary;
use crate::word_storage::{EndingHash, WordHash};

/// Whether removing affixes from the word can lead to an entry, no matter what the
/// flags and conditions say. Most candidates for corrections already fail here,
/// where one pass over the affix texts replaces one for every kind of affix.
pub(crate) fn might_have_root(dictionary: &Dictionary, word: &[char]) -> bool {
    if dictionary.directives.complex_prefixes || might_be_stem(dictionary, word, true) {
        return true;
    }
    let trie = &dictionary.prefixes;
    let mut node = AffixNode::ROOT;
    let mut rest = word;
    loop {
        let strips = trie.group(node).map_or(&[][..], |group| group.strips);
        if strips
            .iter()
            .any(|&strip| match dictionary.strip_text(strip) {
                // Without a prefix text, this is the word itself.
                [] => rest.len() < word.len() && might_be_stem(dictionary, rest, true),
                strip => might_be_stem(dictionary, &[strip, rest].concat(), true),
            })
        {
            return true;
        }
        let Some((&c, after)) = rest.split_first() else {
            return false;
        };
        let Some(next) = trie.next(node, c) else {
            return false;
        };
        node = next;
        rest = after;
    }
}

/// Whether the text can be a whole entry with up to two suffixes.
pub(crate) fn might_be_stem(dictionary: &Dictionary, text: &[char], is_outer: bool) -> bool {
    let hash = WordHash::of(text);
    if dictionary.words.might_contain(hash) {
        return true;
    }
    let end = for_each_suffix(dictionary, text, hash, |length, hash, group| {
        group.strips.iter().any(|&strip| {
            let strip = dictionary.strip_text(strip);
            dictionary.words.might_contain(hash.followed_by(strip))
                || is_outer
                    && group.has_second_stage
                    && might_be_stem(dictionary, &[&text[..length], strip].concat(), false)
        })
    });
    end == SuffixSearch::Found
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum SuffixSearch {
    Found,
    /// No suffix fits, but there are suffixes that end with the whole text.
    InsideSuffix,
    NotFound,
}

/// Calls the function for the suffixes that the text ends with, including the empty
/// one, until it returns true. It gets the length and the hash of the text before
/// the suffix.
pub(crate) fn for_each_suffix(
    dictionary: &Dictionary,
    text: &[char],
    mut hash: WordHash,
    mut matches: impl FnMut(usize, WordHash, AffixGroup<'_>) -> bool,
) -> SuffixSearch {
    let trie = &dictionary.suffixes;
    let mut node = AffixNode::ROOT;
    for length in (0..=text.len()).rev() {
        if length < text.len() {
            let c = text[length];
            let Some(next) = trie.next(node, c) else {
                return SuffixSearch::NotFound;
            };
            node = next;
            hash = hash.without_last(c);
        }
        if trie
            .group(node)
            .is_some_and(|group| matches(length, hash, group))
        {
            return SuffixSearch::Found;
        }
    }
    SuffixSearch::InsideSuffix
}

/// Answers [`might_have_root`] for edited parts of a word, but reads the text before and
/// after the changed characters only once. The dictionary must not have
/// `COMPLEXPREFIXES`.
pub(crate) struct RootsAround<'d> {
    dictionary: &'d Dictionary,
    beginnings: Sides<WordHash, AffixNode>,
    endings: Sides<EndingHash, OpenSuffix>,
}

impl<'d> RootsAround<'d> {
    /// `starts` are the positions in the word where parts begin, and `rests` say how much
    /// of the word follows after the ends of parts.
    pub(crate) fn new(
        dictionary: &'d Dictionary,
        word: &[char],
        starts: &[usize],
        rests: &[usize],
    ) -> Self {
        // The first of the parts is empty.
        let starts = std::iter::once(word.len()).chain(starts.iter().copied());
        let ends = rests.iter().map(|rest| word.len() - rest);
        let mut beginnings = Sides::default();
        for start in starts {
            let mut texts = vec![WordHash::default()];
            let mut prefixes = Vec::new();
            reach_prefix(dictionary, AffixNode::ROOT, &mut texts, &mut prefixes);
            beginnings.begin_part();
            beginnings.push(&texts, &prefixes);
            for &c in &word[start..] {
                for text in &mut texts {
                    *text = text.followed_by(&[c]);
                }
                for node in std::mem::take(&mut prefixes) {
                    if let Some(node) = dictionary.prefixes.next(node, c) {
                        reach_prefix(dictionary, node, &mut texts, &mut prefixes);
                    }
                }
                beginnings.push(&texts, &prefixes);
            }
        }
        let mut endings = Sides::default();
        for end in std::iter::once(0).chain(ends) {
            let mut ending = StemEnding::new(dictionary, true);
            endings.begin_part();
            endings.push(&ending.texts, &ending.suffixes);
            for &c in word[..end].iter().rev() {
                ending.prepend(dictionary, c);
                endings.push(&ending.texts, &ending.suffixes);
            }
        }
        Self {
            dictionary,
            beginnings,
            endings,
        }
    }

    /// Whether removing affixes from the text can lead to an entry. The text begins at the
    /// start and ends before the rest with the given indexes, or between the changed
    /// characters. As many characters as given are unchanged on both of its sides.
    pub(crate) fn might_have_root(
        &self,
        text: &[char],
        (start, rest): (Option<usize>, Option<usize>),
        (before, after): (usize, usize),
    ) -> bool {
        let Self {
            dictionary,
            beginnings,
            endings,
        } = self;
        let (beginnings, prefixes) = beginnings.get(start.map_or(0, |index| index + 1), before);
        let (endings, suffixes) = endings.get(rest.map_or(0, |index| index + 1), after);
        let changed = &text[before..text.len() - after];
        // A prefix can go on with the next character, and a suffix can begin before it. If
        // nothing is between both sides, that can also be the text that a prefix replaced.
        let is_in_prefix = text.get(before).is_some_and(|&c| {
            let mut prefixes = prefixes.iter();
            prefixes.any(|&node| dictionary.prefixes.next(node, c).is_some())
        });
        let is_in_suffix = suffixes.iter().any(|suffix| match changed.last() {
            Some(&c) => dictionary.suffixes.next(suffix.node, c).is_some(),
            None => true,
        });
        if is_in_prefix || is_in_suffix {
            return might_have_root(dictionary, text);
        }
        beginnings.iter().any(|beginning| {
            let beginning = beginning.followed_by(changed);
            endings.iter().any(|&ending| {
                dictionary
                    .words
                    .might_contain(beginning.joined_with(ending))
            })
        })
    }
}

/// What is known about the beginnings or the endings of each part, by their length.
struct Sides<T, A> {
    /// How the entries can begin or end, after affixes were replaced by strip texts.
    texts: Vec<T>,
    /// The affixes that can go on with more characters.
    affixes: Vec<A>,
    /// The number of texts and affixes up to each length, for all parts.
    ends: Vec<(usize, usize)>,
    /// Where the lengths of each part begin.
    parts: Vec<usize>,
}

impl<T, A> Default for Sides<T, A> {
    fn default() -> Self {
        Self {
            texts: Vec::new(),
            affixes: Vec::new(),
            ends: vec![(0, 0)],
            parts: Vec::new(),
        }
    }
}

impl<T: Copy, A: Copy> Sides<T, A> {
    fn begin_part(&mut self) {
        self.parts.push(self.ends.len());
    }

    fn push(&mut self, texts: &[T], affixes: &[A]) {
        self.texts.extend_from_slice(texts);
        self.affixes.extend_from_slice(affixes);
        self.ends.push((self.texts.len(), self.affixes.len()));
    }

    fn get(&self, part: usize, length: usize) -> (&[T], &[A]) {
        let index = self.parts[part] + length;
        let (first_text, first_affix) = self.ends[index - 1];
        let (last_text, last_affix) = self.ends[index];
        (
            &self.texts[first_text..last_text],
            &self.affixes[first_affix..last_affix],
        )
    }
}

/// Notes that the prefix trie leads to a node, and adds what its prefixes replaced.
fn reach_prefix(
    dictionary: &Dictionary,
    node: AffixNode,
    texts: &mut Vec<WordHash>,
    prefixes: &mut Vec<AffixNode>,
) {
    prefixes.push(node);
    for &strip in dictionary
        .prefixes
        .group(node)
        .map_or(&[][..], |group| group.strips)
    {
        let text = WordHash::of(dictionary.strip_text(strip));
        if !texts.contains(&text) {
            texts.push(text);
        }
    }
}

/// A suffix whose text is read backwards.
#[derive(Clone, Copy)]
struct OpenSuffix {
    node: AffixNode,
    /// Whether another suffix can come before it.
    is_outer: bool,
}

/// The ways in which entries can end if a word ends with some characters.
struct StemEnding {
    texts: Vec<EndingHash>,
    suffixes: Vec<OpenSuffix>,
}

impl StemEnding {
    fn new(dictionary: &Dictionary, is_outer: bool) -> Self {
        let mut result = Self {
            texts: vec![EndingHash::EMPTY],
            suffixes: Vec::new(),
        };
        let node = AffixNode::ROOT;
        result.reach(dictionary, OpenSuffix { node, is_outer });
        result
    }

    fn prepend(&mut self, dictionary: &Dictionary, c: char) {
        for text in &mut self.texts {
            *text = text.preceded_by(c);
        }
        for OpenSuffix { node, is_outer } in std::mem::take(&mut self.suffixes) {
            if let Some(node) = dictionary.suffixes.next(node, c) {
                self.reach(dictionary, OpenSuffix { node, is_outer });
            }
        }
    }

    /// Notes that the suffix trie leads to a node, and adds what its suffixes replaced.
    fn reach(&mut self, dictionary: &Dictionary, suffix: OpenSuffix) {
        self.suffixes.push(suffix);
        let Some(group) = dictionary.suffixes.group(suffix.node) else {
            return;
        };
        for &strip in group.strips {
            // Another suffix can begin within the strip text.
            let goes_on = suffix.is_outer && group.has_second_stage;
            let mut ending = if goes_on {
                Self::new(dictionary, false)
            } else {
                Self {
                    texts: vec![EndingHash::EMPTY],
                    suffixes: Vec::new(),
                }
            };
            for &c in dictionary.strip_text(strip).iter().rev() {
                ending.prepend(dictionary, c);
            }
            for text in ending.texts {
                if !self.texts.contains(&text) {
                    self.texts.push(text);
                }
            }
            self.suffixes.append(&mut ending.suffixes);
        }
    }
}
