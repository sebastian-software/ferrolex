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

/// A bit per input position, with bit zero representing the empty prefix.
/// The query is shared by all candidates in a search stage.
pub(super) struct Matcher<'a> {
    input: &'a [char],
    latin: [u32; 256],
}

impl<'a> Matcher<'a> {
    pub(super) fn new(input: &'a [char]) -> Self {
        let mut latin = [0; 256];
        for (i, &ch) in input.iter().take(31).enumerate() {
            if let Some(mask) = latin.get_mut(ch as usize) {
                *mask |= 1 << i;
            }
        }
        Self { input, latin }
    }

    fn positions(&self, ch: char) -> u32 {
        self.latin.get(ch as usize).copied().unwrap_or_else(|| {
            self.input
                .iter()
                .enumerate()
                .fold(0, |bits, (i, &x)| bits | (u32::from(x == ch) << i))
        })
    }

    /// Return the exact distance up to the search radius, or radius + 1.
    pub(super) fn bounded<const R: usize>(&self, word: &str) -> usize {
        const { assert!(R <= 3) }
        let n = self.input.len();
        if n > 31 {
            return distance(self.input, &word.chars().collect::<Vec<_>>()).min(R + 1);
        }
        if n.abs_diff(word.chars().count()) > R {
            return R + 1;
        }
        // Each row holds the reachable prefix lengths at budgets 0..=3.
        // Before reading any characters only deletions are possible.
        let mut prev = [1u32, 3, 7, 15];
        let mut older = [0; 4];
        let mut last = 0;
        for ch in word.chars() {
            let matching = self.positions(ch);
            let mut row = [0; 4];
            row[0] = (prev[0] & matching) << 1;
            for k in 1..=R {
                // A swap consumes both letters at once, so it cannot overlap
                // another edit. Other transitions use the ordinary OSA rows.
                let swap = ((older[k - 1] & matching) << 1) & last;
                let advance = (prev[k] & matching) | prev[k - 1] | row[k - 1] | swap;
                row[k] = prev[k - 1] | (advance << 1);
            }
            if row[R] == 0 {
                return R + 1;
            }
            older = prev;
            prev = row;
            last = matching;
        }
        (0..=R).find(|&k| prev[k] & (1 << n) != 0).unwrap_or(R + 1)
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_edits_agree_with_full_alignment() {
        let mut words = vec![String::new()];
        for len in 1..=5 {
            for mut i in 0..3_usize.pow(len) {
                words.push(
                    (0..len)
                        .map(|_| {
                            let ch = ['a', 'ü', 'λ'][i % 3];
                            i /= 3;
                            ch
                        })
                        .collect(),
                );
            }
        }
        words.extend(["a".repeat(31), "a".repeat(32)]);
        for input in &words {
            let a: Vec<_> = input.chars().collect();
            let matcher = Matcher::new(&a);
            for word in &words {
                let d = distance(&a, &word.chars().collect::<Vec<_>>());
                assert_eq!(matcher.bounded::<1>(word), d.min(2), "{input} {word}");
                assert_eq!(matcher.bounded::<2>(word), d.min(3), "{input} {word}");
                assert_eq!(matcher.bounded::<3>(word), d.min(4), "{input} {word}");
            }
        }
    }
}
