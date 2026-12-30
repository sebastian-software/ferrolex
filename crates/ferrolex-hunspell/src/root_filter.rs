//! Quick rejection of words that cannot be derived from a dictionary entry.

use crate::affix_trie::{AffixGroup, AffixNode};
use crate::dictionary::Dictionary;
use crate::word_storage::WordHash;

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
