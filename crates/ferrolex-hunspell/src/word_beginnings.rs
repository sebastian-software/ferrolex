//! Quick rejection of texts that no word starts with.

use crate::affix_trie::AffixNode;
use crate::dictionary::{AffixId, Dictionary};
use crate::timeout::{Checked, TimeLimit, spend};
use crate::word_storage::WordHash;

/// Knows how the accepted words can begin, so that the search for corrections can
/// skip all candidates with an impossible beginning.
///
/// It accepts some impossible texts, but never rejects a possible one. Lucene has
/// nothing like it and checks every candidate.
#[derive(Debug)]
pub(crate) struct WordBeginnings {
    /// The beginnings of the dictionary entries.
    entries: HashFilter,
    /// The beginnings of the texts of suffixes.
    suffixes: HashFilter,
    /// The same for the suffixes that can follow another one.
    outer_suffixes: HashFilter,
    max_suffix_length: usize,
}

impl WordBeginnings {
    /// Returns `None` if words can have more parts than a prefix, a dictionary entry,
    /// and two suffixes.
    pub(crate) fn new(dictionary: &Dictionary) -> Option<Self> {
        let directives = &dictionary.directives;
        if directives.have_compounds() || directives.complex_prefixes {
            return None;
        }
        let mut suffixes = Vec::new();
        let mut outer_suffixes = Vec::new();
        let mut max_suffix_length = 0;
        dictionary.suffixes.for_each(|reversed, affixes| {
            max_suffix_length = max_suffix_length.max(reversed.len());
            let mut hash = WordHash::default();
            let hashes = reversed.iter().rev().map(|&c| {
                hash = hash.followed_by(&[c]);
                hash
            });
            let first = suffixes.len();
            suffixes.extend(hashes);
            let is_outer = |&affix: &AffixId| dictionary.affix(affix).has_second_stage;
            if affixes.iter().any(is_outer) {
                outer_suffixes.extend_from_slice(&suffixes[first..]);
            }
        });
        Some(Self {
            entries: HashFilter::new(&dictionary.words.beginnings()),
            suffixes: HashFilter::new(&suffixes),
            outer_suffixes: HashFilter::new(&outer_suffixes),
            max_suffix_length,
        })
    }

    /// Whether an accepted word can start with the text.
    pub(crate) fn might_start_with(
        &self,
        dictionary: &Dictionary,
        text: &[char],
        time_limit: Option<&TimeLimit>,
    ) -> Checked<bool> {
        if self.might_be_stem(text, time_limit)? {
            return Ok(true);
        }
        let trie = &dictionary.prefixes;
        let mut node = AffixNode::ROOT;
        let mut rest = text;
        loop {
            for &strip in trie.group(node).map_or(&[][..], |group| group.strips) {
                // A suffix can begin within the restored text.
                let might_be_stem = match dictionary.strip_text(strip) {
                    [] => self.might_be_stem(rest, time_limit)?,
                    strip => self.might_be_stem(&[strip, rest].concat(), time_limit)?,
                };
                if might_be_stem {
                    return Ok(true);
                }
            }
            let Some((&c, after)) = rest.split_first() else {
                // The text is the beginning of a prefix.
                return Ok(true);
            };
            let Some(next) = trie.next(node, c) else {
                return Ok(false);
            };
            node = next;
            rest = after;
        }
    }

    /// Whether the text can be the beginning of a dictionary entry, followed by the
    /// beginning of a suffix.
    fn might_be_stem(&self, text: &[char], time_limit: Option<&TimeLimit>) -> Checked<bool> {
        spend(time_limit, text.len())?;
        let mut hash = WordHash::default();
        let entry_length = text
            .iter()
            .position(|&c| {
                hash = hash.followed_by(&[c]);
                !self.entries.might_contain(hash)
            })
            .unwrap_or(text.len());
        if entry_length == text.len() {
            return Ok(true);
        }
        let is_suffix =
            |(start, suffix)| start <= entry_length && self.suffixes.might_contain(suffix);
        for (start, suffix) in self.endings(text) {
            if is_suffix((start, suffix)) {
                return Ok(true);
            }
            if self.outer_suffixes.might_contain(suffix) {
                spend(time_limit, start.min(self.max_suffix_length))?;
                if self.endings(&text[..start]).any(is_suffix) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// The hashes of the last characters of the text, as many as suffixes can have,
    /// and where they start.
    fn endings(&self, text: &[char]) -> impl Iterator<Item = (usize, WordHash)> {
        let shortest = text.len().saturating_sub(self.max_suffix_length);
        let mut hash = WordHash::default();
        (shortest..text.len()).rev().map(move |start| {
            let first = WordHash::of(&text[start..=start]);
            hash = first.followed_by_word(hash, text.len() - start - 1);
            (start, hash)
        })
    }
}

/// A set of hashes that may contain more than was added (a Bloom filter).
#[derive(Debug)]
struct HashFilter {
    blocks: Box<[u64]>,
}

impl HashFilter {
    const HASHES_PER_BLOCK: usize = 4;

    fn new(hashes: &[WordHash]) -> Self {
        let blocks = vec![0; hashes.len() / Self::HASHES_PER_BLOCK + 1];
        let mut filter = Self {
            blocks: blocks.into_boxed_slice(),
        };
        for &hash in hashes {
            let (block, bits) = filter.place(hash);
            filter.blocks[block] |= bits;
        }
        filter
    }

    fn might_contain(&self, hash: WordHash) -> bool {
        let (block, bits) = self.place(hash);
        self.blocks[block] & bits == bits
    }

    /// The block for a hash and its two bits there.
    fn place(&self, hash: WordHash) -> (usize, u64) {
        let mixed = hash.mixed();
        let block = (mixed >> 12) as usize % self.blocks.len();
        (block, 1 << (mixed & 63) | 1 << (mixed >> 6 & 63))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hunspell::Hunspell;
    use crate::loading::{ImportOptions, load};

    fn beginnings(affix: &str, words: &str) -> (Dictionary, Option<WordBeginnings>) {
        let words = format!("9\n{words}");
        let dictionary = load(
            affix.as_bytes(),
            &[words.as_bytes()],
            ImportOptions::default(),
        )
        .unwrap();
        let beginnings = WordBeginnings::new(&dictionary);
        (dictionary, beginnings)
    }

    #[test]
    fn knows_entries_with_affixes() {
        let affix = "SET UTF-8\nPFX P Y 1\nPFX P k unver k\nSFX S Y 1\nSFX S en est en\n";
        let (dictionary, beginnings) = beginnings(affix, "kaufen/PS\nab\n");
        let beginnings = beginnings.unwrap();
        for word in ["kaufen", "kaufest", "unveraufen", "unveraufest", "ab"] {
            let word: Vec<char> = word.chars().collect();
            for length in 0..=word.len() {
                assert!(
                    beginnings
                        .might_start_with(&dictionary, &word[..length], None)
                        .unwrap()
                );
            }
        }
        for text in ["x", "kx", "ux", "kaufx", "unverkx", "abc"] {
            let text: Vec<char> = text.chars().collect();
            assert!(
                !beginnings
                    .might_start_with(&dictionary, &text, None)
                    .unwrap(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn knows_nested_suffixes() {
        let affix = "SFX S Y 1\nSFX S 0 ing/T .\nSFX T Y 1\nSFX T g kly g\n";
        let (dictionary, beginnings) = beginnings(affix, "will/S\n");
        let beginnings = beginnings.unwrap();
        let word: Vec<char> = "willinkly".chars().collect();
        for length in 0..=word.len() {
            assert!(
                beginnings
                    .might_start_with(&dictionary, &word[..length], None)
                    .unwrap()
            );
        }
        let text: Vec<char> = "willklyi".chars().collect();
        assert!(
            !beginnings
                .might_start_with(&dictionary, &text, None)
                .unwrap()
        );
    }

    #[test]
    fn a_suffix_can_begin_in_the_text_that_a_prefix_has_replaced() {
        let affix = "PFX P Y 1\nPFX P za qr za\nSFX S Y 1\nSFX S 0 abc .\n";
        let (dictionary, beginnings) = beginnings(affix, "z/PS\n");
        let word: Vec<char> = "qrbc".chars().collect();
        assert!(Hunspell::new(&dictionary).check_word(&word).unwrap());
        for length in 0..=word.len() {
            assert!(
                beginnings
                    .as_ref()
                    .unwrap()
                    .might_start_with(&dictionary, &word[..length], None)
                    .unwrap()
            );
        }
    }

    #[test]
    fn does_not_support_compounds() {
        assert!(beginnings("COMPOUNDFLAG C\n", "ab/C\n").1.is_none());
    }
}
