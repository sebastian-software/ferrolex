//! Offline ranking experiment. Run from the workspace root with dictionary,
//! frequency and case paths. See docs/suggestions.md for the evaluation protocol.

#[path = "../src/ranking/affix.rs"]
mod affix;
#[path = "../src/ranking/beginnings.rs"]
mod beginnings;
#[path = "../src/ranking/common.rs"]
mod common;
#[path = "../src/ranking/expansion.rs"]
mod expansion;
use common::{Matcher, distance, prior};
use expansion::Expansion;
use ferrolex_hunspell as engine;
#[path = "../src/ranking/multi.rs"]
mod multi;
#[path = "../src/ranking/search.rs"]
mod search;

use ferrolex_core::Completeness;
use ferrolex_hunspell::{
    AcceptedPiece, AppliedAffix, Explanation, HunspellDictionary, ImportOptions,
    import_with_options,
};
use ferrolex_suggest::error_model;
use std::collections::HashMap;
use std::error::Error;
use std::ops::Range;
use std::path::Path;
use std::{env, fs};

type Counts = HashMap<String, u64>;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

// Keep the offline evaluator exhaustive as a reference for the quick checks.
struct EditChecker;

impl EditChecker {
    fn new(_: &HunspellDictionary, _: &[char], _: &str) -> Self {
        Self
    }

    #[expect(clippy::unused_self, reason = "the engine needs it")]
    fn around(&self, _: &[char], run: impl FnOnce(&dyn Fn(&[char], Range<usize>) -> bool)) {
        run(&|_, _| true);
    }
}

struct Condition;

impl Condition {
    fn new(_: bool, _: &str, _: &str) -> Self {
        Self
    }

    #[expect(clippy::unused_self, reason = "the engine needs it")]
    fn accepts(&self, _: &[char]) -> bool {
        true
    }
}

fn batch_checker(dictionary: &HunspellDictionary) -> impl FnMut(&[char]) -> bool {
    |word| dictionary.contains(&word.iter().collect::<String>())
}

struct Root {
    word: Vec<char>,
    affixes: Vec<AppliedAffix>,
}

struct Part {
    root: Root,
}

struct Derivations<'a> {
    dictionary: &'a HunspellDictionary,
    parts: Vec<Part>,
}

fn derivations(dictionary: &HunspellDictionary) -> Derivations<'_> {
    Derivations {
        dictionary,
        parts: Vec::new(),
    }
}

impl Derivations<'_> {
    fn is_form(&mut self, word: &str, mut accepts: impl FnMut(&[char]) -> bool) -> bool {
        matches!(
            self.parts(word),
            [part] if !part.root.affixes.is_empty() && accepts(&part.root.word)
        )
    }

    fn parts(&mut self, word: &str) -> &[Part] {
        let pieces = match self.dictionary.explain(word) {
            Explanation::Accepted(pieces) => pieces,
            _ => Vec::new(),
        };
        let parts = match <[AcceptedPiece; 1]>::try_from(pieces) {
            Ok([AcceptedPiece::Word(part)]) => vec![part],
            Ok([AcceptedPiece::Compound(parts)]) => parts,
            _ => Vec::new(),
        };
        let roots = parts.into_iter().map(|part| Root {
            word: part.stem.chars().collect(),
            affixes: part.affixes,
        });
        self.parts = roots.map(|root| Part { root }).collect();
        &self.parts
    }
}

/// Indexes the roots, and for the wider search also their forms and the corpus words.
fn load_index<'a>(
    dictionary: &HunspellDictionary,
    aff: &'a str,
    dic: &'a str,
    counts: &'a Counts,
    is_wide: bool,
) -> Result<Expansion<'a>> {
    let roots = search::Index::new(aff, dic, |roots| {
        let words = roots.iter().map(|(_, word)| dictionary.contains(word));
        words.collect()
    })?;
    let (forms, multiple) = if is_wide {
        let corpus = counts.keys().map(String::as_str);
        let forms = affix::Affixes::new(aff, dic)?;
        (forms, multi::Multi::new(&roots.0, corpus))
    } else {
        let forms = affix::Affixes::new("", "")?;
        let no_roots = search::Index::default();
        (forms, multi::Multi::new(&no_roots, std::iter::empty()))
    };
    Expansion::new(roots, forms, multiple)
}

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

#[derive(Clone, Copy)]
enum Scoring<'a> {
    Frequency,
    Model(&'a str),
    Ranked(&'a str),
    Geometry(&'a str),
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
    top_ten: usize,
    found: usize,
    wins: usize,
    losses: usize,
}

impl Metrics {
    fn record(&mut self, place: Option<usize>, baseline: Option<usize>) {
        self.cases += 1;
        self.first += usize::from(place == Some(0));
        self.top_three += usize::from(place.is_some_and(|p| p < 3));
        self.top_ten += usize::from(place.is_some_and(|p| p < 10));
        self.found += usize::from(place.is_some());
        self.wins += usize::from(place == Some(0) && baseline != Some(0));
        self.losses += usize::from(place != Some(0) && baseline == Some(0));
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
            if !valid_locale(locale) {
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
            "{locale} {mode} {} {} {} {} {} {} {}",
            m.cases, m.first, m.top_three, m.top_ten, m.found, m.wins, m.losses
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
        let is_wide = matches!(mode, "expanded" | "geometry");
        let index = match mode {
            "default" => None,
            "roots" | "forms" | "ranked" | "expanded" | "geometry" => {
                Some(load_index(dictionary, aff, dic, counts, is_wide)?)
            }
            _ => return Err("unknown benchmark mode".into()),
        };
        let setup = started.elapsed();
        let run = |typo: &str| {
            let mut words = dictionary.suggest_within(typo, None).words;
            if let Some(index) = &index {
                let original_len = words.len();
                let input: Vec<_> = typo.chars().collect();
                let (roots, forms) = index.near(&Matcher::new(&input));
                Expansion::add_roots(roots, &mut words);
                let roots = original_len..words.len();
                if mode != "roots" {
                    index.roots.add_forms(dictionary, locale, typo, &mut words);
                }
                if is_wide {
                    let multiple = &index.multiple;
                    multiple.add(&index.roots, dictionary, typo, &mut words);
                    index.add_forms(dictionary, forms, roots, &mut words);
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
    if indexed(locale) {
        rank(typo, words, counts, Scoring::Ranked(locale), original_len);
    }
    let mut row = format!("{locale}\t{typo}\t{target}");
    let limit = if env::var_os("FERROLEX_WIDE_EXPORT").is_some() {
        24
    } else {
        10
    };
    for word in words.iter().take(limit) {
        let key = word.replace('’', "'").to_lowercase();
        let count = counts.get(&key).copied().unwrap_or(1);
        let cost = error_model::cost(locale, typo, word);
        write!(row, "\t{word}\t{count}\t{cost}")?;
    }
    println!("{row}");
    Ok(())
}

fn indexed(locale: &str) -> bool {
    matches!(locale, "en_US" | "de_DE" | "de_AT")
}

fn valid_locale(locale: &str) -> bool {
    let bytes = locale.as_bytes();
    (bytes.len() == 2
        || (bytes.len() == 5 && bytes[2] == b'_' && bytes[3..].iter().all(u8::is_ascii_uppercase)))
        && bytes[..2].iter().all(u8::is_ascii_lowercase)
}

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
        println!("locale mode cases top1 top3 top10 found wins_vs_frequency losses_vs_frequency");
    }
    evaluate_locales(directory, tables, &cases, export, benchmark.as_deref())
}

fn distinct_locales(cases: &[(String, String, String)]) -> Vec<&str> {
    let mut locales = Vec::new();
    for (locale, _, _) in cases {
        if !locales.contains(&locale.as_str()) {
            locales.push(locale.as_str());
        }
    }
    locales
}

fn load_dictionary(directory: &str, locale: &str) -> Result<(HunspellDictionary, String, String)> {
    let path = Path::new(directory).join(locale);
    let aff_bytes = fs::read(path.with_extension("aff"))?;
    let dic_bytes = fs::read(path.with_extension("dic"))?;
    let options = if locale == "bn_BD" {
        ImportOptions::tolerant()
    } else {
        ImportOptions::default()
    };
    let dictionary = import_with_options(&aff_bytes, &dic_bytes, options)?;
    let supports_index = indexed(locale);
    // Only the experimental index needs UTF-8. Import the original bytes
    // above so Hungarian and other legacy encodings keep working.
    let (aff, dic) = if supports_index {
        (String::from_utf8(aff_bytes)?, String::from_utf8(dic_bytes)?)
    } else {
        (String::new(), String::new())
    };
    Ok((dictionary, aff, dic))
}

fn skip_sample(dictionary: &HunspellDictionary, typo: &str, target: &str) -> bool {
    let filter = env::var_os("FERROLEX_FILTER_SAMPLES").is_some();
    (filter && !dictionary.contains(target))
        || ((filter || env::var_os("FERROLEX_AUGMENT").is_some()) && dictionary.contains(typo))
}

fn evaluate_locales(
    directory: &str,
    tables: &str,
    cases: &[(String, String, String)],
    export: bool,
    benchmark: Option<&str>,
) -> Result<()> {
    for locale in distinct_locales(cases) {
        let started = std::time::Instant::now();
        let counts = if benchmark == Some("default") {
            Counts::new()
        } else {
            load(Path::new(tables), &locale[..2])?
        };
        let (dictionary, aff, dic) = load_dictionary(directory, locale)?;
        let supports_index = indexed(locale);
        if !supports_index && benchmark.is_some_and(|m| m != "default") {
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
            .then(|| load_index(&dictionary, &aff, &dic, &counts, true))
            .transpose()?;
        let mut breakdown = env::var_os("FERROLEX_ERROR_BREAKDOWN")
            .filter(|_| supports_index)
            .map(|_| Breakdown::default());
        let mut totals: [Metrics; 11] = Default::default();
        for (_, typo, target) in cases.iter().filter(|(l, _, _)| l == locale) {
            if export && skip_sample(&dictionary, typo, target) {
                continue;
            }
            let mut list = suggestions(&dictionary, typo, target)?;
            let place = |items: &[String]| items.iter().position(|w| w == target);
            let original_len = list.len();
            if export && !supports_index {
                export_candidates(locale, typo, target, &mut list, &counts, original_len)?;
                continue;
            }
            let evaluate = |words: &[String], model| {
                let mut ranked = words.to_vec();
                rank(typo, &mut ranked, &counts, model, original_len);
                place(&ranked)
            };
            let baseline = evaluate(&list, Scoring::Frequency);
            totals[0].record(place(&list), baseline);
            totals[1].record(baseline, baseline);
            let Some(index) = &index else {
                continue;
            };
            totals[2].record(evaluate(&list, Scoring::Model(locale)), baseline);
            let input: Vec<_> = typo.chars().collect();
            let (roots, forms) = index.near(&Matcher::new(&input));
            Expansion::add_roots(roots, &mut list);
            let roots = original_len..list.len();
            totals[3].record(evaluate(&list, Scoring::Frequency), baseline);
            totals[4].record(evaluate(&list, Scoring::Model(locale)), baseline);
            index.roots.add_forms(&dictionary, locale, typo, &mut list);
            totals[5].record(evaluate(&list, Scoring::Model(locale)), baseline);
            let ranked = evaluate(&list, Scoring::Ranked(locale));
            totals[6].record(ranked, baseline);
            let mut inflected = list.clone();
            index.add_forms(&dictionary, forms, roots, &mut inflected);
            totals[7].record(evaluate(&inflected, Scoring::Ranked(locale)), baseline);
            let multiple = &index.multiple;
            multiple.add(&index.roots, &dictionary, typo, &mut list);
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
    fn locale_names_are_safe_file_stems() {
        for name in ["ar", "it_IT", "cs_CZ", "bn_BD"] {
            assert!(valid_locale(name));
        }
        for name in ["", "a", "../it", "it/IT", "ä", "xx_..", "de_de"] {
            assert!(!valid_locale(name));
        }
    }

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
