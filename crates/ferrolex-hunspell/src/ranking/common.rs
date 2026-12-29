use super::{engine, search};
// Optimal string alignment distance. One adjacent swap costs one edit.
pub(super) fn distance(a: &[char], b: &[char]) -> usize {
    let mut prev: Vec<_> = (0..=b.len()).collect();
    let mut older = prev.clone();
    let mut row = prev.clone();
    for (i, &x) in a.iter().enumerate() {
        row[0] = i + 1;
        for (j, &y) in b.iter().enumerate() {
            row[j + 1] = (prev[j + 1] + 1)
                .min(row[j] + 1)
                .min(prev[j] + usize::from(x != y));
            if i > 0 && j > 0 && x == b[j - 1] && y == a[i - 1] {
                row[j + 1] = row[j + 1].min(older[j - 1] + 1);
            }
        }
        std::mem::swap(&mut older, &mut prev);
        std::mem::swap(&mut prev, &mut row);
    }
    prev[b.len()]
}

// A small prior for preserving word boundaries. Trust the discovery order
// most at the front. A late original suggestion should have the same chance
// as one added later by the index. Missing counts mean fewer than two
// observations in the corpus, so use a one-point discount for known words.
pub(super) fn prior(typo: &str, word: &str, index: usize, seen: bool) -> usize {
    let initial = usize::from(typo.chars().next() != word.chars().next());
    let ending = usize::from(typo.chars().next_back() != word.chars().next_back());
    index.min(2) + 3 * initial + 2 * ending + usize::from(!seen)
}

pub(super) fn expand(
    index: &search::Index<'_>,
    dictionary: &engine::HunspellDictionary,
    typo: &str,
    words: &mut Vec<String>,
) {
    let original_len = words.len();
    for word in index.nearby(typo) {
        if !words[..original_len].iter().any(|w| w == word) && dictionary.contains(word) {
            words.push(word.to_owned());
        }
    }
}
