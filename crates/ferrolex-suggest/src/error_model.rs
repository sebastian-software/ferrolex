//! Weighted edit costs used by the spelling ranker.

use std::str::Chars;

const EDIT: u32 = 8;

/// The cost of most letters in place of another one.
const OTHER: u8 = 8;

/// The least that a letter costs if only one of the words has it.
const LEAST_GAP: u32 = 3;

/// How far the alignment of similar words can be from the diagonal.
const BAND: usize = 2;

/// Words need to be longer than this for the band to save time.
const SHORT: usize = 8;

/// Longer parts of words need memory from the heap.
const STACK: usize = 12;

/// The cost of a letter that the other word does not have.
fn gap(previous: Option<char>, letter: char, german: bool) -> u32 {
    if !german && matches!(letter, '\'' | '’') {
        LEAST_GAP
    } else if previous == Some(letter) {
        4
    } else {
        EDIT
    }
}

/// The cost of letters that the other word does not have.
fn gaps(mut previous: Option<char>, letters: Chars<'_>, german: bool) -> u32 {
    letters
        .map(|letter| gap(previous.replace(letter), letter, german))
        .sum()
}

fn to_lower_case(letter: char) -> char {
    if letter.is_ascii() {
        letter.to_ascii_lowercase()
    } else {
        letter.to_lowercase().next().unwrap_or(letter)
    }
}

/// A letter of a candidate.
#[derive(Clone, Copy, Default)]
struct Letter {
    char: char,
    gap: u32,
}

/// Prepares the letters that follow `previous` in a word, in one of the buffers.
fn letters<'b>(
    mut previous: Option<char>,
    word: &str,
    german: bool,
    stack: &'b mut [Letter; STACK],
    heap: &'b mut Vec<Letter>,
) -> &'b [Letter] {
    let length = word.chars().count();
    let letters = if length <= STACK {
        &mut stack[..length]
    } else {
        heap.resize(length, Letter::default());
        &mut heap[..]
    };
    for (slot, char) in letters.iter_mut().zip(word.chars()) {
        let gap = gap(previous.replace(char), char, german);
        *slot = Letter { char, gap };
    }
    letters
}

// Approximate key centers in quarter-key units. The input is text, so
// these are layout distances rather than measured touchscreen coordinates.
fn center(key: char, german: bool) -> Option<(i32, i32)> {
    let rows = if german {
        ["qwertzuiopü", "asdfghjklöä", "yxcvbnm"]
    } else {
        ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
    };
    for (row, (offset, y)) in rows.into_iter().zip([(0, 0), (1, 4), (3, 8)]) {
        if let Some(column) = row.chars().position(|c| c == key) {
            return Some((offset + 4 * i32::try_from(column).ok()?, y));
        }
    }
    None
}

fn spatial(a: char, b: char, german: bool) -> u8 {
    let (Some((x, y)), Some((other_x, other_y))) = (center(a, german), center(b, german)) else {
        return OTHER;
    };
    // A clipped quadratic penalty approximates a Gaussian negative log
    // likelihood. Keep horizontal neighbors at the original six points.
    let squared = (x - other_x).pow(2) + (y - other_y).pow(2);
    match squared {
        0..=20 => 6,
        21..=32 => 7,
        _ => OTHER,
    }
}

/// A letter of the typo with everything about it that does not depend on the other word.
#[derive(Clone, Debug)]
struct TypoLetter {
    char: char,
    gap: u32,
    /// A letter that can stand for this one and the one before it.
    merged: Option<char>,
    /// Whether it can stand for two letters.
    is_merged: bool,
    /// The costs of the letters in Latin-1 in its place.
    costs: [u8; 256],
}

impl TypoLetter {
    fn new(previous: Option<char>, char: char, german: bool, geometry: bool) -> Self {
        Self {
            char,
            gap: gap(previous, char, german),
            merged: previous.and_then(|previous| merged(previous, char, german)),
            is_merged: matches!(
                char,
                'f' | 'F' | 'ß' | 'ẞ' | 'ä' | 'ö' | 'ü' | 'Ä' | 'Ö' | 'Ü'
            ),
            costs: Self::costs(char, german, geometry),
        }
    }

    fn costs(char: char, german: bool, geometry: bool) -> [u8; 256] {
        let mut costs = [OTHER; 256];
        let mut set = |letter: char, cost| {
            for variant in letter.to_uppercase().chain([letter]) {
                if let Some(slot) = costs.get_mut(variant as usize) {
                    *slot = cost;
                }
            }
        };
        let lower = to_lower_case(char);
        let rows = if german {
            "qwertzuiopü asdfghjklöä yxcvbnm"
        } else {
            "qwertyuiop asdfghjkl zxcvbnm"
        };
        if geometry {
            for key in rows.chars().filter(|&key| key != lower) {
                set(key, spatial(lower, key, german));
            }
        } else if lower != ' '
            && let Some((before, after)) = rows.split_once(lower)
        {
            for key in [before.chars().next_back(), after.chars().next()] {
                if let Some(key) = key.filter(|&key| key != ' ') {
                    set(key, 6);
                }
            }
        }
        let umlaut = match lower {
            'a' => Some('ä'),
            'o' => Some('ö'),
            'u' => Some('ü'),
            'ä' => Some('a'),
            'ö' => Some('o'),
            'ü' => Some('u'),
            _ => None,
        };
        if let Some(umlaut) = umlaut.filter(|_| german) {
            set(umlaut, 4);
        }
        if let Some(slot) = costs.get_mut(char as usize) {
            *slot = 0;
        }
        costs
    }

    /// The cost of another letter in its place.
    fn cost(&self, other: char) -> u32 {
        let cost = self.costs.get(other as usize).copied();
        cost.unwrap_or_else(|| self.cost_after_latin(other)).into()
    }

    #[cold]
    fn cost_after_latin(&self, other: char) -> u8 {
        let lower = to_lower_case(other);
        if other == self.char {
            0
        } else if lower == self.char {
            OTHER
        } else {
            self.costs.get(lower as usize).copied().unwrap_or(OTHER)
        }
    }

    /// Whether nothing is cheaper than aligning it with the same letter at the same end
    /// of the other word, see [`Costs::of`].
    fn is_anchor(&self) -> bool {
        self.gap == EDIT && !self.is_merged
    }
}

/// The single letter that is spelled like two others.
fn merged(first: char, second: char, german: bool) -> Option<char> {
    match (first, second) {
        ('p', 'h') => Some('f'),
        ('P', 'h') => Some('F'),
        _ if !german => None,
        ('s', 's') => Some('ß'),
        ('S', 'S') => Some('ẞ'),
        ('a', 'e') => Some('ä'),
        ('o', 'e') => Some('ö'),
        ('u', 'e') => Some('ü'),
        ('A', 'e' | 'E') => Some('Ä'),
        ('O', 'e' | 'E') => Some('Ö'),
        ('U', 'e' | 'E') => Some('Ü'),
        _ => None,
    }
}

/// Weighted optimal string alignment with three rolling rows. Swaps and
/// spelling equivalents consume both letters together, without overlap.
#[must_use]
pub fn cost(locale: &str, typo: &str, candidate: &str) -> usize {
    weighted_cost(locale, typo, candidate, false)
}

/// As [`cost`], optionally discounting diagonal keyboard neighbors.
#[must_use]
pub fn weighted_cost(locale: &str, typo: &str, candidate: &str, geometry: bool) -> usize {
    Costs::prepare(locale, typo, geometry).of(candidate)
}

/// The costs of one typo for any number of candidates.
///
/// ```
/// use ferrolex_suggest::error_model::{Costs, cost};
///
/// let costs = Costs::new("en_US", "foto");
/// assert_eq!(costs.of("photo"), cost("en_US", "foto", "photo"));
/// ```
#[derive(Clone, Debug)]
pub struct Costs {
    german: bool,
    typo: Vec<TypoLetter>,
}

impl Costs {
    /// Prepares the letters of the typo.
    #[must_use]
    pub fn new(locale: &str, typo: &str) -> Self {
        Self::prepare(locale, typo, false)
    }

    fn prepare(locale: &str, typo: &str, geometry: bool) -> Self {
        let german = matches!(locale, "de_DE" | "de_AT");
        let mut previous = None;
        let letters = typo
            .chars()
            .map(|letter| TypoLetter::new(previous.replace(letter), letter, german, geometry));
        Self {
            german,
            typo: letters.collect(),
        }
    }

    /// The same as [`cost`] for the candidate.
    ///
    /// Equal letters at the beginnings of both words, and then those at the ends, are
    /// aligned without a search. If they were not aligned, at least one of them would be
    /// a gap that costs a full edit. Nothing else that changes when they are aligned
    /// after all costs more than that, unless the letter can stand for two others.
    #[must_use]
    pub fn of(&self, candidate: &str) -> usize {
        let mut typo = &self.typo[..];
        let mut rest = candidate.chars();
        let mut before = None;
        while let Some((first, others)) = typo.split_first()
            && first.is_anchor()
            && let mut after = rest.clone()
            && after.next() == Some(first.char)
        {
            before = Some(first.char);
            typo = others;
            rest = after;
        }
        while let Some((last, others)) = typo.split_last()
            && last.is_anchor()
            && let mut ahead = rest.clone()
            && ahead.next_back() == Some(last.char)
            && ahead.clone().next_back().or(before) != Some(last.char)
        {
            typo = others;
            rest = ahead;
        }
        if typo.is_empty() {
            return gaps(before, rest, self.german) as usize;
        }
        if rest.as_str().is_empty() {
            return typo.iter().map(|letter| letter.gap).sum::<u32>() as usize;
        }
        let (mut stack, mut heap) = ([Letter::default(); STACK], Vec::new());
        let candidate = letters(before, rest.as_str(), self.german, &mut stack, &mut heap);
        let (length, longest) = (
            typo.len().min(candidate.len()),
            typo.len().max(candidate.len()),
        );
        if length > SHORT {
            // Similar words align near the diagonal. Each letter that only one of the words
            // has costs at least this much, so a cheap alignment cannot have left the band.
            let cost = self.within(typo, candidate, BAND);
            if cost <= LEAST_GAP as usize * (longest - length + 2 * BAND + 2) {
                return cost;
            }
        }
        self.within(typo, candidate, longest)
    }

    /// As [`Self::of`], but the case of the second word of a phrase does not count, because
    /// nobody writes a capital letter within a word. In languages other than German, the
    /// case of the first one does not count either, as in `ilove`.
    #[must_use]
    pub fn of_phrase(&self, candidate: &str) -> usize {
        if !candidate.contains(' ') {
            return self.of(candidate);
        }
        let mut typo = self.typo.iter().map(|letter| letter.char);
        let mut is_initial = !self.german;
        let phrase = candidate.chars().map(|char| {
            if char == ' ' {
                is_initial = true;
                return char;
            }
            let is_same = |typed: &char| to_lower_case(*typed) == to_lower_case(char);
            let typed = typo.next().filter(is_same);
            let typed = typed.filter(|_| std::mem::take(&mut is_initial));
            typed.unwrap_or(char)
        });
        self.of(&phrase.collect::<String>())
    }

    /// The cost of the best alignment in which the positions in the words differ by at
    /// most `band` more than the lengths of the words.
    fn within(&self, a: &[TypoLetter], b: &[Letter], band: usize) -> usize {
        const NEVER: u32 = u32::MAX / 2;
        let before = band + a.len().saturating_sub(b.len());
        let after = band + b.len().saturating_sub(a.len());
        let width = b.len() + 1;
        let mut stack = [0; 3 * (STACK + 1)];
        let mut heap = Vec::new();
        let rows = stack.get_mut(..3 * width).unwrap_or_else(|| {
            heap.resize(3 * width, 0);
            &mut heap
        });
        let (mut prev, rows) = rows.split_at_mut(width);
        let (mut older, mut row) = rows.split_at_mut(width);
        let mut left = 0;
        for (cell, y) in prev[1..].iter_mut().zip(b).take(after) {
            left += y.gap;
            *cell = left;
        }
        if let Some(outside) = prev.get_mut(after + 1) {
            *outside = NEVER;
        }
        let mut last_x = None;
        for (i, x) in a.iter().enumerate() {
            // The cells next to the band can still have the costs of an earlier row.
            let start = i.saturating_sub(before);
            let end = (i + 1 + after).min(b.len());
            let mut left = if i < before { prev[0] + x.gap } else { NEVER };
            row[start] = left;
            if let Some(outside) = row.get_mut(end + 1) {
                *outside = NEVER;
            }
            let mut last_y = start.checked_sub(1).map(|j| b[j].char);
            let above = prev[start..=end].array_windows();
            let cells = row[start + 1..=end].iter_mut().zip(above);
            for (j, (y, (cell, &[diagonal, up]))) in (start..).zip(b[start..end].iter().zip(cells))
            {
                let mut best = (up + x.gap)
                    .min(left + y.gap)
                    .min(diagonal + x.cost(y.char));
                if last_y == Some(x.char) && last_x == Some(y.char) {
                    best = best.min(older[j - 1] + 4);
                }
                if x.merged == Some(y.char) && i > 0 {
                    best = best.min(older[j] + 3);
                }
                if x.is_merged
                    && let Some(other) = last_y
                    && merged(other, y.char, self.german) == Some(x.char)
                {
                    best = best.min(prev[j - 1] + 3);
                }
                *cell = best;
                left = best;
                last_y = Some(y.char);
            }
            last_x = Some(x.char);
            std::mem::swap(&mut older, &mut prev);
            std::mem::swap(&mut prev, &mut row);
        }
        prev[b.len()] as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_initials_in_phrases_can_have_another_case() {
        for (locale, typo, candidate, same) in [
            ("de_DE", "zumbeispiel", "zum Beispiel", "zum beispiel"),
            ("de_DE", "zumBeispiel", "zum beispiel", "zum Beispiel"),
            ("de_DE", "menschenmit", "Menschen mit", "Menschen mit"),
            ("de_DE", "zumbeispiel", "zum BeispieL", "zum beispieL"),
            ("de_DE", "zumbeispiel", "zum Geispiel", "zum Geispiel"),
            ("de_DE", "beispiel", "Beispiel", "Beispiel"),
            ("en_US", "london", "London", "London"),
            ("en_US", "ilove", "I love", "i love"),
            ("en_US", "ilove", "I LOve", "i lOve"),
            ("en_US", "ilove", "U love", "U love"),
            ("en_US", "i", "I love", "i love"),
        ] {
            let costs = Costs::new(locale, typo);
            assert_eq!(costs.of_phrase(candidate), costs.of(same), "{candidate}");
        }
    }

    #[test]
    fn layout_distance_includes_diagonals_and_switches_y_and_z() {
        for (locale, a, b, n) in [
            ("en_US", "t", "f", 7),
            ("de_DE", "z", "g", 7),
            ("en_US", "z", "g", 8),
            ("de_AT", "ü", "ä", 6),
            ("en_US", "m", "n", 6),
            ("de_DE", "x", "?", 8),
        ] {
            assert_eq!(weighted_cost(locale, a, b, true), n);
            assert_eq!(weighted_cost(locale, b, a, true), n);
        }
        assert_eq!(cost("en_US", "t", "f"), 8);
    }

    #[test]
    fn shortcuts_do_not_change_the_costs() {
        // Repeated letters, apostrophes and pairs like "ss" and "ß" have the cheapest gaps.
        for (locale, alphabet) in [
            ("de_DE", ['s', 'ß', 'p', 'h']),
            ("de_DE", ['a', 'e', 'ä', 'x']),
            ("en_US", ['f', 'p', 'h', '\'']),
            ("en_US", ['a', 's', 'x', '’']),
        ] {
            let words: Vec<String> = (0..=6)
                .flat_map(|length| (0..4_usize.pow(length)).map(move |bits| (length, bits)))
                .step_by(7)
                .map(|(length, mut bits)| {
                    let letters = (0..length).map(|_| {
                        let letter = alphabet[bits % 4];
                        bits /= 4;
                        letter
                    });
                    letters.collect()
                })
                .collect();
            for typo in words.iter().step_by(5) {
                let costs = Costs::new(locale, typo);
                for word in &words {
                    let (mut stack, mut heap) = ([Letter::default(); STACK], Vec::new());
                    let letters = letters(None, word, costs.german, &mut stack, &mut heap);
                    let expected = costs.within(&costs.typo, letters, 6);
                    assert_eq!(costs.of(word), expected, "{typo} {word}");
                }
            }
        }
    }

    #[test]
    fn a_band_does_not_change_the_costs() {
        for (locale, alphabet) in [("en_US", ["'", "f", "x"]), ("de_DE", ["s", "ä", "e"])] {
            let mut ends = vec![String::new()];
            for letter in alphabet {
                ends.extend((1..=3).map(|n| letter.repeat(n)));
                ends.extend(alphabet.map(|other| [letter, other].concat()));
            }
            ends.sort_unstable();
            ends.dedup();
            let typos = ends.iter().flat_map(|end| {
                let middle = "acegikmoq";
                [[end, middle].concat(), [middle, end].concat()]
            });
            for typo in typos {
                let costs = Costs::new(locale, &typo);
                // Swaps can be next to the edge of the band.
                let words = ends.iter().flat_map(|start| {
                    ends.iter().flat_map(move |end| {
                        ["caegikmoq", "acegikmqo"].map(|middle| [start, middle, end].concat())
                    })
                });
                for word in words {
                    let (mut stack, mut heap) = ([Letter::default(); STACK], Vec::new());
                    let letters = letters(None, &word, costs.german, &mut stack, &mut heap);
                    let expected = costs.within(&costs.typo, letters, 15);
                    assert_eq!(costs.of(&word), expected, "{typo} {word}");
                }
            }
        }
    }

    #[test]
    fn long_words_cost_the_same_as_short_ones() {
        let long = "abcdefg".repeat(5);
        for (a, b, expected) in [("", "", 0), ("a", "p", 8), ("ph", "f", 3), ("yt", "ty", 4)] {
            let (a, b) = (format!("{long}{a}"), format!("{long}{b}"));
            assert_eq!(cost("en_US", &a, &b), expected);
        }
        assert_eq!(cost("en_US", &long, ""), 8 * 35);
        assert_eq!(cost("en_US", "", &long), 8 * 35);
    }

    #[test]
    fn costs_work_in_both_directions() {
        for (locale, a, b, expected) in [
            ("en_US", "", "", 0),
            ("de_AT", "Grüße", "Grüße", 0),
            ("en_US", "a", "p", 8),
            ("en_US", "photo", "foto", 3),
            ("de_DE", "Haus", "haus", 8),
            ("en_US", "ty", "yt", 4),
            ("en_US", "ball", "bal", 4),
            ("en_US", "well", "we'll", 3),
            ("de_DE", "well", "we'll", 8),
            ("de_DE", "Fuss", "Fuß", 3),
            ("de_AT", "Ueber", "Über", 3),
            ("de_DE", "Tür", "Tur", 4),
            ("de_DE", "tz", "tt", 6),
            ("en_US", "tz", "tt", 8),
            ("en_US", "ty", "tt", 6),
            ("de_AT", "ty", "tt", 8),
            ("en_US", "", "猫", 8),
            ("en_US", "k", "\u{212a}", 8),
            ("en_US", "l", "\u{212a}", 6),
            ("de_DE", "über", "üebr", 4),
            ("de_DE", "Gruesse", "Grüße", 6),
            ("de_DE", "UEBER", "ÜBER", 3),
            ("en_US", "Photo", "Foto", 3),
            ("en_US", "Gruesse", "Grüße", 28),
        ] {
            assert_eq!(cost(locale, a, b), expected, "{locale}: {a} -> {b}");
            assert_eq!(cost(locale, b, a), expected, "{locale}: {b} -> {a}");
        }
    }
}
