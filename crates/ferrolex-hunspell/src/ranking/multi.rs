//! A length-banded fallback for general combinations of edits.
use super::engine::HunspellDictionary;
use super::{beginnings::Beginning, common::Matcher, search::Index};

const MAX_LEN: usize = 24;
const RADIUS: usize = 3;

// Keep the masks contiguous. Only candidates that pass the inventory
// filter need their beginning, and only those that begin alike need a word
// lookup. IDs address the roots followed by corpus words.
struct Bucket {
    masks: Vec<u128>,
    beginnings: Vec<Beginning>,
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
                beginnings: Vec::with_capacity(size),
                ids: Vec::with_capacity(size),
            })
            .collect();
        for (id, text) in words.enumerate() {
            if let Some(bucket) = lengths.get_mut(text.chars().count()) {
                bucket
                    .ids
                    .push(u32::try_from(id).expect("bounded dictionary and frequency files"));
                bucket.masks.push(inventory(text.chars()));
                bucket.beginnings.push(Beginning::of(text.chars()));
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
        let mut derivations = super::derivations(dictionary);
        let mut is_correct = super::batch_checker(dictionary);
        let mut letters = Vec::new();
        let mut titled = String::new();
        let mut alike = Vec::new();
        for len in n - RADIUS..=n + RADIUS {
            let bucket = &self.lengths[len];
            // The longer word has more letters that the other one does not have. Few
            // words pass, but it is hard to predict which ones.
            alike.resize(bucket.masks.len(), 0);
            let mut count = 0;
            for (i, &letters) in bucket.masks.iter().enumerate() {
                let extra = if len < n {
                    mask & !letters
                } else {
                    letters & !mask
                };
                alike[count] = i;
                count += usize::from(extra.count_ones() <= 3);
            }
            for &i in &alike[..count] {
                let id = bucket.ids[i] as usize;
                let corpus = id >= index.roots.len();
                let mut beginning = bucket.beginnings[i];
                if corpus && title {
                    beginning = beginning.in_title_case();
                }
                if !matcher.might_begin_with::<RADIUS>(beginning) {
                    continue;
                }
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
                if words.iter().any(|w| w == word) {
                    continue;
                }
                // Frequencies are evidence of usage only. Require a real
                // derivation for tokens that did not come from the root index.
                letters.clear();
                letters.extend(word.chars());
                if !corpus || (is_correct(&letters) && index.derived(&mut derivations, word)) {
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
    use super::super::common::distance;
    use super::*;

    #[test]
    fn recovers_three_substitutions_without_accepting_corpus_noise() {
        let aff = "SET UTF-8\nNOSUGGEST !\nSFX S Y 1\nSFX S 0 s .\n";
        let dic = "3\nplanet/S\nplaner/!\nplanned\n";
        let dictionary =
            super::super::engine::import(aff.as_bytes(), dic.as_bytes()).expect("fixture");
        let (index, _) = Index::new(aff, dic, |roots| vec![true; roots.len()]).expect("fixture");
        let multi = Multi::new(&index, ["planer", "planets", "plaxxx"].into_iter());
        let mut words = Vec::new();
        multi.add(&index, &dictionary, "plaxxx", &mut words);
        assert!(words.iter().any(|w| w == "planet"));
        assert!(!words.iter().any(|w| w == "planer" || w == "plaxxx"));
        multi.add(&index, &dictionary, "plaxeys", &mut words);
        assert!(words.iter().any(|w| w == "planets"));
    }

    #[test]
    fn filters_keep_all_words_within_three_edits() {
        // The last two letters share a code, and repeated letters fill up the inventory.
        let letters = ['a', 'ä', 'ł', 'ж'];
        let stems: Vec<String> = (0..4_usize.pow(7))
            .step_by(5)
            .map(|bits| (0..7).map(|i| letters[bits >> (2 * i) & 3]).collect())
            .collect();
        let aff = "SET UTF-8\nSFX S Y 1\nSFX S 0 äs .\n";
        let dic = format!("{}\n{}/S\n", stems.len(), stems.join("/S\n"));
        let dictionary = super::super::engine::import(aff.as_bytes(), dic.as_bytes()).unwrap();
        let (index, _) = Index::new(aff, &dic, |roots| vec![true; roots.len()]).unwrap();
        let tokens: Vec<_> = stems.iter().map(|stem| format!("{stem}äs")).collect();
        let multi = Multi::new(&index, tokens.iter().map(|token| &token[..]));
        for typo in [
            "xxxaäał",
            "Äxxaäałäs",
            "жxxжałaaäs",
            "Łxaxaжaaäx",
            "aaaaaaaaäs",
        ] {
            let input: Vec<_> = typo.chars().collect();
            let distance_to = |word: &str| distance(&input, &word.chars().collect::<Vec<_>>());
            let title = |token: &String| -> String {
                let mut chars = token.chars();
                chars.next().unwrap().to_uppercase().chain(chars).collect()
            };
            let is_title = input[0].is_uppercase();
            let roots = stems.iter().filter(|stem| distance_to(stem) == 3).cloned();
            let forms = tokens
                .iter()
                .map(|token| {
                    if is_title {
                        title(token)
                    } else {
                        token.clone()
                    }
                })
                .filter(|token| distance_to(token) <= 3);
            let mut expected: Vec<_> = roots.chain(forms).collect();
            expected.sort_unstable();
            assert!(!expected.is_empty(), "{typo}");
            let mut words = Vec::new();
            multi.add(&index, &dictionary, typo, &mut words);
            assert_eq!(words, expected, "{typo}");
        }
    }
}
