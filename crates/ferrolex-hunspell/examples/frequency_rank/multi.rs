//! A length-banded fallback for general combinations of edits.
use super::{Counts, distance, search::Index};
use ferrolex_hunspell::HunspellDictionary;

const MAX_LEN: usize = 24;
const RADIUS: usize = 3;

struct Entry<'a> {
    text: &'a str,
    letters: u128,
}

pub(super) struct Multi<'a> {
    lengths: Vec<Vec<Entry<'a>>>,
    root_counts: Vec<usize>,
}

// Four unary count bits per character class. Collisions and saturation
// can only weaken the lower bound. Each edit removes or adds at most one
// character, and a swap leaves the inventory unchanged.
fn inventory(chars: impl Iterator<Item = char>) -> u128 {
    let mut mask = 0u128;
    for ch in chars {
        // Fold the initial capital in a corpus candidate the same way
        // as the stored lowercase token, including non-ASCII letters.
        let start = (u32::from(ch.to_lowercase().next().unwrap_or(ch)) % 32) * 4;
        let count = ((mask >> start) & 15).count_ones();
        if count < 4 {
            mask |= 1 << (start + count);
        }
    }
    mask
}

impl<'a> Multi<'a> {
    pub(super) fn new(index: &'a Index<'_>, counts: &'a Counts) -> Self {
        let mut lengths: Vec<Vec<Entry<'a>>> = (0..=MAX_LEN + RADIUS).map(|_| Vec::new()).collect();
        let mut root_counts = vec![0; lengths.len()];
        for (text, corpus) in index
            .roots
            .iter()
            .map(|&w| (w, false))
            .chain(counts.keys().map(|w| (w.as_str(), true)))
        {
            let n = text.chars().count();
            if let Some(bucket) = lengths.get_mut(n) {
                if !corpus {
                    root_counts[n] += 1;
                }
                bucket.push(Entry {
                    text,
                    letters: inventory(text.chars()),
                });
            }
        }
        Self {
            lengths,
            root_counts,
        }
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
        if !(5..=MAX_LEN).contains(&n)
            || words
                .iter()
                .any(|w| distance(&input, &w.chars().collect::<Vec<_>>()) <= 1)
        {
            return;
        }
        let mask = inventory(input.iter().copied());
        let title = input[0].is_uppercase();
        let mut added = Vec::new();
        let mut chars = Vec::with_capacity(n + RADIUS);
        for len in n - RADIUS..=n + RADIUS {
            for (i, entry) in self.lengths[len].iter().enumerate() {
                let corpus = i >= self.root_counts[len];
                if (mask & !entry.letters).count_ones() > 3
                    || (entry.letters & !mask).count_ones() > 3
                {
                    continue;
                }
                chars.clear();
                chars.extend(entry.text.chars());
                if corpus && title {
                    let mut upper = chars[0].to_uppercase();
                    let Some(first) = upper.next() else { continue };
                    if upper.next().is_some() || first.to_lowercase().next() != Some(chars[0]) {
                        continue;
                    }
                    chars[0] = first;
                }
                let edits = distance(&input, &chars);
                if edits > RADIUS || (!corpus && edits <= 2) {
                    continue;
                }
                let word: String = chars.iter().collect();
                if words.contains(&word) || !dictionary.contains(&word) {
                    continue;
                }
                // Frequencies are evidence of usage only. Require a real
                // derivation for tokens that did not come from the root index.
                if !corpus || index.derived(dictionary, &word) {
                    added.push(word);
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
            ferrolex_hunspell::import(aff.as_bytes(), dic.as_bytes()).expect("fixture");
        let index = Index::new(aff, dic).expect("fixture");
        let counts = Counts::from([
            ("planer".into(), 10),
            ("planets".into(), 10),
            ("plaxxx".into(), 10),
        ]);
        let multi = Multi::new(&index, &counts);
        let mut words = Vec::new();
        multi.add(&index, &dictionary, "plaxxx", &mut words);
        assert!(words.iter().any(|w| w == "planet"));
        assert!(!words.iter().any(|w| w == "planer" || w == "plaxxx"));
        multi.add(&index, &dictionary, "plaxeys", &mut words);
        assert!(words.iter().any(|w| w == "planets"));
    }
}
