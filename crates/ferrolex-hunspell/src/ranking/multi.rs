//! A length-banded fallback for general combinations of edits.
use super::engine::HunspellDictionary;
use super::{common::Matcher, search::Index};

const MAX_LEN: usize = 24;
const RADIUS: usize = 3;

// Keep the masks contiguous. Only candidates that pass the inventory
// filter need a word lookup. IDs address the roots followed by corpus words.
struct Bucket {
    masks: Vec<u128>,
    ids: Vec<u32>,
}

pub(super) struct Multi<'a> {
    lengths: Vec<Bucket>,
    corpus: Vec<&'a str>,
}

// Four unary count bits per character class. Collisions and saturation
// can only weaken the lower bound. Each edit removes or adds at most one
// character, and a swap leaves the inventory unchanged.
fn inventory(chars: impl Iterator<Item = char>) -> u128 {
    let mut mask = 0u128;
    for ch in chars {
        // Fold the initial capital in a corpus candidate the same way
        // as the stored lowercase token, including non-ASCII letters.
        // ASCII case differs by 32 and therefore maps to the same class.
        let folded = if ch.is_ascii() {
            ch
        } else {
            ch.to_lowercase().next().unwrap_or(ch)
        };
        let start = (u32::from(folded) % 32) * 4;
        let count = ((mask >> start) & 15).count_ones();
        if count < 4 {
            mask |= 1 << (start + count);
        }
    }
    mask
}

impl<'a> Multi<'a> {
    pub(super) fn new(index: &Index<'a>, corpus: impl Iterator<Item = &'a str>) -> Self {
        let corpus: Vec<_> = corpus.collect();
        let words = index.roots.iter().chain(&corpus).copied();
        let mut sizes = [0; MAX_LEN + RADIUS + 1];
        for text in words.clone() {
            if let Some(size) = sizes.get_mut(text.chars().count()) {
                *size += 1;
            }
        }
        let mut lengths: Vec<_> = sizes
            .into_iter()
            .map(|size| Bucket {
                masks: Vec::with_capacity(size),
                ids: Vec::with_capacity(size),
            })
            .collect();
        for (id, text) in words.enumerate() {
            if let Some(bucket) = lengths.get_mut(text.chars().count()) {
                bucket
                    .ids
                    .push(u32::try_from(id).expect("bounded dictionary and frequency files"));
                bucket.masks.push(inventory(text.chars()));
            }
        }
        Self { lengths, corpus }
    }

    pub(super) fn add(
        &self,
        index: &Index<'_>,
        dictionary: &HunspellDictionary,
        typo: &str,
        words: &mut Vec<String>,
    ) {
        let input: Vec<_> = typo.chars().collect();
        let n = input.len();
        let matcher = Matcher::new(&input);
        if !(5..=MAX_LEN).contains(&n) || words.iter().any(|w| matcher.bounded::<1>(w) <= 1) {
            return;
        }
        let mask = inventory(input.iter().copied());
        let title = input[0].is_uppercase();
        let mut added = Vec::new();
        let mut parts_of = super::part_finder(dictionary);
        let mut titled = String::new();
        for len in n - RADIUS..=n + RADIUS {
            let bucket = &self.lengths[len];
            for (i, &letters) in bucket.masks.iter().enumerate() {
                if (mask & !letters).count_ones() > 3 || (letters & !mask).count_ones() > 3 {
                    continue;
                }
                let id = bucket.ids[i] as usize;
                let corpus = id >= index.roots.len();
                let text = if corpus {
                    self.corpus[id - index.roots.len()]
                } else {
                    index.roots[id]
                };
                let word = if corpus && title {
                    let mut chars = text.chars();
                    let Some(initial) = chars.next() else {
                        continue;
                    };
                    let mut upper = initial.to_uppercase();
                    let Some(first) = upper.next() else { continue };
                    if upper.next().is_some() || first.to_lowercase().next() != Some(initial) {
                        continue;
                    }
                    titled.clear();
                    titled.push(first);
                    titled.push_str(chars.as_str());
                    titled.as_str()
                } else {
                    text
                };
                let edits = matcher.bounded::<RADIUS>(word);
                if edits > RADIUS || (!corpus && edits <= 2) {
                    continue;
                }
                if words.iter().any(|w| w == word) || !dictionary.contains(word) {
                    continue;
                }
                // Frequencies are evidence of usage only. Require a real
                // derivation for tokens that did not come from the root index.
                if !corpus || index.derived(&mut parts_of, word) {
                    added.push(word.to_owned());
                }
            }
        }
        added.sort_unstable();
        added.dedup();
        words.extend(added);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovers_three_substitutions_without_accepting_corpus_noise() {
        let aff = "SET UTF-8\nNOSUGGEST !\nSFX S Y 1\nSFX S 0 s .\n";
        let dic = "3\nplanet/S\nplaner/!\nplanned\n";
        let dictionary =
            super::super::engine::import(aff.as_bytes(), dic.as_bytes()).expect("fixture");
        let index = Index::new(aff, dic).expect("fixture");
        let multi = Multi::new(&index, ["planer", "planets", "plaxxx"].into_iter());
        let mut words = Vec::new();
        multi.add(&index, &dictionary, "plaxxx", &mut words);
        assert!(words.iter().any(|w| w == "planet"));
        assert!(!words.iter().any(|w| w == "planer" || w == "plaxxx"));
        multi.add(&index, &dictionary, "plaxeys", &mut words);
        assert!(words.iter().any(|w| w == "planets"));
    }
}
