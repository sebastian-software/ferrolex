//! Exact second-pass search over folded spellings.

use rustc_hash::FxHashMap;

/// A reusable search index over caller-normalized word forms.
///
/// Apply the same folding to the vocabulary and queries. Distances count Unicode
/// scalar insertions, deletions and substitutions. Unlike the word-list suggester,
/// this stage counts a transposition as two edits and does no ranking.
///
/// ```
/// use ferrolex_suggest::FormIndex;
/// let index = FormIndex::new(["casa", "case", "treno"]);
/// assert_eq!(index.search("csa"), [(0, 1), (1, 2)]);
/// ```
#[derive(Debug, Default)]
pub struct FormIndex<'a> {
    lengths: FxHashMap<usize, Bucket<'a>>,
}

#[derive(Debug, Default)]
struct Bucket<'a> {
    forms: Vec<(usize, &'a str)>,
    masks: FxHashMap<(char, usize), Vec<u64>>,
}

// Bound memory for large alphabets. Unindexed occurrences can only
// admit extra candidates, which still have to pass the exact check.
const MASK_CAP: usize = 256;

fn occurrences(text: &str) -> impl Iterator<Item = (char, usize)> {
    let mut counts = FxHashMap::default();
    text.chars().map(move |ch| {
        let count = counts.entry(ch).or_insert(0);
        *count += 1;
        (ch, *count)
    })
}

impl<'a> FormIndex<'a> {
    /// Indexes forms in input order, retaining duplicates and borrowing the strings.
    #[must_use]
    pub fn new(forms: impl IntoIterator<Item = &'a str>) -> Self {
        let mut index = Self::default();
        for (position, form) in forms.into_iter().enumerate() {
            let bucket = index.lengths.entry(form.chars().count()).or_default();
            bucket.forms.push((position, form));
        }
        for bucket in index.lengths.values_mut() {
            let blocks = bucket.forms.len().div_ceil(64);
            for (i, &(_, form)) in bucket.forms.iter().enumerate() {
                for token in occurrences(form) {
                    let mask = if bucket.masks.len() < MASK_CAP {
                        bucket.masks.entry(token).or_insert_with(|| vec![0; blocks])
                    } else if let Some(mask) = bucket.masks.get_mut(&token) {
                        mask
                    } else {
                        continue;
                    };
                    mask[i / 64] |= 1 << (i % 64);
                }
            }
        }
        index
    }

    /// Returns (input position, Levenshtein distance) pairs in input order.
    /// The second pass allows half the query length, rounded down and clamped
    /// to two through four edits.
    #[must_use]
    pub fn search(&self, query: &str) -> Vec<(usize, usize)> {
        let chars: Vec<_> = query.chars().collect();
        let n = chars.len();
        let limit = (n / 2).clamp(2, 4);
        let tokens: Vec<_> = occurrences(query).collect();
        let mut row = vec![0; n + 1];
        let mut hits = Vec::new();
        for length in n.saturating_sub(limit)..=n + limit {
            let Some(bucket) = self.lengths.get(&length) else {
                continue;
            };
            // max(n, length) - shared occurrences is a lower bound on edits.
            let budget = limit - length.saturating_sub(n);
            bucket.visit(&tokens, budget, |position, form| {
                let d = distance(&chars, form, &mut row);
                if d <= limit {
                    hits.push((position, d));
                }
            });
        }
        hits.sort_unstable_by_key(|hit| hit.0);
        hits
    }
}

impl Bucket<'_> {
    fn visit(&self, tokens: &[(char, usize)], budget: usize, mut emit: impl FnMut(usize, &str)) {
        let mut masks = Vec::with_capacity(tokens.len());
        let mut remaining = budget;
        for token in tokens {
            if let Some(mask) = self.masks.get(token) {
                masks.push(mask);
            } else if self.masks.len() < MASK_CAP {
                if remaining == 0 {
                    return;
                }
                remaining -= 1;
            }
        }
        for (block, forms) in self.forms.chunks(64).enumerate() {
            // Bit i survives in slots[j] with at most j missing occurrences.
            let mut slots = [u64::MAX >> (64 - forms.len()); 5];
            for mask in &masks {
                let present = mask[block];
                for j in (1..=remaining).rev() {
                    slots[j] = (slots[j] & present) | slots[j - 1];
                }
                slots[0] &= present;
                if slots[remaining] == 0 {
                    break;
                }
            }
            let mut bits = slots[remaining];
            while bits != 0 {
                let (position, form) = forms[bits.trailing_zeros() as usize];
                emit(position, form);
                bits &= bits - 1;
            }
        }
    }
}

fn distance(query: &[char], form: &str, row: &mut [usize]) -> usize {
    for (i, value) in row.iter_mut().enumerate() {
        *value = i;
    }
    for ch in form.chars() {
        let mut diagonal = row[0];
        row[0] += 1;
        for (i, &other) in query.iter().enumerate() {
            let above = row[i + 1];
            row[i + 1] = (diagonal + usize::from(ch != other)).min(1 + above.min(row[i]));
            diagonal = above;
        }
    }
    row[query.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_scan_across_blocks_and_mask_cap() {
        let mut forms: Vec<_> = ('一'..='俿').map(|c| format!("à{c}βαa")).collect();
        forms.extend(
            [
                "", "a", "ba", "ab", "ab", "aab", "aaaabbbb", "bbbbaaaa", "abcdefgh",
            ]
            .map(String::from),
        );
        let index = FormIndex::new(forms.iter().map(String::as_str));
        for query in [
            "",
            "ab",
            "à俿βαa",
            "à一βαa",
            "aaaaab",
            "aaaabbbb",
            "abcfedgh",
        ] {
            let chars: Vec<_> = query.chars().collect();
            let limit = (chars.len() / 2).clamp(2, 4);
            let mut row = vec![0; chars.len() + 1];
            let expected: Vec<_> = forms
                .iter()
                .enumerate()
                .filter_map(|(i, form)| {
                    let d = distance(&chars, form, &mut row);
                    (d <= limit).then_some((i, d))
                })
                .collect();
            assert_eq!(index.search(query), expected);
        }
        assert_eq!(
            FormIndex::new(["ba", "a", "ab", "âb"]).search("ab"),
            [(0, 2), (1, 1), (2, 0), (3, 1)]
        );
    }
}
