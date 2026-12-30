//! Grouped, context-free first choice for German and Italian bundles.
use super::common::{Matcher, distance};
use rustc_hash::FxHashMap;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

type Vector = [f64; 21];

fn fold(word: &str) -> impl Iterator<Item = char> {
    word.nfd().filter(|c| !is_combining_mark(*c))
}

/// The exact distance to a word. This is quick for up to three edits.
fn distance_to(typo: &Matcher<'_>, word: &str) -> usize {
    let edits = typo.bounded::<3>(word);
    if edits <= 3 {
        return edits;
    }
    let [typo, word]: [Vec<_>; 2] = [typo.letters().collect(), word.chars().collect()];
    distance(&typo, &word)
}

/// The misspelled word in lower case, prepared for comparisons with many others.
struct Typo<'a> {
    input: &'a [char],
    exact: Matcher<'a>,
    folded: Matcher<'a>,
    /// Whether folding changes the word.
    has_marks: bool,
    title: bool,
}

impl<'a> Typo<'a> {
    fn new(input: &'a [char], folded: &'a [char], title: bool) -> Self {
        Self {
            input,
            exact: Matcher::new(input),
            folded: Matcher::new(folded),
            has_marks: input != folded,
            title,
        }
    }
}

fn number(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn features(typo: &Typo<'_>, word: &str, position: usize, counts: &FxHashMap<&str, u64>) -> Vector {
    let &Typo { input, title, .. } = typo;
    let key = word.to_lowercase();
    let length = key.chars().count();
    let letters = input.iter().copied();
    let same = |(a, b): &(char, char)| a == b;
    let prefix = letters.clone().zip(key.chars()).take_while(same).count();
    let suffix = letters.rev().zip(key.chars().rev());
    let suffix = suffix.take_while(same).count();
    let edits = distance_to(&typo.exact, &key);
    // The first letter with a mark is À, so folding cannot change the letters before it.
    let folded = if typo.has_marks || key.chars().any(|c| c >= 'À') {
        distance_to(&typo.folded, &fold(&key).collect::<String>())
    } else {
        edits
    };
    let delta = input.len().abs_diff(length);
    let count = counts.get(key.as_str()).copied().unwrap_or_default();
    let frequency = (1.0 + f64::from(u32::try_from(count).unwrap_or(u32::MAX))).log2();
    [
        number(folded),
        f64::from(folded == 0),
        f64::from(word.starts_with(char::is_uppercase)),
        f64::from(title && word.starts_with(char::is_uppercase)),
        f64::from(word.chars().all(char::is_uppercase)),
        number(edits),
        number(edits) / number(input.len().max(length).max(1)),
        f64::from(edits == 1),
        number(delta),
        f64::from(delta == 0),
        number(prefix.min(4)),
        number(suffix.min(4)),
        f64::from(prefix > 0),
        f64::from(suffix > 0),
        f64::from(title == word.starts_with(char::is_uppercase)),
        f64::from(word.chars().all(char::is_alphabetic)),
        frequency,
        f64::from(count > 0),
        f64::from(position == 0),
        (1.0 + number(position)).log2(),
        f64::from(length > input.len()),
    ]
}

fn score(features: Vector, weights: Vector) -> f64 {
    features.iter().zip(weights).map(|(x, w)| x * w).sum()
}

// Fit on MERLIN v1.2 with bundle counts. See docs/native-choice.md.
const WEIGHTS: Vector = [
    -0.702_183_878_384_066_8,
    0.330_764_001_123_182_05,
    -0.241_867_123_996_674_37,
    -0.124_017_308_360_357,
    -0.016_733_683_099_533_513,
    -0.102_769_741_264_122_7,
    -0.314_715_153_495_635_1,
    0.204_406_631_755_832_87,
    -0.028_413_410_304_002_695,
    0.060_963_061_814_945_84,
    0.190_772_053_362_925_52,
    0.085_926_187_272_494_22,
    0.784_632_236_345_575_4,
    -0.403_716_423_554_326_35,
    0.008_361_522_035_626_076,
    2.027_425_069_447_888,
    0.167_396_396_876_018_12,
    1.035_962_951_711_061_8,
    0.647_499_736_956_925_2,
    -0.983_212_951_167_895_9,
    0.614_583_926_740_311_5,
];

pub(super) fn promote(typo: &str, words: &mut [String], counts: &FxHashMap<&str, u64>) {
    if words.len() < 2 {
        return;
    }
    let lower = typo.to_lowercase();
    let [input, folded]: [Vec<_>; 2] = [lower.chars().collect(), fold(&lower).collect()];
    let typo = Typo::new(&input, &folded, typo.starts_with(char::is_uppercase));
    let mut best = 0;
    let mut best_score = f64::NEG_INFINITY;
    for (i, w) in words.iter().take(24).enumerate() {
        if w.len() > 128 {
            if i == 0 {
                return;
            }
            continue;
        }
        let value = score(features(&typo, w, i, counts), WEIGHTS);
        if value > best_score {
            best_score = value;
            best = i;
        }
    }
    words[..=best].rotate_right(1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    #[test]
    fn promotes_one_form_and_preserves_the_rest() {
        let counts = FxHashMap::from_iter([("hund", 100_000)]);
        let mut words = ["Band", "Hund", "Hemd"].map(String::from);
        promote("Hnd", &mut words, &counts);
        assert_eq!(words, ["Hund", "Band", "Hemd"]);
        let mut short = ["Band".to_owned()];
        promote("Hnd", &mut short, &counts);
        assert_eq!(short, ["Band"]);
    }

    #[test]
    fn folding_keeps_all_letters_before_the_first_with_a_mark() {
        for c in '\0'..'À' {
            assert!(fold(&c.to_string()).eq([c]), "{c:?}");
        }
        assert!(fold("À").eq(['A']));
    }

    #[test]
    fn words_are_compared_with_and_without_marks() {
        let counts = FxHashMap::default();
        for (typo, word, edits, folded, prefix, suffix) in [
            ("hnd", "Hund", 1, 1, 1, 2),
            ("mude", "Müde", 1, 0, 1, 2),
            ("müde", "mude", 1, 0, 1, 2),
            ("müde", "Müde", 0, 0, 4, 4),
            ("perche", "perché", 1, 0, 4, 0),
            ("e\u{301}te", "Été", 3, 0, 0, 0),
            ("strase", "Straße", 1, 1, 4, 1),
            ("ab", "zufällig", 8, 7, 0, 0),
        ] {
            let [input, without_marks]: [Vec<_>; 2] =
                [typo.chars().collect(), fold(typo).collect()];
            let typo = Typo::new(&input, &without_marks, false);
            let values = features(&typo, word, 0, &counts);
            for (i, expected) in [(0, folded), (5, edits), (10, prefix), (11, suffix)] {
                let (value, expected) = (values[i], f64::from(expected));
                assert!((value - expected).abs() < 0.5, "{word}: {i} is {value}");
            }
        }
    }

    #[test]
    #[ignore = "requires local MERLIN bundle replays"]
    fn fit_choice() {
        let Some(root) = std::env::var_os("CHOICE_DATA").map(PathBuf::from) else {
            return;
        };
        let mut groups = Vec::new();
        for (locale, size) in [("de_DE", 984), ("it_IT", 1100)] {
            let table = fs::read_to_string(root.join(format!("{}.freq.tsv", &locale[..2])))
                .expect("counts");
            let counts = table
                .lines()
                .filter(|s| !s.starts_with('#'))
                .map(|line| {
                    let (key, n) = line.split_once('\t').expect("count");
                    (key, n.parse().expect("number"))
                })
                .collect();
            let rows = fs::read_to_string(root.join(format!("{locale}.train"))).expect("replay");
            assert_eq!(rows.lines().count(), size);
            for row in rows.lines() {
                let mut fields = row.split('\t');
                let typo = fields.next().expect("input");
                let target = fields.next().expect("target");
                let lower = typo.to_lowercase();
                let [input, folded]: [Vec<_>; 2] =
                    [lower.chars().collect(), fold(&lower).collect()];
                let typo = Typo::new(&input, &folded, typo.starts_with(char::is_uppercase));
                let candidates: Vec<_> = fields
                    .enumerate()
                    .map(|(i, w)| (features(&typo, w, i, &counts), w == target))
                    .collect();
                if candidates.len() > 1 && candidates.iter().any(|c| c.1) {
                    groups.push(candidates);
                }
            }
        }
        // Conditional log likelihood, one softmax per typo.
        let mut weights = [0.; 21];
        let mut squares = [1.; 21];
        for _ in 0..300 {
            let mut gradient = weights.map(|w| -w);
            for group in &groups {
                let total: f64 = group.iter().map(|(v, _)| score(*v, weights).exp()).sum();
                for (v, correct) in group {
                    let residual = f64::from(*correct) - score(*v, weights).exp() / total;
                    for (g, x) in gradient.iter_mut().zip(v) {
                        *g += residual * x;
                    }
                }
            }
            for ((w, s), g) in weights.iter_mut().zip(&mut squares).zip(gradient) {
                *s += g * g;
                *w += 0.3 * g / s.sqrt();
            }
        }
        println!("weights {weights:?}");
    }
}
