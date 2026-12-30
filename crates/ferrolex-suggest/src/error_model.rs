//! Weighted edit costs used by the spelling ranker.

const EDIT: usize = 8;

/// Longer words need memory from the heap.
const STACK: usize = 32;

/// A letter with everything about it that does not depend on the other word.
#[derive(Clone, Copy, Default)]
struct Letter {
    char: char,
    lower: char,
    /// The cost if the other word does not have it.
    gap: usize,
    /// A letter that can stand for this one and the one before it.
    merged: Option<char>,
}

/// Prepares the letters of a word in one of the buffers.
fn letters<'b>(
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
    let mut previous = None;
    for (slot, letter) in letters.iter_mut().zip(word.chars()) {
        let gap = if !german && matches!(letter, '\'' | '’') {
            3
        } else if previous == Some(letter) {
            4
        } else {
            EDIT
        };
        *slot = Letter {
            char: letter,
            lower: letter.to_lowercase().next().unwrap_or(letter),
            gap,
            merged: previous.and_then(|previous| merged(previous, letter, german)),
        };
        previous = Some(letter);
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

fn spatial(a: char, b: char, german: bool) -> usize {
    let (Some((x, y)), Some((other_x, other_y))) = (center(a, german), center(b, german)) else {
        return EDIT;
    };
    // A clipped quadratic penalty approximates a Gaussian negative log
    // likelihood. Keep horizontal neighbors at the original six points.
    let squared = (x - other_x).pow(2) + (y - other_y).pow(2);
    match squared {
        0..=20 => 6,
        21..=32 => 7,
        _ => EDIT,
    }
}

/// The lowercase letters that cost less than others in place of a letter.
struct Substitutes {
    char: char,
    lower: char,
    umlaut: Option<char>,
    neighbors: [Option<char>; 2],
}

impl Substitutes {
    fn of(letter: Letter, german: bool) -> Self {
        let Letter { char, lower, .. } = letter;
        let umlaut = match lower {
            'a' => Some('ä'),
            'o' => Some('ö'),
            'u' => Some('ü'),
            'ä' => Some('a'),
            'ö' => Some('o'),
            'ü' => Some('u'),
            _ => None,
        };
        let rows = if german {
            "qwertzuiopü asdfghjklöä yxcvbnm"
        } else {
            "qwertyuiop asdfghjkl zxcvbnm"
        };
        let neighbors = match rows.find(lower) {
            Some(index) if lower != ' ' => [
                rows[..index].chars().next_back(),
                rows[index + lower.len_utf8()..].chars().next(),
            ],
            _ => [None; 2],
        };
        Self {
            char,
            lower,
            umlaut: umlaut.filter(|_| german),
            neighbors: neighbors.map(|key| key.filter(|&key| key != ' ')),
        }
    }

    fn cost(&self, other: Letter, german: bool, geometry: bool) -> usize {
        if self.char == other.char {
            0
        } else if self.lower == other.lower {
            EDIT
        } else if self.umlaut == Some(other.lower) {
            4
        } else if geometry {
            spatial(self.lower, other.lower, german)
        } else if self.neighbors.contains(&Some(other.lower)) {
            6
        } else {
            EDIT
        }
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
    let german = matches!(locale, "de_DE" | "de_AT");
    let (mut stacks, mut heaps) = ([[Letter::default(); STACK]; 2], [Vec::new(), Vec::new()]);
    let ([stack_a, stack_b], [heap_a, heap_b]) = (&mut stacks, &mut heaps);
    let a = letters(typo, german, stack_a, heap_a);
    let b = letters(candidate, german, stack_b, heap_b);
    let width = b.len() + 1;
    let mut stack = [0; 3 * (STACK + 1)];
    let mut heap = Vec::new();
    let rows = stack.get_mut(..3 * width).unwrap_or_else(|| {
        heap.resize(3 * width, 0);
        &mut heap
    });
    let (mut prev, rows) = rows.split_at_mut(width);
    let (mut older, mut row) = rows.split_at_mut(width);
    for (j, y) in b.iter().enumerate() {
        prev[j + 1] = prev[j] + y.gap;
    }
    for (i, &x) in a.iter().enumerate() {
        let substitutes = Substitutes::of(x, german);
        row[0] = prev[0] + x.gap;
        for (j, &y) in b.iter().enumerate() {
            let mut best = (prev[j + 1] + x.gap)
                .min(row[j] + y.gap)
                .min(prev[j] + substitutes.cost(y, german, geometry));
            if i > 0 && j > 0 && x.char == b[j - 1].char && y.char == a[i - 1].char {
                best = best.min(older[j - 1] + 4);
            }
            if x.merged == Some(y.char) {
                best = best.min(older[j] + 3);
            }
            if y.merged == Some(x.char) {
                best = best.min(prev[j - 1] + 3);
            }
            row[j + 1] = best;
        }
        std::mem::swap(&mut older, &mut prev);
        std::mem::swap(&mut prev, &mut row);
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::{cost, weighted_cost};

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
