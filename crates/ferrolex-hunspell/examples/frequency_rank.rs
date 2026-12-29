//! Offline ranking experiment. Run from the workspace root with dictionary,
//! frequency and case paths. See docs/suggestions.md for the evaluation protocol.

#[path = "frequency_rank/error_model.rs"]
mod error_model;
#[path = "frequency_rank/search.rs"]
mod search;

use ferrolex_core::Completeness;
use ferrolex_hunspell::{ImportOptions, import_with_options};
use std::collections::HashMap;
use std::error::Error;
use std::path::Path;
use std::{env, fs};

type Counts = HashMap<String, u64>;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn load(path: &Path, language: &str) -> Result<Counts> {
    let data = fs::read_to_string(path.join(format!("{language}.freq.tsv")))?;
    let mut lines = data.lines();
    if lines.next() != Some(format!("# ferrolex-frequency-v1 {language}").as_str()) {
        return Err("wrong frequency format or language".into());
    }
    let mut counts = Counts::new();
    for row in lines.filter(|line| !line.starts_with('#')) {
        let (word, count) = row.split_once('\t').ok_or("missing count")?;
        let n = count.parse()?;
        if word.is_empty() || n < 2 || counts.insert(word.to_owned(), n).is_some() {
            return Err("invalid or duplicate frequency row".into());
        }
    }
    if counts.is_empty() {
        return Err("empty frequency table".into());
    }
    Ok(counts)
}

// Optimal string alignment distance. One adjacent swap costs one edit.
fn distance(a: &[char], b: &[char]) -> usize {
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

fn rank(
    typo: &str,
    words: &mut [String],
    counts: &Counts,
    locale: Option<&str>,
    original_len: usize,
) {
    let input: Vec<_> = typo.chars().collect();
    let mut scored: Vec<_> = words
        .iter()
        .enumerate()
        .map(|(index, word)| {
            let key = word.replace('’', "'").to_lowercase();
            let frequency = counts.get(&key).copied().unwrap_or(1).ilog2().min(12) as usize;
            let edit_cost = locale.map_or_else(
                || distance(&input, &word.chars().collect::<Vec<_>>()) * 8,
                |locale| error_model::cost(locale, typo, word),
            );
            // A fourfold frequency advantage offsets one position. Cap the
            // influence of very common words and retain discovery order on ties.
            // New roots have no discovery position. Give them the prior of
            // the third suggestion, independent of the original list length.
            let position = if index < original_len { index } else { 2 };
            let cost = edit_cost + position * 2 + 12 - frequency;
            (cost, index)
        })
        .collect();
    scored.sort_unstable();
    let original = words.to_vec();
    for (word, (_, index)) in words.iter_mut().zip(scored) {
        word.clone_from(&original[index]);
    }
}

#[derive(Default)]
struct Metrics {
    cases: usize,
    first: usize,
    top_three: usize,
    found: usize,
    wins: usize,
    losses: usize,
}

impl Metrics {
    fn record(&mut self, place: Option<usize>, baseline: Option<usize>) {
        self.cases += 1;
        self.first += usize::from(place == Some(0));
        self.top_three += usize::from(place.is_some_and(|p| p < 3));
        self.found += usize::from(place.is_some());
        self.wins += usize::from(place == Some(0) && baseline != Some(0));
        self.losses += usize::from(place != Some(0) && baseline == Some(0));
    }
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [directory, tables, datasets @ ..] = args.as_slice() else {
        return Err("expected dictionary directory, frequency directory and TSV files".into());
    };
    if datasets.is_empty() {
        return Err("no evaluation cases".into());
    }
    let mut cases = Vec::new();
    for file in datasets {
        let content = fs::read_to_string(file)?;
        for row in content.lines().filter(|s| !s.starts_with('#')) {
            let fields: Vec<_> = row.split('\t').collect();
            let [locale, typo, target] = fields.as_slice() else {
                return Err("invalid case".into());
            };
            if !matches!(*locale, "de_DE" | "de_AT" | "en_US") {
                return Err("unknown locale".into());
            }
            cases.push((locale.to_string(), typo.to_string(), target.to_string()));
        }
    }
    println!("locale mode cases top1 top3 found wins_vs_frequency losses_vs_frequency");
    for locale in ["en_US", "de_DE", "de_AT"] {
        let counts = load(Path::new(tables), &locale[..2])?;
        let path = Path::new(directory).join(locale);
        let aff = fs::read_to_string(path.with_extension("aff"))?;
        let dic = fs::read_to_string(path.with_extension("dic"))?;
        let dictionary =
            import_with_options(aff.as_bytes(), dic.as_bytes(), ImportOptions::default())?;
        let index = search::Index::new(&aff, &dic)?;
        let mut totals: [Metrics; 5] = Default::default();
        for (_, typo, target) in cases.iter().filter(|(l, _, _)| l == locale) {
            if dictionary.contains(typo)
                || !target.split_whitespace().all(|w| dictionary.contains(w))
            {
                return Err(format!("invalid case: {typo} -> {target}").into());
            }
            let mut list = dictionary.suggest_within(typo, None);
            if list.completeness != Completeness::Complete {
                return Err("incomplete search".into());
            }
            let place = |items: &[String]| items.iter().position(|w| w == target);
            let original_len = list.words.len();
            let evaluate = |words: &[String], model| {
                let mut ranked = words.to_vec();
                rank(typo, &mut ranked, &counts, model, original_len);
                place(&ranked)
            };
            let baseline = evaluate(&list.words, None);
            totals[0].record(place(&list.words), baseline);
            totals[1].record(baseline, baseline);
            totals[2].record(evaluate(&list.words, Some(locale)), baseline);
            for word in index.nearby(typo) {
                if !list.words[..original_len].iter().any(|w| w == word)
                    && dictionary.contains(word)
                {
                    list.words.push(word.to_owned());
                }
            }
            totals[3].record(evaluate(&list.words, None), baseline);
            totals[4].record(evaluate(&list.words, Some(locale)), baseline);
        }
        for (mode, m) in ["default", "frequency", "model", "search", "both"]
            .into_iter()
            .zip(totals)
        {
            println!(
                "{locale} {mode} {} {} {} {} {} {}",
                m.cases, m.first, m.top_three, m.found, m.wins, m.losses
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_swaps_and_missing_letters() {
        for (a, b, n) in [
            ("äb", "bä", 1),
            ("abc", "ac", 1),
            ("", "xy", 2),
            ("abc", "abc", 0),
        ] {
            assert_eq!(
                distance(
                    &a.chars().collect::<Vec<_>>(),
                    &b.chars().collect::<Vec<_>>()
                ),
                n
            );
        }
    }
    #[test]
    fn frequency_can_break_a_tie_without_adding_words() {
        let mut items = ["cat".to_string(), "cot".to_string()];
        rank("cet", &mut items, &Counts::new(), None, 2);
        assert_eq!(items, ["cat", "cot"]);
        rank(
            "cet",
            &mut items,
            &Counts::from([("cot".into(), 16)]),
            None,
            2,
        );
        assert_eq!(items, ["cot", "cat"]);
    }
}
