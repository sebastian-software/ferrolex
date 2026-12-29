//! Offline ranking experiment. Run from the workspace root with dictionary,
//! frequency and case paths. See docs/suggestions.md for the evaluation protocol.

#[path = "frequency_rank/affix.rs"]
mod affix;
#[path = "frequency_rank/error_model.rs"]
mod error_model;
#[path = "frequency_rank/multi.rs"]
mod multi;
#[path = "frequency_rank/search.rs"]
mod search;

use ferrolex_core::Completeness;
use ferrolex_hunspell::{
    AcceptedPiece, Explanation, HunspellDictionary, ImportOptions, import_with_options,
};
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

#[derive(Clone, Copy)]
enum Scoring<'a> {
    Frequency,
    Model(&'a str),
    Ranked(&'a str),
    Geometry(&'a str),
}

// A small prior for preserving word boundaries. Trust the discovery order
// most at the front. A late original suggestion should have the same chance
// as one added later by the index. Missing counts mean fewer than two
// observations in the corpus, so use a one-point discount for known words.
fn prior(typo: &str, word: &str, index: usize, seen: bool) -> usize {
    let initial = usize::from(typo.chars().next() != word.chars().next());
    let ending = usize::from(typo.chars().next_back() != word.chars().next_back());
    index.min(2) + 3 * initial + 2 * ending + usize::from(!seen)
}

fn rank(
    typo: &str,
    words: &mut [String],
    counts: &Counts,
    scoring: Scoring<'_>,
    original_len: usize,
) {
    let input: Vec<_> = typo.chars().collect();
    let mut scored: Vec<_> = words
        .iter()
        .enumerate()
        .map(|(index, word)| {
            let key = word.replace('’', "'").to_lowercase();
            let count = counts.get(&key);
            let frequency = count.copied().unwrap_or(1).ilog2().min(12) as usize;
            let edit_cost = match scoring {
                Scoring::Geometry(locale) => error_model::weighted_cost(locale, typo, word, true),
                Scoring::Frequency => distance(&input, &word.chars().collect::<Vec<_>>()) * 8,
                Scoring::Model(locale) | Scoring::Ranked(locale) => {
                    error_model::cost(locale, typo, word)
                }
            };
            // New roots have no discovery position. Give them the prior of
            // the third suggestion, independent of the original list length.
            let position = if index < original_len { index } else { 2 };
            let penalty = match scoring {
                Scoring::Ranked(_) | Scoring::Geometry(_) => {
                    prior(typo, word, position, count.is_some())
                }
                _ => position * 2,
            };
            let cost = edit_cost + penalty + 12 - frequency;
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

fn expand(
    index: &search::Index<'_>,
    dictionary: &ferrolex_hunspell::HunspellDictionary,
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

fn measure(
    locale: &str,
    mode: &str,
    setup: std::time::Duration,
    inputs: &[&str],
    run: impl Fn(&str),
) -> Result<()> {
    run(inputs[0]);
    let mut times = Vec::new();
    for word in inputs {
        let now = std::time::Instant::now();
        run(word);
        times.push(now.elapsed());
    }
    times.sort_unstable();
    let mean = times.iter().sum::<std::time::Duration>() / u32::try_from(times.len())?;
    println!(
        "{locale} {mode} setup {setup:.2?} mean {mean:.2?} median {:.2?} p95 {:.2?}",
        times[times.len() / 2],
        times[(times.len() * 95).div_ceil(100) - 1]
    );
    Ok(())
}

fn read_cases(datasets: &[String]) -> Result<Vec<(String, String, String)>> {
    let mut cases = Vec::new();
    for file in datasets {
        let content = fs::read_to_string(file)?;
        for row in content.lines().filter(|s| !s.starts_with('#')) {
            let fields: Vec<_> = row.split('\t').collect();
            let [locale, typo, target] = fields.as_slice() else {
                return Err("invalid case".into());
            };
            if !LOCALES.contains(locale) {
                return Err("unknown locale".into());
            }
            cases.push((locale.to_string(), typo.to_string(), target.to_string()));
        }
    }
    Ok(cases)
}

fn print_metrics(locale: &str, totals: [Metrics; 11]) {
    for (mode, m) in [
        "default",
        "frequency",
        "model",
        "search",
        "both",
        "forms",
        "ranked",
        "affix",
        "multi",
        "expanded",
        "geometry",
    ]
    .into_iter()
    .zip(totals)
    .filter(|(_, m)| m.cases > 0)
    {
        println!(
            "{locale} {mode} {} {} {} {} {} {}",
            m.cases, m.first, m.top_three, m.found, m.wins, m.losses
        );
    }
}

// Diagnose missing targets without printing corpus text or feeding the
// intended correction into candidate generation.
#[derive(Default)]
struct Breakdown {
    edits: [Metrics; 3],
    missing: [usize; 4],
}

impl Breakdown {
    fn record(
        &mut self,
        dictionary: &HunspellDictionary,
        typo: &str,
        target: &str,
        place: Option<usize>,
    ) {
        let edits = distance(
            &typo.chars().collect::<Vec<_>>(),
            &target.chars().collect::<Vec<_>>(),
        );
        self.edits[edits.clamp(1, 3) - 1].record(place, place);
        if place.is_none() {
            let category = match dictionary.explain(target) {
                Explanation::Accepted(parts) => match parts.as_slice() {
                    [AcceptedPiece::Compound(_)] => 2,
                    [AcceptedPiece::Word(d)] if d.affixes.is_empty() => 0,
                    [AcceptedPiece::Word(_)] => 1,
                    _ => 3,
                },
                _ => 3,
            };
            self.missing[category] += 1;
        }
    }

    fn report(&self, locale: &str) {
        for (label, m) in ["1", "2", "3+"].into_iter().zip(&self.edits) {
            eprintln!(
                "{locale} ranked edits={label} cases={} first={} top3={} found={}",
                m.cases, m.first, m.top_three, m.found
            );
        }
        let [roots, affixed, compounds, other] = self.missing;
        eprintln!(
            "{locale} missing roots={roots} affixed={affixed} compounds={compounds} other={other}"
        );
    }
}

struct Data<'a> {
    aff: &'a str,
    dic: &'a str,
    locale: &'a str,
    dictionary: &'a HunspellDictionary,
    counts: &'a Counts,
}
impl Data<'_> {
    fn benchmark(self, mode: &str, inputs: &[&str], started: std::time::Instant) -> Result<()> {
        let Self {
            aff,
            dic,
            locale,
            dictionary,
            counts,
        } = self;
        let index = match mode {
            "default" => None,
            "roots" | "forms" | "ranked" | "expanded" | "geometry" => {
                Some(search::Index::new(aff, dic)?)
            }
            _ => return Err("unknown benchmark mode".into()),
        };
        let extra = if matches!(mode, "expanded" | "geometry") {
            Some((
                affix::Affixes::new(aff, dic)?,
                multi::Multi::new(index.as_ref().ok_or("missing index")?, counts),
            ))
        } else {
            None
        };
        let setup = started.elapsed();
        let run = |typo: &str| {
            let mut words = dictionary.suggest_within(typo, None).words;
            if let Some(index) = &index {
                let original_len = words.len();
                expand(index, dictionary, typo, &mut words);
                if mode != "roots" {
                    index.add_forms(dictionary, locale, typo, &mut words);
                }
                if let Some((affixes, multi)) = &extra {
                    multi.add(index, dictionary, typo, &mut words);
                    affixes.add(dictionary, typo, &mut words);
                }
                let scoring = if mode == "geometry" {
                    Scoring::Geometry(locale)
                } else if matches!(mode, "ranked" | "expanded") {
                    Scoring::Ranked(locale)
                } else {
                    Scoring::Model(locale)
                };
                rank(typo, &mut words, counts, scoring, original_len);
            }
            std::hint::black_box(words);
        };
        measure(locale, mode, setup, inputs, run)
    }
}

fn merge_forms(words: &mut Vec<String>, forms: Vec<String>) {
    for word in forms {
        if !words.contains(&word) {
            words.push(word);
        }
    }
}

fn export_candidates(
    locale: &str,
    typo: &str,
    target: &str,
    words: &mut [String],
    counts: &Counts,
    original_len: usize,
) -> Result<()> {
    use std::fmt::Write;
    // Preserve cases with no suggestions, and keep the label out of selection.
    rank(typo, words, counts, Scoring::Ranked(locale), original_len);
    let mut row = format!("{locale}\t{typo}\t{target}");
    for word in words.iter().take(10) {
        let key = word.replace('’', "'").to_lowercase();
        let count = counts.get(&key).copied().unwrap_or(1);
        let cost = error_model::cost(locale, typo, word);
        write!(row, "\t{word}\t{count}\t{cost}")?;
    }
    println!("{row}");
    Ok(())
}

const LOCALES: [&str; 6] = ["en_US", "de_DE", "de_AT", "es_ES", "fr_FR", "it_IT"];

fn suggestions(dictionary: &HunspellDictionary, typo: &str, target: &str) -> Result<Vec<String>> {
    if dictionary.contains(typo) || !target.split_whitespace().all(|w| dictionary.contains(w)) {
        return Err(format!("invalid case: {typo} -> {target}").into());
    }
    let list = dictionary.suggest_within(typo, None);
    if list.completeness != Completeness::Complete {
        return Err("incomplete search".into());
    }
    Ok(list.words)
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [directory, tables, datasets @ ..] = args.as_slice() else {
        return Err("expected dictionary directory, frequency directory and TSV files".into());
    };
    if datasets.is_empty() {
        return Err("no evaluation cases".into());
    }
    let cases = read_cases(datasets)?;
    let export = env::var_os("FERROLEX_EXPORT_CANDIDATES").is_some();
    let benchmark = env::var("FERROLEX_BENCH_MODE").ok();
    if benchmark.is_none() && !export {
        println!("locale mode cases top1 top3 found wins_vs_frequency losses_vs_frequency");
    }
    evaluate_locales(directory, tables, &cases, export, benchmark.as_deref())
}

fn evaluate_locales(
    directory: &str,
    tables: &str,
    cases: &[(String, String, String)],
    export: bool,
    benchmark: Option<&str>,
) -> Result<()> {
    for locale in LOCALES {
        if !cases.iter().any(|(l, _, _)| l == locale) {
            continue;
        }
        let started = std::time::Instant::now();
        let counts = if benchmark == Some("default") {
            Counts::new()
        } else {
            load(Path::new(tables), &locale[..2])?
        };
        let path = Path::new(directory).join(locale);
        let aff = fs::read_to_string(path.with_extension("aff"))?;
        let dic = fs::read_to_string(path.with_extension("dic"))?;
        let dictionary =
            import_with_options(aff.as_bytes(), dic.as_bytes(), ImportOptions::default())?;
        let supports_index = matches!(locale, "en_US" | "de_DE" | "de_AT");
        if !supports_index && (export || benchmark.is_some_and(|m| m != "default")) {
            return Err(format!("no search index for {locale}").into());
        }
        if let Some(mode) = benchmark {
            let inputs: Vec<_> = cases
                .iter()
                .filter(|(l, _, _)| l == locale)
                .map(|(_, word, _)| word.as_str())
                .collect();
            Data {
                aff: &aff,
                dic: &dic,
                locale,
                dictionary: &dictionary,
                counts: &counts,
            }
            .benchmark(mode, &inputs, started)?;
            continue;
        }
        let index = supports_index
            .then(|| search::Index::new(&aff, &dic))
            .transpose()?;
        let models = if let Some(index) = &index {
            Some((
                index,
                affix::Affixes::new(&aff, &dic)?,
                multi::Multi::new(index, &counts),
            ))
        } else {
            None
        };
        let mut breakdown = env::var_os("FERROLEX_ERROR_BREAKDOWN")
            .filter(|_| supports_index)
            .map(|_| Breakdown::default());
        let mut totals: [Metrics; 11] = Default::default();
        for (_, typo, target) in cases.iter().filter(|(l, _, _)| l == locale) {
            let mut list = suggestions(&dictionary, typo, target)?;
            let place = |items: &[String]| items.iter().position(|w| w == target);
            let original_len = list.len();
            let evaluate = |words: &[String], model| {
                let mut ranked = words.to_vec();
                rank(typo, &mut ranked, &counts, model, original_len);
                place(&ranked)
            };
            let baseline = evaluate(&list, Scoring::Frequency);
            totals[0].record(place(&list), baseline);
            totals[1].record(baseline, baseline);
            let Some((index, affixes, multi)) = &models else {
                continue;
            };
            totals[2].record(evaluate(&list, Scoring::Model(locale)), baseline);
            expand(index, &dictionary, typo, &mut list);
            totals[3].record(evaluate(&list, Scoring::Frequency), baseline);
            totals[4].record(evaluate(&list, Scoring::Model(locale)), baseline);
            index.add_forms(&dictionary, locale, typo, &mut list);
            totals[5].record(evaluate(&list, Scoring::Model(locale)), baseline);
            let ranked = evaluate(&list, Scoring::Ranked(locale));
            totals[6].record(ranked, baseline);
            let mut inflected = list.clone();
            affixes.add(&dictionary, typo, &mut inflected);
            totals[7].record(evaluate(&inflected, Scoring::Ranked(locale)), baseline);
            multi.add(index, &dictionary, typo, &mut list);
            totals[8].record(evaluate(&list, Scoring::Ranked(locale)), baseline);
            merge_forms(&mut list, inflected);
            totals[9].record(evaluate(&list, Scoring::Ranked(locale)), baseline);
            totals[10].record(evaluate(&list, Scoring::Geometry(locale)), baseline);
            if export {
                export_candidates(locale, typo, target, &mut list, &counts, original_len)?;
            } else if let Some(stats) = &mut breakdown {
                stats.record(&dictionary, typo, target, ranked);
            }
        }
        if export {
            continue;
        }
        print_metrics(locale, totals);
        if let Some(stats) = breakdown {
            stats.report(locale);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn breakdown_distinguishes_missing_forms_from_ranking_misses() {
        let dictionary = ferrolex_hunspell::import(
            b"SET UTF-8\nCOMPOUNDFLAG C\nSFX S Y 1\nSFX S 0 s .\n",
            b"3\nplant/S\nsun/C\nflower/C\n",
        )
        .expect("fixture");
        let mut stats = Breakdown::default();
        stats.record(&dictionary, "palnt", "plant", Some(1));
        stats.record(&dictionary, "plnt", "plant", None);
        stats.record(&dictionary, "plnts", "plants", None);
        stats.record(&dictionary, "snflwer", "sunflower", None);
        assert_eq!(stats.missing, [1, 1, 1, 0]);
        assert_eq!(stats.edits[0].cases, 3);
        assert_eq!(stats.edits[0].top_three, 1);
        assert_eq!(stats.edits[1].cases, 1);
    }

    #[test]
    fn ranked_prior_limits_position_bias_and_prefers_preserved_boundaries() {
        assert_eq!(
            prior("café", "côte", 30, true),
            prior("café", "côte", 2, true)
        );
        assert!(prior("café", "côte", 0, true) > prior("café", "côté", 0, true));
        assert!(prior("äbc", "abc", 0, true) > prior("äbc", "ädc", 0, true));
        assert!(prior("cat", "cot", 0, false) > prior("cat", "cot", 0, true));
    }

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
        rank("cet", &mut items, &Counts::new(), Scoring::Frequency, 2);
        assert_eq!(items, ["cat", "cot"]);
        rank(
            "cet",
            &mut items,
            &Counts::from([("cot".into(), 16)]),
            Scoring::Frequency,
            2,
        );
        assert_eq!(items, ["cot", "cat"]);
    }
}
