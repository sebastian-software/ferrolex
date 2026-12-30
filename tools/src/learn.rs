//! Conditional spelling models trained on exported shortlists.
pub mod catalog;
pub mod context;
use super::{Result, corpus::fold, fs, random::Stream};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Feature {
    Signal(usize),
    Edit(usize, String, String),
}
use Feature::*;
type Vector = Vec<(Feature, f64)>;
type Model = BTreeMap<Feature, f64>;

fn edits(a: &[char], b: &[char]) -> Vec<Feature> {
    let mut d = vec![(0..=b.len()).collect::<Vec<_>>()];
    for (i, &x) in a.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, &y) in b.iter().enumerate() {
            let mut cost = (row[j].min(d[i][j + 1]) + 1).min(d[i][j] + usize::from(x != y));
            if i > 0 && j > 0 && a[i - 1] == y && x == b[j - 1] {
                cost = cost.min(d[i - 1][j - 1] + 1);
            }
            row.push(cost);
        }
        d.push(row);
    }
    let (mut i, mut j) = (a.len(), b.len());
    let mut out = Vec::new();
    while i + j > 0 {
        if i > 0 && j > 0 && a[i - 1] == b[j - 1] {
            i -= 1;
            j -= 1;
            continue;
        }
        let (kind, x, y) = if i > 1
            && j > 1
            && a[i - 2] == b[j - 1]
            && a[i - 1] == b[j - 2]
            && d[i][j] == d[i - 2][j - 2] + 1
        {
            (6, 2, 2)
        } else if i > 0 && j > 0 && d[i][j] == d[i - 1][j - 1] + 1 {
            (7, 1, 1)
        } else if i > 0 && d[i][j] == d[i - 1][j] + 1 {
            (8, 1, 0)
        } else {
            (9, 0, 1)
        };
        out.push(Edit(
            kind,
            a[i - x..i].iter().collect(),
            b[j - y..j].iter().collect(),
        ));
        i -= x;
        j -= y;
    }
    out
}

fn features(typo: &str, word: &str, position: usize, count: f64, cost: f64) -> Vector {
    let mut v = vec![
        (Signal(0), 1. / (1. + position as f64)),
        (Signal(1), count.log2() / 8.),
        (Signal(2), cost / 8.),
        (
            Signal(3),
            f64::from(word.chars().next() != typo.chars().next()),
        ),
        (
            Signal(4),
            f64::from(word.chars().next_back() != typo.chars().next_back()),
        ),
        (Signal(5), f64::from(count == 1.)),
    ];
    let a: Vec<_> = word.to_lowercase().chars().collect();
    let b: Vec<_> = typo.to_lowercase().chars().collect();
    let mut vowels = 0.;
    for edit in edits(&a, &b) {
        let Edit(kind, ref x, ref y) = edit else {
            unreachable!()
        };
        if kind == 7 && "aeiouyäöü".contains(x) && "aeiouyäöü".contains(y) {
            vowels += 1.;
        }
        for key in [Signal(kind), edit] {
            if let Some((_, n)) = v.iter_mut().find(|(k, _)| *k == key) {
                *n += 1.;
            } else {
                v.push((key, 1.));
            }
        }
    }
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    v.extend([
        (Signal(10), prefix as f64 / b.len() as f64),
        (Signal(11), suffix as f64 / b.len() as f64),
        (Signal(12), vowels),
    ]);
    v
}

struct Candidate {
    count: f64,
    word: String,
    features: Vector,
    prior: f64,
    /// Only the first two letters are swapped.
    swapped: bool,
}
struct Case {
    locale: String,
    typo: String,
    target: String,
    correct: Option<usize>,
    group: u8,
    candidates: Vec<Candidate>,
}

fn read(path: &str) -> Result<Vec<Case>> {
    let mut cases = Vec::new();
    for row in fs::read_to_string(path)?.lines() {
        let fields: Vec<_> = row.split('\t').collect();
        let [locale, typo, target, items @ ..] = fields.as_slice() else {
            return Err("missing candidate fields".into());
        };
        if typo.is_empty() || !items.len().is_multiple_of(3) {
            return Err("invalid shortlist".into());
        }
        let input: Vec<_> = typo.to_lowercase().chars().collect();
        let mut singles = BTreeSet::new();
        if locale.starts_with("de_") {
            for i in 1..input.len() {
                if input[i] == input[i - 1] {
                    singles.insert(input[..i].iter().chain(&input[i + 1..]).collect::<String>());
                }
            }
        }
        let swapped = match input[..] {
            [a, b, ref rest @ ..] if a != b => Some([b, a].iter().chain(rest).collect::<String>()),
            _ => None,
        };
        let mut candidates = Vec::new();
        for (i, [word, count, cost]) in items.as_chunks::<3>().0.iter().enumerate() {
            let count: f64 = count.parse()?;
            if !count.is_finite() || count < 1. || word.is_empty() {
                return Err("invalid candidate".into());
            }
            candidates.push(Candidate {
                count,
                word: word.to_string(),
                features: features(typo, word, i, count, cost.parse::<i64>()? as f64),
                prior: if singles.contains(&word.to_lowercase()) {
                    1.5
                } else {
                    0.
                },
                swapped: swapped.as_ref() == Some(&word.to_lowercase()),
            });
        }
        let correct = candidates.iter().position(|c| c.word == *target);
        let group = Sha256::digest(fold(target))
            .iter()
            .fold(0u8, |a, n| (a + n % 5) % 5);
        cases.push(Case {
            locale: locale.to_string(),
            typo: typo.to_string(),
            target: target.to_string(),
            correct,
            group,
            candidates,
        });
    }
    Ok(cases)
}

fn active(key: &Feature, mode: usize) -> bool {
    match key {
        Signal(i) => *i < [6, 10, 13][mode],
        Edit(..) => mode > 0,
    }
}
fn scores(case: &Case, model: &Model, mode: usize, training: bool) -> Vec<f64> {
    case.candidates
        .iter()
        .take(if mode == 2 && !training { 24 } else { 10 })
        .map(|c| {
            // The rules that `LearnedRanker` adds to the learned weights.
            let rules = mode == 2 && !training;
            let mut score = 0.;
            for (k, v) in &c.features {
                let mut weight = model.get(k).copied().unwrap_or_default();
                match k {
                    Signal(3) if rules && c.swapped => weight = 0.,
                    Edit(8, letter, _) if rules && letter == " " => {
                        weight = weight.max(if c.count > 1. { 0. } else { -2.5 });
                    }
                    _ => {}
                }
                score += weight * v;
            }
            if rules { score + c.prior } else { score }
        })
        .collect()
}
fn train(rows: &[&Case], mode: usize) -> Model {
    let mut usable: Vec<_> = rows
        .iter()
        .filter(|c| c.correct.is_some_and(|i| i < 10) && c.candidates.len() > 1)
        .collect();
    let mut rng = Stream::seed(&[359]);
    let mut weights = Model::new();
    let mut squares = Model::new();
    for epoch in 1..=8 {
        for i in (1..usable.len()).rev() {
            usable.swap(i, rng.below(i + 1));
        }
        for c in &usable {
            let logits = scores(c, &weights, mode, true);
            let peak = logits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let mass: Vec<_> = logits.iter().map(|x| (x - peak).exp()).collect();
            let total = mass.iter().sum::<f64>();
            let mut gradient = Model::new();
            for (i, (candidate, m)) in c.candidates.iter().zip(mass).enumerate() {
                let residual = f64::from(c.correct == Some(i)) - m / total;
                for (key, v) in &candidate.features {
                    if !active(key, mode) {
                        continue;
                    }
                    if mode == 2 {
                        *gradient.entry(key.clone()).or_default() += residual * v;
                    } else {
                        *weights.entry(key.clone()).or_default() +=
                            0.1 / f64::from(epoch).sqrt() * residual * v;
                    }
                }
            }
            for (k, g) in gradient {
                let s = squares.entry(k.clone()).or_default();
                *s += g * g;
                *weights.entry(k).or_default() += 0.35 * g / (0.25 + *s).sqrt();
            }
        }
    }
    weights
}
fn fit(rows: &[&Case], mode: usize, extra: &[&Case]) -> Model {
    if mode != 2 {
        return train(rows, mode);
    }
    let targets: BTreeSet<_> = rows.iter().map(|c| fold(&c.target)).collect();
    let mut combined = rows.to_vec();
    combined.extend(
        extra
            .iter()
            .copied()
            .filter(|c| targets.contains(&fold(&c.target))),
    );
    let mut model = train(rows, 1);
    for (k, v) in train(&combined, 2) {
        *model.entry(k).or_default() += v;
    }
    for v in model.values_mut() {
        *v /= 2.;
    }
    model
}
fn decimal(v: f64) -> String {
    let repr = format!("{v:?}");
    if let Some((mantissa, exponent)) = repr.split_once('e') {
        format!("{mantissa}e{:+03}", exponent.parse::<i32>().unwrap())
    } else {
        repr
    }
}

fn export(path: &str, locale: &str, model: &Model, mode: usize) -> Result {
    let language = locale
        .get(..2)
        .filter(|s| s.bytes().all(|b| b.is_ascii_lowercase()))
        .ok_or("bad locale")?;
    let suffix = if mode == 2 { "-v2" } else { "" };
    let mut text = format!("ferrolex-errors-v{mode}\t{language}\n");
    let values: Vec<_> = (0..if mode == 2 { 13 } else { 10 })
        .map(|i| {
            model
                .get(&Signal(i))
                .map_or_else(|| "0".into(), |v| decimal(*v))
        })
        .collect();
    text += &values.join("\t");
    text += "\n";
    for kind in [9, 8, 7, 6] {
        for (k, v) in model {
            if let Edit(n, x, y) = k
                && *n == kind
            {
                text += &format!("{x}\t{y}\t{}\n", decimal(*v));
            }
        }
    }
    fs::create_dir_all(path)?;
    fs::write(
        Path::new(path).join(format!("{language}.errors{suffix}.tsv")),
        text,
    )?;
    Ok(())
}

pub fn run(input: &str, options: &[&str]) -> Result {
    let mut args = BTreeMap::new();
    if !options.len().is_multiple_of(2) {
        return Err("expected option and value".into());
    }
    for &[flag, value] in options.as_chunks::<2>().0 {
        if !matches!(
            flag,
            "--augment" | "--version" | "--export" | "--test" | "--reference"
        ) {
            return Err("unknown training option".into());
        }
        args.insert(flag, value);
    }
    let version = match args.get("--version").copied().unwrap_or("1") {
        "1" => 1,
        "2" => 2,
        _ => return Err("expected version 1 or 2".into()),
    };
    let training = read(input)?;
    let extra = args
        .get("--augment")
        .map(|p| read(p))
        .transpose()?
        .unwrap_or_default();
    let test = args.get("--test").map(|p| read(p)).transpose()?;
    if test.is_none() && args.contains_key("--reference") {
        return Err("--reference requires --test".into());
    }
    let cases = test.as_ref().unwrap_or(&training);
    let mut reference = vec![String::new(); cases.len()];
    let locales = |data: &[Case]| {
        let mut out = Vec::new();
        for c in data {
            if !out.contains(&c.locale) {
                out.push(c.locale.clone());
            }
        }
        out
    };
    if let Some(dir) = args.get("--export") {
        for locale in locales(&training) {
            if !matches!(locale.as_str(), "en_US" | "de_DE" | "it_IT" | "cs_CZ") {
                return Err("unsupported export locale".into());
            }
            let rows: Vec<_> = training.iter().filter(|c| c.locale == locale).collect();
            let more: Vec<_> = extra.iter().filter(|c| c.locale == locale).collect();
            export(dir, &locale, &fit(&rows, version, &more), version)?;
        }
    }
    println!("locale mode cases top1 top3 wins_vs_expanded losses_vs_expanded");
    for locale in locales(cases) {
        let language = if locale == "de_AT" && test.is_some() {
            "de_DE"
        } else {
            &locale
        };
        let more: Vec<_> = extra.iter().filter(|c| c.locale == language).collect();
        let held: Vec<_> = cases
            .iter()
            .enumerate()
            .filter(|(_, c)| c.locale == locale)
            .collect();
        let mut totals = [[0usize; 4]; 3];
        let first = held.iter().filter(|(_, c)| c.correct == Some(0)).count();
        let three = held
            .iter()
            .filter(|(_, c)| c.correct.is_some_and(|i| i < 3))
            .count();
        println!("{locale} expanded {} {first} {three} 0 0", held.len());
        for group in 0..if test.is_some() { 1 } else { 5 } {
            let rows: Vec<_> = training
                .iter()
                .filter(|c| c.locale == language && (test.is_some() || c.group != group))
                .collect();
            if test.is_some() {
                let seen: BTreeSet<_> = rows
                    .iter()
                    .chain(&more)
                    .flat_map(|c| [fold(&c.typo), fold(&c.target)])
                    .collect();
                if held
                    .iter()
                    .any(|(_, c)| seen.contains(&fold(&c.typo)) || seen.contains(&fold(&c.target)))
                {
                    return Err("training and test words overlap".into());
                }
            }
            for (mode, stats) in totals.iter_mut().enumerate() {
                let model = fit(&rows, mode, &more);
                for &(id, c) in &held {
                    if test.is_none() && c.group != group {
                        continue;
                    }
                    let values = scores(c, &model, mode, false);
                    let mut order: Vec<_> = (0..values.len()).collect();
                    order.sort_by(|&i, &j| values[j].total_cmp(&values[i]));
                    let hit = c.correct.is_some_and(|i| order.first() == Some(&i));
                    let top3 = c
                        .correct
                        .is_some_and(|i| order.iter().take(3).any(|&j| j == i));
                    for (n, result) in stats.iter_mut().zip([
                        hit,
                        top3,
                        hit && c.correct != Some(0),
                        !hit && c.correct == Some(0),
                    ]) {
                        *n += usize::from(result);
                    }
                    if mode == version && args.contains_key("--reference") {
                        order.extend(values.len()..c.candidates.len());
                        reference[id] = order
                            .iter()
                            .map(|&i| c.candidates[i].word.as_str())
                            .collect::<Vec<_>>()
                            .join("\t");
                    }
                }
            }
        }
        for (label, [a, b, c, d]) in ["signals", "errors", "errors-v2"].into_iter().zip(totals) {
            println!("{locale} {label} {} {a} {b} {c} {d}", held.len());
        }
    }
    if let Some(file) = args.get("--reference") {
        fs::write(
            file,
            reference.into_iter().map(|s| s + "\n").collect::<String>(),
        )?;
    }
    Ok(())
}

fn mutate(locale: &str, word: &str, second: bool) -> String {
    let rows = if locale == "en_US" {
        ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
    } else {
        ["qwertzuiopü", "asdfghjklöä", "yxcvbnm"]
    };
    let digest = Sha256::digest(format!("{locale}{word}"));
    let op = (digest[4] % 4) ^ if second { 2 } else { 0 };
    let seed = &digest[if second { 6 } else { 0 }..];
    let mut chars: Vec<_> = word.chars().collect();
    let i = u32::from_be_bytes(seed[..4].try_into().unwrap()) as usize % chars.len();
    match op {
        0 => {
            chars.remove(i);
        }
        1 => {
            let j = i.min(chars.len() - 2);
            chars.swap(j, j + 1);
        }
        _ => {
            let key = chars[i].to_lowercase().next().unwrap();
            for row in rows {
                let keys: Vec<_> = row.chars().collect();
                if let Some(j) = keys.iter().position(|&k| k == key) {
                    let other = keys[if j == 0 || (seed[5] % 2 == 1 && j + 1 < keys.len()) {
                        j + 1
                    } else {
                        j - 1
                    }];
                    let other = if chars[i].is_uppercase() {
                        other.to_uppercase().next().unwrap()
                    } else {
                        other
                    };
                    if op == 2 {
                        chars[i] = other;
                    } else {
                        chars.insert(i, other);
                    }
                    break;
                }
            }
        }
    }
    chars.into_iter().collect()
}

pub fn augment(path: &str) -> Result {
    let excluded = super::corpus::excluded_words()?;
    let mut seen = BTreeSet::new();
    let mut words = BTreeSet::new();
    let data = fs::read_to_string(path)?;
    for line in data.lines() {
        if line.starts_with('#') {
            println!("{line}");
            continue;
        }
        let mut fields = line.split('\t');
        let locale = fields.next().ok_or("missing locale")?;
        let typo = fields.next().ok_or("missing spelling")?;
        let target = fields.next().ok_or("missing target")?;
        seen.insert((locale, fold(typo)));
        words.insert((locale, target));
    }
    for (locale, target) in words {
        if target.chars().count() < 4 {
            continue;
        }
        for second in [false, true] {
            let x = mutate(locale, target, second);
            if x != target && !excluded.contains(&fold(&x)) && seen.insert((locale, fold(&x))) {
                println!("{locale}\t{x}\t{target}");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_length_changing_edit_per_target() {
        for word in ["text", "sample", "testing"] {
            assert_eq!(
                [false, true]
                    .into_iter()
                    .filter(|&second| mutate("en_US", word, second).len() == word.len())
                    .count(),
                1
            );
        }
    }
    #[test]
    fn alignment_direction() {
        for (word, typo, kind, a, b) in [
            ("hat", "ht", 8, "a", ""),
            ("hat", "hart", 9, "", "r"),
            ("tür", "tur", 7, "ü", "u"),
            ("hat", "hta", 6, "at", "ta"),
        ] {
            assert_eq!(
                edits(
                    &word.chars().collect::<Vec<_>>(),
                    &typo.chars().collect::<Vec<_>>()
                ),
                [Edit(kind, a.into(), b.into())]
            );
        }
    }
}

#[cfg(test)]
mod training_tests {
    use super::*;
    fn cases(text: &str) -> Vec<Case> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cases");
        fs::write(&path, text).unwrap();
        read(path.to_str().unwrap()).unwrap()
    }
    #[test]
    fn context_features_and_inference_prior() {
        let v = features("tur", "Tür", 0, 5., 4.);
        assert!(
            v.contains(&(Signal(10), 1. / 3.))
                && v.contains(&(Signal(11), 1. / 3.))
                && v.contains(&(Signal(12), 1.))
        );
        assert!(features("tur", "Tuch", 0, 5., 8.).contains(&(Signal(12), 0.)));
        for locale in ["en_US", "de_DE", "de_AT"] {
            let sample = cases(&format!("{locale}\ttüür\tTür\tTor\t5\t4\tTür\t5\t4"));
            let c = &sample[0];
            assert_eq!(
                scores(c, &Model::new(), 2, false),
                [0., if locale == "en_US" { 0. } else { 1.5 }]
            );
            assert_eq!(scores(c, &Model::new(), 2, true), [0., 0.]);
            assert_eq!(scores(c, &Model::new(), 1, false), [0., 0.]);
        }
    }
    #[test]
    fn swapped_first_letters_only_matter_for_inference() {
        let model = Model::from([(Signal(3), -2.)]);
        let sample = cases("de_DE\trfau\tFrau\tFrau\t5\t4\tFrauen\t5\t12\trauf\t5\t8");
        assert_eq!(scores(&sample[0], &model, 2, false), [0., -2., 0.]);
        assert_eq!(scores(&sample[0], &model, 2, true), [-2., -2., 0.]);
        assert_eq!(scores(&sample[0], &model, 1, false), [-2., -2., 0.]);
    }
    #[test]
    fn a_missing_space_costs_less_in_inference() {
        let space = Edit(8, " ".into(), String::new());
        let sample = cases("en_US\talot\ta lot\ta lot\t9\t8\tal ot\t1\t8\ta-lot\t9\t8");
        for (weight, expected) in [
            (-4., [0., -2.5, 0.]),
            (-1., [0., -1., 0.]),
            (1., [1., 1., 0.]),
        ] {
            let model = Model::from([(space.clone(), weight)]);
            assert_eq!(scores(&sample[0], &model, 2, false), expected);
            assert_eq!(scores(&sample[0], &model, 2, true), [weight, weight, 0.]);
            assert_eq!(scores(&sample[0], &model, 1, false), [weight, weight, 0.]);
        }
    }
    #[test]
    fn augmentation_uses_only_training_targets() {
        let examples = cases(
            "en_US\tcet\tcat\tcat\t5\t8\tcut\t5\t8\nen_US\tcet\tcot\tcot\t5\t8\tcut\t5\t8\nen_US\tcet\tCAT\tCAT\t5\t8\tcut\t5\t8",
        );
        let training = [&examples[0]];
        assert_eq!(fit(&training, 2, &[]), fit(&training, 2, &[&examples[1]]));
        assert_ne!(fit(&training, 2, &[]), fit(&training, 2, &[&examples[2]]));
    }
    #[test]
    fn wide_lists_and_missing_targets() {
        for mode in [1, 2] {
            let mut wide = cases(&format!("en_US\tcet\tcat{}", "\tcat\t5\t8".repeat(24)));
            let full = train(&[&wide[0]], mode);
            wide[0].candidates.truncate(10);
            assert_eq!(full, train(&[&wide[0]], mode));
        }
        let missing = cases("de_DE\tabc\tStraße\nde_DE\tab\tSTRASSE\tad\t5\t8");
        assert_eq!(missing[0].group, missing[1].group);
        assert!(train(&[&missing[0], &missing[1]], 1).is_empty());
    }
    #[test]
    fn learn_a_confusion_across_words() {
        let data = cases("de_DE\ttu\ttü\tto\t5\t8\ttü\t5\t8\nde_DE\tmu\tmü\tmo\t5\t8\tmü\t5\t8");
        let m = train(&[&data[0]], 1);
        assert!(m[&Edit(7, "ü".into(), "u".into())] > 0.);
        let logits = scores(&data[1], &m, 1, false);
        assert!(logits[1] > logits[0]);
    }
}
