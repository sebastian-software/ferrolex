use super::beginnings::Beginning;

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

/// The code of all letters that do not have their own.
const OTHER: u8 = 1;

/// A byte for a letter. Only letters after Latin-1 share a code. It is never zero.
pub(super) fn code(c: char) -> u8 {
    u8::try_from(c).unwrap_or(OTHER).max(OTHER)
}

/// A bit per input position, with bit zero representing the empty prefix.
/// The query is shared by all candidates in a search stage.
pub(super) struct Matcher<'a> {
    input: &'a [char],
    /// The positions of the letters by their codes.
    positions: [u32; 256],
}

impl<'a> Matcher<'a> {
    pub(super) fn new(input: &'a [char]) -> Self {
        let mut positions = [0; 256];
        for (i, &c) in input.iter().take(31).enumerate() {
            positions[usize::from(code(c))] |= 1 << i;
        }
        Self { input, positions }
    }

    pub(super) fn letters(&self) -> impl Iterator<Item = char> {
        self.input.iter().copied()
    }

    /// Whether the codes of the letters are enough to compare them.
    pub(super) fn has_unique_codes(&self) -> bool {
        self.positions[usize::from(OTHER)] == 0
    }

    fn positions(&self, c: char) -> u32 {
        let code = code(c);
        if code != OTHER || self.has_unique_codes() {
            return self.positions[usize::from(code)];
        }
        self.input
            .iter()
            .enumerate()
            .fold(0, |bits, (i, &x)| bits | (u32::from(x == c) << i))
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
        let mut state = State::new();
        if word.chars().all(|ch| self.advance::<R>(&mut state, ch)) {
            self.finish::<R>(&state)
        } else {
            R + 1
        }
    }

    /// Whether a word with this beginning can be within `R` edits.
    pub(super) fn might_begin_with<const R: usize>(&self, beginning: Beginning) -> bool {
        let mut state = State::new();
        let mut codes = beginning.codes().into_iter().take_while(|&code| code != 0);
        codes.all(|code| self.advance_by_code::<R>(&mut state, code))
    }

    /// Whether a word that goes on like this after its beginning is within `R` edits.
    pub(super) fn goes_on<const R: usize>(
        &self,
        mut state: State,
        mut rest: impl Iterator<Item = char>,
    ) -> bool {
        rest.all(|c| self.advance::<R>(&mut state, c)) && self.finish::<R>(&state) <= R
    }

    /// Reads one more character of a word. Returns false once every
    /// continuation needs more than `R` edits. Inputs are limited to 31 characters.
    pub(super) fn advance<const R: usize>(&self, state: &mut State, ch: char) -> bool {
        Self::advance_to::<R>(state, self.positions(ch))
    }

    /// The same for a letter that is only known by its code. Letters with the same code
    /// are treated as equal.
    pub(super) fn advance_by_code<const R: usize>(&self, state: &mut State, code: u8) -> bool {
        Self::advance_to::<R>(state, self.positions[usize::from(code)])
    }

    fn advance_to<const R: usize>(state: &mut State, matching: u32) -> bool {
        const { assert!(R <= 3) }
        let State { prev, older, last } = state;
        let mut row = [0; 4];
        row[0] = (prev[0] & matching) << 1;
        for k in 1..=R {
            // A swap consumes both letters at once, so it cannot overlap
            // another edit. Other transitions use the ordinary OSA rows.
            let swap = ((older[k - 1] & matching) << 1) & *last;
            let advance = (prev[k] & matching) | prev[k - 1] | row[k - 1] | swap;
            row[k] = prev[k - 1] | (advance << 1);
        }
        *older = *prev;
        *prev = row;
        *last = matching;
        row[R] != 0
    }

    /// The distance for the characters read so far, up to `R` or `R + 1`.
    pub(super) fn finish<const R: usize>(&self, state: &State) -> usize {
        let end = 1 << self.input.len();
        (0..=R).find(|&k| state.prev[k] & end != 0).unwrap_or(R + 1)
    }
}

/// Where an alignment stands after reading part of a word. Copies let words
/// with the same beginning share its cost.
#[derive(Clone, Copy)]
pub(super) struct State {
    // Each row holds the reachable prefix lengths at budgets 0..=3.
    prev: [u32; 4],
    older: [u32; 4],
    last: u32,
}

impl State {
    /// Before reading any characters only deletions are possible.
    pub(super) fn new() -> Self {
        Self {
            prev: [1, 3, 7, 15],
            older: [0; 4],
            last: 0,
        }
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
