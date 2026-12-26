//! Measures loading, checking, and suggesting with a generated dictionary.
//!
//! Set `FERROLEX_BENCH_DICTIONARY` to the path of a real dictionary without its
//! extension to load that one as well.

use std::fmt::Write as _;
use std::hint::black_box;
use std::path::Path;
use std::{env, fs};

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use ferrolex_hunspell::{HunspellDictionary, import};

const AFFIX: &str = "SET UTF-8
TRY esianrtolcdugmphbyfvkwzESIANRTOLCDUGMPHBYFVKWZ
KEY qwertyuiop|asdfghjkl|zxcvbnm
COMPOUNDFLAG C
COMPOUNDMIN 3
REP 2
REP f ph
REP ei ie
SFX S Y 3
SFX S y ies [^aeiou]y
SFX S 0 es [sxz]
SFX S 0 s [^sxyz]
SFX D Y 2
SFX D 0 ed [^ey]
SFX D 0 d e
PFX U Y 1
PFX U 0 un .
";

const ONSETS: [&str; 20] = [
    "b", "br", "c", "ch", "d", "dr", "f", "fl", "g", "gr", "h", "l", "m", "n", "p", "pl", "r", "s",
    "st", "t",
];
const VOWELS: [&str; 8] = ["a", "e", "i", "o", "u", "ea", "ie", "ou"];
const CODAS: [&str; 10] = ["b", "ck", "d", "ft", "l", "m", "n", "p", "rt", "y"];
const FLAGS: [&str; 5] = ["/SD", "/SDU", "/C", "/SC", ""];

/// Two-syllable words, spread evenly over the possible ones.
fn dictionary_source(entries: usize) -> String {
    let syllables: Vec<String> = ONSETS
        .iter()
        .flat_map(|onset| VOWELS.iter().map(move |vowel| (onset, vowel)))
        .flat_map(|(onset, vowel)| {
            CODAS
                .iter()
                .map(move |coda| format!("{onset}{vowel}{coda}"))
        })
        .collect();
    let mut source = format!("{entries}\n");
    for index in 0..entries {
        let word = index * 17;
        let first = &syllables[word / syllables.len() % syllables.len()];
        let second = &syllables[word % syllables.len()];
        let flags = FLAGS[index % FLAGS.len()];
        writeln!(source, "{first}{second}{flags}").expect("writing to a string cannot fail");
    }
    source
}

fn loading(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("load");
    group.sample_size(20);
    let source = dictionary_source(100_000);
    group.bench_function("generated-100000", |bench| {
        bench.iter(|| import(AFFIX.as_bytes(), source.as_bytes()).expect("the source is valid"));
    });
    if let Some(path) = env::var_os("FERROLEX_BENCH_DICTIONARY") {
        let read = |extension| {
            fs::read(Path::new(&path).with_extension(extension)).expect("the file is readable")
        };
        let (affix, words) = (read("aff"), read("dic"));
        group.bench_function("external", |bench| {
            bench.iter(|| import(&affix, &words).expect("the dictionary is valid"));
        });
    }
    group.finish();
}

fn checking(criterion: &mut Criterion, dictionary: &HunspellDictionary) {
    let mut group = criterion.benchmark_group("check");
    for (lane, word, is_correct) in [
        ("entry", "babbab", true),
        ("capitalized", "Babbab", true),
        ("affixed", "babbabs", true),
        ("compound", "babbolbabbeack", true),
        ("misspelled", "babbqab", false),
        ("misspelled-uppercase", "BABBQAB", false),
    ] {
        assert_eq!(dictionary.contains(word), is_correct, "{lane}");
        group.bench_with_input(BenchmarkId::from_parameter(lane), word, |bench, word| {
            bench.iter(|| dictionary.contains(black_box(word)));
        });
    }
    group.finish();
}

fn suggesting(criterion: &mut Criterion, dictionary: &HunspellDictionary) {
    let mut group = criterion.benchmark_group("suggest");
    group.sample_size(20);
    for (lane, word, expected) in [
        ("one-edit", "babbqab", Some("babbab")),
        ("no-suggestion", "qqqqqqqqqq", None),
    ] {
        let suggestions = dictionary.suggest_within(word, None).words;
        assert_eq!(suggestions.first().map(String::as_str), expected, "{lane}");
        group.bench_with_input(BenchmarkId::from_parameter(lane), word, |bench, word| {
            bench.iter(|| dictionary.suggest_within(black_box(word), None));
        });
    }
    group.finish();
}

fn benchmarks(criterion: &mut Criterion) {
    loading(criterion);
    let source = dictionary_source(100_000);
    let dictionary =
        import(AFFIX.as_bytes(), source.as_bytes()).expect("the generated source is valid");
    checking(criterion, &dictionary);
    suggesting(criterion, &dictionary);
}

criterion_group!(benches, benchmarks);
criterion_main!(benches);
