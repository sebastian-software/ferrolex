//! Heuristic edit costs for the offline experiment. An ordinary edit costs
//! eight points. The discounts are hypotheses, not fitted probabilities.

const EDIT: usize = 8;

fn gap(chars: &[char], i: usize, german: bool) -> usize {
    if !german && matches!(chars[i], '\'' | '’') {
        3
    } else if i > 0 && chars[i - 1] == chars[i] {
        4
    } else {
        EDIT
    }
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

fn substitute(x: char, y: char, german: bool, geometry: bool) -> usize {
    if x == y {
        return 0;
    }
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let (a, b) = (lower(x), lower(y));
    if a == b {
        return EDIT;
    }
    let keyboard = if german {
        "qwertzuiopü asdfghjklöä yxcvbnm"
    } else {
        "qwertyuiop asdfghjkl zxcvbnm"
    };
    if german && matches!((a.min(b), a.max(b)), ('a', 'ä') | ('o', 'ö') | ('u', 'ü')) {
        return 4;
    }
    if geometry {
        return spatial(a, b, german);
    }
    if a != ' '
        && b != ' '
        && keyboard.find(a).is_some_and(|i| {
            keyboard[i + a.len_utf8()..].starts_with(b) || keyboard[..i].ends_with(b)
        })
    {
        return 6;
    }
    EDIT
}

// Match two input letters to one output letter or vice versa.
fn spelling(pair: &[char], single: char, german: bool) -> bool {
    if matches!((pair, single), (['p', 'h'], 'f') | (['P', 'h'], 'F')) {
        return true;
    }
    if !german {
        return false;
    }
    matches!(
        (pair, single),
        (['s', 's'], 'ß')
            | (['S', 'S'], 'ẞ')
            | (['a', 'e'], 'ä')
            | (['o', 'e'], 'ö')
            | (['u', 'e'], 'ü')
            | (['A', 'e' | 'E'], 'Ä')
            | (['O', 'e' | 'E'], 'Ö')
            | (['U', 'e' | 'E'], 'Ü')
    )
}

/// Weighted optimal string alignment with three rolling rows. Swaps and
/// spelling equivalents consume both letters together, without overlap.
pub(super) fn cost(locale: &str, typo: &str, candidate: &str) -> usize {
    weighted_cost(locale, typo, candidate, false)
}

pub(super) fn weighted_cost(locale: &str, typo: &str, candidate: &str, geometry: bool) -> usize {
    let german = matches!(locale, "de_DE" | "de_AT");
    let a: Vec<_> = typo.chars().collect();
    let b: Vec<_> = candidate.chars().collect();
    let mut prev = vec![0; b.len() + 1];
    for j in 0..b.len() {
        prev[j + 1] = prev[j] + gap(&b, j, german);
    }
    let mut older = prev.clone();
    let mut row = prev.clone();
    for (i, &x) in a.iter().enumerate() {
        let deletion = gap(&a, i, german);
        row[0] = prev[0] + deletion;
        for (j, &y) in b.iter().enumerate() {
            let mut best = (prev[j + 1] + deletion)
                .min(row[j] + gap(&b, j, german))
                .min(prev[j] + substitute(x, y, german, geometry));
            if i > 0 && j > 0 && x == b[j - 1] && y == a[i - 1] {
                best = best.min(older[j - 1] + 4);
            }
            if i > 0 && spelling(&a[i - 1..=i], y, german) {
                best = best.min(older[j] + 3);
            }
            if j > 0 && spelling(&b[j - 1..=j], x, german) {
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
        ] {
            assert_eq!(cost(locale, a, b), expected, "{locale}: {a} -> {b}");
            assert_eq!(cost(locale, b, a), expected, "{locale}: {b} -> {a}");
        }
    }
}
