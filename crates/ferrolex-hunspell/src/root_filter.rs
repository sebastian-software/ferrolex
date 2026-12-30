//! Quick rejection of words that cannot be derived from a dictionary entry.

use crate::affix_trie::{AffixGroup, AffixNode, AffixTrie};
use crate::dictionary::{Dictionary, StripId};
use crate::flags::SpecialFlag;
use crate::hash_filter::HashFilter;
use crate::part_roots::PartRoots;
use crate::word_beginnings::WordBeginnings;
use crate::word_context::WordContext;
use crate::word_storage::{EndingHash, WordHash};

/// Which entries and affixes can make up a word or a part of a compound.
#[derive(Clone, Copy)]
pub(crate) struct Place<'d> {
    dictionary: &'d Dictionary,
    entries: &'d HashFilter,
    /// Whether only affixes with `COMPOUNDPERMITFLAG` are possible.
    needs_prefix_permit: bool,
    needs_suffix_permit: bool,
}

impl<'d> Place<'d> {
    /// The place of a word that is not a compound.
    pub(crate) fn alone(dictionary: &'d Dictionary) -> Self {
        Self::new(dictionary, None, WordContext::SimpleWord)
    }

    pub(crate) fn new(
        dictionary: &'d Dictionary,
        parts: Option<&'d PartRoots>,
        context: WordContext,
    ) -> Self {
        let needs_permit = |is_prefix| {
            context.is_compound() && !context.is_affix_allowed_without_special_permit(is_prefix)
        };
        Self {
            dictionary,
            entries: parts
                .and_then(|parts| parts.at(context))
                .unwrap_or(dictionary.words.filter()),
            needs_prefix_permit: needs_permit(true),
            needs_suffix_permit: needs_permit(false),
        }
    }

    /// Whether removing affixes from the word can lead to an entry, no matter what the
    /// other flags and the conditions say. Most candidates for corrections already fail
    /// here, where one pass over the affix texts replaces one for every kind of affix.
    pub(crate) fn might_have_root(self, word: &[char]) -> bool {
        let Self {
            dictionary,
            needs_prefix_permit,
            ..
        } = self;
        if dictionary.directives.complex_prefixes || self.might_be_stem(word, true) {
            return true;
        }
        let trie = &dictionary.prefixes;
        let mut node = AffixNode::ROOT;
        let mut rest = word;
        loop {
            if possible_strips(trie, node, needs_prefix_permit).iter().any(
                |&strip| match dictionary.strip_text(strip) {
                    // Without a prefix text, this is the word itself.
                    [] => rest.len() < word.len() && self.might_be_stem(rest, true),
                    strip => self.might_be_stem(&[strip, rest].concat(), true),
                },
            ) {
                return true;
            }
            let Some((&c, after)) = rest.split_first() else {
                return false;
            };
            let Some(next) = next_possible(trie, node, c, needs_prefix_permit) else {
                return false;
            };
            node = next;
            rest = after;
        }
    }

    /// Whether the text can be a whole entry with up to two suffixes, or with only one if
    /// the outer suffix was already removed.
    pub(crate) fn might_be_stem(self, text: &[char], is_outer: bool) -> bool {
        let Self {
            dictionary,
            entries,
            needs_suffix_permit,
            ..
        } = self;
        let hash = WordHash::of(text);
        if entries.might_contain(hash) {
            return true;
        }
        let search = for_each_suffix(
            dictionary,
            text,
            hash,
            needs_suffix_permit,
            |length, hash, group| {
                group.strips.iter().any(|&strip| {
                    let strip = dictionary.strip_text(strip);
                    entries.might_contain(hash.followed_by(strip))
                        || is_outer
                            && group.has_second_stage
                            && self.might_be_stem(&[&text[..length], strip].concat(), false)
                })
            },
        );
        search == SuffixSearch::Found
    }
}

/// The node after reading one more character, unless no possible affix follows.
fn next_possible(
    trie: &AffixTrie,
    node: AffixNode,
    c: char,
    needs_permit: bool,
) -> Option<AffixNode> {
    trie.next(node, c)
        .filter(|&node| !needs_permit || trie.leads_to(node, SpecialFlag::CompoundPermit))
}

/// The affixes whose text ends at the node, if any of them is possible.
fn possible_group(trie: &AffixTrie, node: AffixNode, needs_permit: bool) -> Option<AffixGroup<'_>> {
    trie.group(node)
        .filter(|group| !needs_permit || group.special_flags.contains(SpecialFlag::CompoundPermit))
}

/// What these affixes replaced.
fn possible_strips(trie: &AffixTrie, node: AffixNode, needs_permit: bool) -> &[StripId] {
    possible_group(trie, node, needs_permit).map_or(&[], |group| group.strips)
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
    needs_permit: bool,
    mut matches: impl FnMut(usize, WordHash, AffixGroup<'_>) -> bool,
) -> SuffixSearch {
    let trie = &dictionary.suffixes;
    let mut node = AffixNode::ROOT;
    for length in (0..=text.len()).rev() {
        if length < text.len() {
            let c = text[length];
            let Some(next) = next_possible(trie, node, c, needs_permit) else {
                return SuffixSearch::NotFound;
            };
            node = next;
            hash = hash.without_last(c);
        }
        if possible_group(trie, node, needs_permit)
            .is_some_and(|group| matches(length, hash, group))
        {
            return SuffixSearch::Found;
        }
    }
    SuffixSearch::InsideSuffix
}

/// Answers [`Place::might_have_root`] for edited parts of a word, but reads the text before and
/// after the changed characters only once. The dictionary must not have
/// `COMPLEXPREFIXES`.
pub(crate) struct RootsAround<'d> {
    dictionary: &'d Dictionary,
    word_beginnings: Option<&'d WordBeginnings>,
    beginnings: Sides<WordHash, AffixNode>,
    endings: Sides<EndingHash, OpenSuffix>,
    /// What all texts of the endings have in common at their beginning.
    common: Vec<EndingHash>,
}

impl<'d> RootsAround<'d> {
    /// `starts` are the positions in the word where parts begin, and `rests` say how much
    /// of the word follows after the ends of parts.
    pub(crate) fn new(
        dictionary: &'d Dictionary,
        word_beginnings: Option<&'d WordBeginnings>,
        word: &[char],
        starts: &[usize],
        rests: &[usize],
    ) -> Self {
        // The first of the parts is empty and begins or ends within the word.
        let starts = std::iter::once((word.len(), true))
            .chain(starts.iter().map(|&start| (start, start > 0)));
        let ends = std::iter::once((0, true))
            .chain(rests.iter().map(|&rest| (word.len() - rest, rest > 0)));
        let mut beginnings = Sides::default();
        for (start, needs_permit) in starts {
            let mut texts = vec![WordHash::default()];
            let mut prefixes = Vec::new();
            let trie = &dictionary.prefixes;
            let reach = |node, texts: &mut Vec<WordHash>, prefixes: &mut Vec<AffixNode>| {
                prefixes.push(node);
                for &strip in possible_strips(trie, node, needs_permit) {
                    let text = WordHash::of(dictionary.strip_text(strip));
                    if !texts.contains(&text) {
                        texts.push(text);
                    }
                }
            };
            reach(AffixNode::ROOT, &mut texts, &mut prefixes);
            beginnings.begin_part();
            beginnings.push(&texts, &prefixes);
            for &c in &word[start..] {
                for text in &mut texts {
                    *text = text.followed_by(&[c]);
                }
                for node in std::mem::take(&mut prefixes) {
                    if let Some(node) = next_possible(trie, node, c, needs_permit) {
                        reach(node, &mut texts, &mut prefixes);
                    }
                }
                beginnings.push(&texts, &prefixes);
            }
        }
        let mut endings = Sides::default();
        let mut common = vec![EndingHash::EMPTY];
        for (end, needs_permit) in ends {
            let mut ending = StemEnding::new(dictionary, true, needs_permit);
            endings.begin_part();
            endings.push(&ending.texts, &ending.suffixes);
            common.push(ending.common);
            for &c in word[..end].iter().rev() {
                ending.prepend(dictionary, c);
                endings.push(&ending.texts, &ending.suffixes);
                common.push(ending.common);
            }
        }
        Self {
            dictionary,
            word_beginnings,
            beginnings,
            endings,
            common,
        }
    }

    /// Whether removing affixes from the text can lead to an entry. The text begins at the
    /// start and ends before the rest with the given indexes, or between the changed
    /// characters. As many characters as given are unchanged on both of its sides.
    pub(crate) fn might_have_root(
        &self,
        place: Place<'_>,
        text: &[char],
        (start, rest): (Option<usize>, Option<usize>),
        (before, after): (usize, usize),
    ) -> bool {
        let Self {
            dictionary,
            word_beginnings,
            beginnings,
            endings,
            common,
        } = self;
        let (beginnings, prefixes) = beginnings.get(start.map_or(0, |index| index + 1), before);
        let ending = endings.index(rest.map_or(0, |index| index + 1), after);
        let common = common[ending];
        let (endings, suffixes) = endings.at(ending);
        let changed = &text[before..text.len() - after];
        // A prefix can go on with the next character, and a suffix can begin before it. If
        // nothing is between both sides, that can also be the text that a prefix replaced.
        let is_in_prefix = text.get(before).is_some_and(|&c| {
            let mut prefixes = prefixes.iter();
            prefixes.any(|&node| {
                next_possible(&dictionary.prefixes, node, c, place.needs_prefix_permit).is_some()
            })
        });
        let is_in_suffix = suffixes.iter().any(|suffix| match changed.last() {
            Some(&c) => {
                let needs_permit = place.needs_suffix_permit;
                next_possible(&dictionary.suffixes, suffix.node, c, needs_permit).is_some()
            }
            None => true,
        });
        if is_in_prefix || is_in_suffix {
            return place.might_have_root(text);
        }
        beginnings.iter().any(|beginning| {
            let beginning = beginning.followed_by(changed);
            if word_beginnings
                .is_some_and(|words| !words.might_begin_entry(beginning.joined_with(common)))
            {
                return false;
            }
            endings
                .iter()
                .any(|&ending| place.entries.might_contain(beginning.joined_with(ending)))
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
        self.at(self.index(part, length))
    }

    fn index(&self, part: usize, length: usize) -> usize {
        self.parts[part] + length
    }

    fn at(&self, index: usize) -> (&[T], &[A]) {
        let (first_text, first_affix) = self.ends[index - 1];
        let (last_text, last_affix) = self.ends[index];
        (
            &self.texts[first_text..last_text],
            &self.affixes[first_affix..last_affix],
        )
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
    /// What all texts have in common at their beginning.
    common: EndingHash,
    needs_permit: bool,
}

impl StemEnding {
    fn new(dictionary: &Dictionary, is_outer: bool, needs_permit: bool) -> Self {
        let mut result = Self {
            texts: vec![EndingHash::EMPTY],
            suffixes: Vec::new(),
            common: EndingHash::EMPTY,
            needs_permit,
        };
        let node = AffixNode::ROOT;
        result.reach(dictionary, OpenSuffix { node, is_outer });
        result
    }

    fn prepend(&mut self, dictionary: &Dictionary, c: char) {
        for text in &mut self.texts {
            *text = text.preceded_by(c);
        }
        self.common = self.common.preceded_by(c);
        for OpenSuffix { node, is_outer } in std::mem::take(&mut self.suffixes) {
            if let Some(node) = next_possible(&dictionary.suffixes, node, c, self.needs_permit) {
                self.reach(dictionary, OpenSuffix { node, is_outer });
            }
        }
    }

    /// Notes that the suffix trie leads to a node, and adds what its suffixes replaced.
    fn reach(&mut self, dictionary: &Dictionary, suffix: OpenSuffix) {
        self.suffixes.push(suffix);
        let Some(group) = possible_group(&dictionary.suffixes, suffix.node, self.needs_permit)
        else {
            return;
        };
        for &strip in group.strips {
            // Another suffix can begin within the strip text.
            let goes_on = suffix.is_outer && group.has_second_stage;
            let mut ending = if goes_on {
                Self::new(dictionary, false, self.needs_permit)
            } else {
                Self {
                    texts: vec![EndingHash::EMPTY],
                    suffixes: Vec::new(),
                    common: EndingHash::EMPTY,
                    needs_permit: self.needs_permit,
                }
            };
            for &c in dictionary.strip_text(strip).iter().rev() {
                ending.prepend(dictionary, c);
            }
            for text in ending.texts {
                if !self.texts.contains(&text) {
                    self.common = EndingHash::EMPTY;
                    self.texts.push(text);
                }
            }
            self.suffixes.append(&mut ending.suffixes);
        }
    }
}
