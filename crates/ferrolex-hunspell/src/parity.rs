//! Comparison with Lucene.
//!
//! `reference/lucene/run.sh` lets Lucene write down what it does. These tests compare
//! ferrolex with it. They are ignored by default, because they need the directory with
//! the results in `FERROLEX_LUCENE_PARITY`.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::affix_condition::{AffixCondition, AffixKind};
use crate::decoding::Charset;
use crate::loading::{ImportOptions, load};
use crate::ngram_fragment_checker::NGramFragmentChecker;
use crate::parallel::in_parallel;
use crate::word_form_generator::{DictionaryEntry, WordFormGenerator};
use crate::{HunspellDictionary, import_with_options, to_chars};

/// Separates the elements of a list within a column.
const SEPARATOR: &str = "\u{1f}";

fn results_directory() -> PathBuf {
    std::env::var_os("FERROLEX_LUCENE_PARITY")
        .map(PathBuf::from)
        .expect("FERROLEX_LUCENE_PARITY is the output of reference/lucene/run.sh")
}

fn read_lines(path: &Path) -> Vec<Vec<String>> {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("{} is readable: {error}", path.display()));
    text.split_terminator('\n')
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
}

fn list(column: &str) -> Vec<&str> {
    column
        .split(SEPARATOR)
        .filter(|element| !element.is_empty())
        .collect()
}

/// The differences found in one file.
struct Report {
    /// Where the dictionary comes from.
    set: String,
    name: String,
    /// What is compared.
    kind: &'static str,
    compared: usize,
    skipped: usize,
    differences: Vec<String>,
}

impl Report {
    fn new(set: &str, name: &str, kind: &'static str) -> Self {
        Self {
            set: set.to_owned(),
            name: name.to_owned(),
            kind,
            compared: 0,
            skipped: 0,
            differences: Vec::new(),
        }
    }

    fn compare(&mut self, subject: &str, expected: &str, actual: &str) {
        self.compared += 1;
        if expected != actual {
            let readable = |text: &str| text.replace(SEPARATOR, " | ");
            self.differences.push(format!(
                "{}: expected {:?}, got {:?}",
                readable(subject),
                readable(expected),
                readable(actual)
            ));
        }
    }
}

/// Prints all reports and fails if there are differences.
fn finish(reports: &[Report]) {
    let mut summary = String::new();
    let mut total = 0;
    for report in reports {
        total += report.differences.len();
        if report.differences.is_empty() && report.skipped == 0 {
            continue;
        }
        writeln!(
            summary,
            "{} {}: {} compared, {} skipped, {} differences",
            report.name,
            report.kind,
            report.compared,
            report.skipped,
            report.differences.len()
        )
        .expect("writing to a string works");
        for difference in report.differences.iter().take(8) {
            writeln!(summary, "    {difference}").expect("writing to a string works");
        }
    }
    let compared: usize = reports.iter().map(|report| report.compared).sum();
    println!("{summary}{compared} results compared, {total} differences");
    assert_ne!(compared, 0, "there are no results to compare with");
    assert_eq!(total, 0, "ferrolex differs from Lucene");
}

#[test]
#[ignore = "needs the results of Lucene, see docs/compatibility-testing.md"]
fn decodes_utf8_like_java() {
    let directory = results_directory();
    let mut report = Report::new("primitives", "utf8", "decoding");
    for line in read_lines(&directory.join("primitives/utf8.tsv")) {
        let bytes = unhex(&line[0]);
        let decoded = Charset::Utf8.decode(&bytes).expect("UTF-8 has no errors");
        let expected = String::from_utf8(unhex(&line[1])).expect("Java writes UTF-8");
        report.compare(&line[0], &expected, &decoded);
    }
    finish(&[report]);
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|start| u8::from_str_radix(&text[start..start + 2], 16).expect("two digits"))
        .collect()
}

#[test]
#[ignore = "needs the results of Lucene, see docs/compatibility-testing.md"]
fn matches_conditions_like_lucene() {
    let directory = results_directory();
    let mut report = Report::new("primitives", "affix", "conditions");
    for line in read_lines(&directory.join("primitives/conditions.tsv")) {
        let kind = match line[0].as_str() {
            "P" => AffixKind::Prefix,
            _ => AffixKind::Suffix,
        };
        let subject = line[..3].join(" ");
        let compiled = AffixCondition::compile(kind, &line[1], &line[2]);
        let status = if compiled.is_ok() { "ok" } else { "error" };
        report.compare(&subject, &line[3], status);
        if let (Ok(condition), "ok") = (compiled, line[3].as_str()) {
            for case in line[4..].chunks(2) {
                let accepted = condition.accepts_stem(&to_chars(&case[0]), None).unwrap();
                let actual = u8::from(accepted).to_string();
                report.compare(&format!("{subject} on {:?}", case[0]), &case[1], &actual);
            }
        }
    }
    finish(&[report]);
}

#[test]
#[ignore = "needs the results of Lucene, see docs/compatibility-testing.md"]
fn behaves_like_lucene_on_dictionaries() {
    let directory = results_directory();
    let only = std::env::var("FERROLEX_LUCENE_PARITY_ONLY").ok();
    let mut reports = Vec::new();
    for set in entries(&directory) {
        let dictionaries = set.join("dictionaries");
        if !dictionaries.is_dir() {
            continue;
        }
        // Starting with the dictionaries shows if Lucene has left one out.
        let names = dictionary_names(&dictionaries);
        assert!(!names.is_empty(), "{} has no dictionaries", set.display());
        for name in names {
            if only.as_ref().is_none_or(|only| *only == name) {
                let results = set.join("expected").join(&name);
                reports.extend(compare_dictionary(
                    &file_name(&set),
                    &dictionaries.join(name),
                    &results,
                ));
            }
        }
    }
    finish(&reports);
    if only.is_none() {
        check_coverage(&reports);
    }
}

/// Fails if less was compared than usual. Otherwise it would look like a success if
/// Lucene wrote nothing down or gave up on most words.
fn check_coverage(reports: &[Report]) {
    let sets: BTreeSet<_> = reports.iter().map(|report| report.set.as_str()).collect();
    let count = |set: Option<&str>, kind| {
        reports
            .iter()
            .filter(|report| report.kind == kind && set.is_none_or(|set| report.set == set))
            .fold((0, 0), |(compared, skipped), report| {
                (compared + report.compared, skipped + report.skipped)
            })
    };
    for kind in COMPARISONS.map(|(kind, _)| kind) {
        let (compared, skipped) = count(None, kind);
        println!("{kind}: {compared} compared, {skipped} skipped");
        assert_ne!(compared, 0, "nothing was compared for '{kind}'");
        // Lucene cannot count the letter combinations of large dictionaries in time.
        if kind == "fragments" {
            continue;
        }
        assert!(
            skipped <= (compared + skipped) / 10,
            "{skipped} results for '{kind}' were skipped and only {compared} compared"
        );
        for set in &sets {
            let (compared, _) = count(Some(set), kind);
            assert_ne!(compared, 0, "nothing was compared for '{kind}' in {set}");
        }
    }
}

fn entries(directory: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(directory).expect("the directory is readable");
    let mut paths: Vec<PathBuf> = entries
        .map(|entry| entry.expect("the entry is readable").path())
        .collect();
    paths.sort_unstable();
    paths
}

/// The names of the dictionaries that have both files.
fn dictionary_names(directory: &Path) -> Vec<String> {
    let has_extension =
        |path: &PathBuf, extension| path.extension().is_some_and(|actual| actual == extension);
    entries(directory)
        .iter()
        .filter(|path| has_extension(path, "aff") && path.with_extension("dic").is_file())
        .map(|path| file_name(&path.with_extension("")))
        .collect()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .expect("the path has a name")
        .to_string_lossy()
        .into_owned()
}

/// The line that starts with the given column, if there is exactly one.
fn only_line<'l>(lines: &'l [Vec<String>], first: &str) -> Option<&'l [String]> {
    let mut matching = lines.iter().filter(|line| line[0] == first);
    matching
        .next()
        .filter(|_| matching.next().is_none())
        .map(Vec::as_slice)
}

fn compare_dictionary(set: &str, files: &Path, results: &Path) -> Vec<Report> {
    let name = file_name(files);
    let read = |extension: &str| {
        let path = files.with_file_name(format!("{name}.{extension}"));
        fs::read(&path).unwrap_or_else(|error| panic!("{} is readable: {error}", path.display()))
    };
    let (affix, words) = (read("aff"), read("dic"));

    let mut status = Report::new(set, &name, "status");
    let lines = read_lines(&results.join("status.tsv"));
    let mut used = None;
    for (mode, options) in [
        ("default", ImportOptions::default()),
        ("tolerant", ImportOptions::tolerant()),
    ] {
        let line = only_line(&lines, mode)
            .unwrap_or_else(|| panic!("{name}: status.tsv has one line for '{mode}'"));
        if used.is_none() && line[1] == "loaded" {
            used = Some((mode, options));
        }
        let (actual, message) = match load(&affix, &[&words], options) {
            Ok(_) => ("loaded", String::new()),
            Err(error) => ("error", error.to_string()),
        };
        let subject = format!("{mode} ({message}; {:?})", line.get(2));
        status.compare(&subject, &line[1], actual);
    }
    assert_eq!(
        only_line(&lines, "used").map(|line| line[1].as_str()),
        used.map(|(mode, _)| mode),
        "{name}: status.tsv names the options that Lucene used"
    );
    let Some((_, options)) = used else {
        return vec![status];
    };
    let Ok(dictionary) = import_with_options(&affix, &words, options) else {
        return vec![status];
    };
    let dictionary = dictionary.with_extended_suggestions(false);
    let mut reports = vec![status];
    for (kind, compare) in COMPARISONS {
        let mut report = Report::new(set, &name, kind);
        let file = if kind == "explain" { "check" } else { kind };
        let lines = read_lines(&results.join(format!("{file}.tsv")));
        let start = Instant::now();
        // The suggestions are computed in parallel.
        compare(&dictionary, &lines, &mut report);
        println!("{name} {kind}: {:.1} s", start.elapsed().as_secs_f64());
        reports.push(report);
    }
    reports
}

type Comparison = fn(&HunspellDictionary, &[Vec<String>], &mut Report);

/// What is compared for each dictionary that Lucene can load.
const COMPARISONS: [(&str, Comparison); 8] = [
    ("entries", compare_entries),
    ("check", compare_checks),
    ("explain", compare_explanations),
    ("stems", compare_stems),
    ("suggest", compare_suggestions),
    ("forms", compare_forms),
    ("compress", compare_compression),
    ("fragments", compare_fragments),
];

fn compare_entries(dictionary: &HunspellDictionary, lines: &[Vec<String>], report: &mut Report) {
    let dictionary = &dictionary.dictionary;
    let mut actual = Vec::new();
    let Ok(()) = dictionary
        .words
        .process_words(1, usize::MAX, false, |entry| {
            if entry.root.iter().any(|c| !(' '..='\u{ffff}').contains(c)) {
                return Ok::<_, std::convert::Infallible>(());
            }
            let mut line: String = entry.root.iter().collect();
            for form in entry.forms.iter() {
                let flags = dictionary.flag_lookup.flags(form.flag_set);
                let flags: Vec<String> = flags.iter().map(ToString::to_string).collect();
                line.push('\t');
                line.push_str(&flags.join(","));
            }
            if dictionary.words.has_custom_morph_data {
                for form in entry.forms.iter() {
                    line.push('\t');
                    line.push_str(&dictionary.morph_data[form.morph_data_id as usize]);
                }
            }
            actual.push(line);
            Ok(())
        });
    report.compare(
        "number of entries",
        &lines.len().to_string(),
        &actual.len().to_string(),
    );
    for (expected, actual) in lines.iter().zip(&actual) {
        report.compare("entry", &expected.join("\t"), actual);
    }
}

fn compare_checks(dictionary: &HunspellDictionary, lines: &[Vec<String>], report: &mut Report) {
    for line in lines {
        if line[1] == "timeout" {
            report.skipped += 1;
            continue;
        }
        let actual = u8::from(dictionary.contains(&line[0])).to_string();
        report.compare(&line[0], &line[1], &actual);
    }
}

/// Explanations have to agree with the check.
fn compare_explanations(
    dictionary: &HunspellDictionary,
    lines: &[Vec<String>],
    report: &mut Report,
) {
    for line in lines.iter().step_by(20) {
        if line[1] == "timeout" {
            report.skipped += 1;
            continue;
        }
        let actual = match dictionary.explain(&line[0]) {
            crate::Explanation::Accepted(pieces) => {
                // Empty input and periods alone have no lexical pieces (see explanation.rs).
                assert!(
                    !pieces.is_empty() || line[0].trim_matches('.').is_empty(),
                    "{} has no pieces",
                    line[0]
                );
                "1"
            }
            crate::Explanation::Rejected(_) => "0",
        };
        report.compare(&line[0], &line[1], actual);
    }
}

fn compare_stems(dictionary: &HunspellDictionary, lines: &[Vec<String>], report: &mut Report) {
    for line in lines {
        if line[1] == "timeout" {
            report.skipped += 1;
            continue;
        }
        let actual = dictionary.stems(&line[0]).join(SEPARATOR);
        report.compare(&line[0], &line[2], &actual);
    }
}

fn compare_suggestions(
    dictionary: &HunspellDictionary,
    lines: &[Vec<String>],
    report: &mut Report,
) {
    let results = in_parallel(lines, |line| {
        if line[1] == "timeout" {
            return None;
        }
        Some(dictionary.suggest_within(&line[0], None).words)
    });
    for (line, words) in lines.iter().zip(results) {
        match words {
            Some(words) => report.compare(&line[0], &line[2], &words.join(SEPARATOR)),
            None => report.skipped += 1,
        }
    }
}

fn compare_forms(dictionary: &HunspellDictionary, lines: &[Vec<String>], report: &mut Report) {
    let generator = WordFormGenerator::new(&dictionary.dictionary);
    for line in lines {
        let forms: Vec<String> = generator
            .all_word_forms(&to_chars(&line[0]))
            .iter()
            .map(|form| form.word.iter().collect())
            .collect();
        report.compare(&line[0], &line[1], &forms.join(SEPARATOR));
    }
}

fn compare_compression(
    dictionary: &HunspellDictionary,
    lines: &[Vec<String>],
    report: &mut Report,
) {
    let generator = WordFormGenerator::new(&dictionary.dictionary);
    let describe = |entries: &[DictionaryEntry]| {
        let entries: Vec<String> = entries
            .iter()
            .map(|entry| format!("{}/{}", entry.stem, entry.flags))
            .collect();
        entries.join(SEPARATOR)
    };
    for line in lines {
        let actual = match generator.compress(&list(&line[0]), &list(&line[1])) {
            None => "none".to_owned(),
            Some(suggestion) => [
                "found",
                &describe(&suggestion.to_edit),
                &describe(&suggestion.to_add),
                &suggestion.extra_generated.join(SEPARATOR),
            ]
            .join("\t"),
        };
        report.compare(&line[0], &line[2..].join("\t"), &actual);
    }
}

fn compare_fragments(dictionary: &HunspellDictionary, lines: &[Vec<String>], report: &mut Report) {
    for line in lines {
        if line[1] == "timeout" {
            report.skipped += 1;
            continue;
        }
        let n = line[0].parse().expect("the length is a number");
        let checker = NGramFragmentChecker::from_all_simple_words(n, &dictionary.dictionary);
        let actual = checker.map_or("error".to_owned(), |checker| {
            checker.hash_count().to_string()
        });
        report.compare(&line[0], &line[1], &actual);
    }
}
