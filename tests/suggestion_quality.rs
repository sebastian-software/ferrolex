//! Measures how often the intended word is among the suggestions for a misspelled one.
//!
//! `docs/suggestions.md` shows the results, and the test fails if they are different. This
//! needs dictionaries, so it only runs if it is requested; see `docs/suggestions.md`.

use std::fs;
use std::path::{Path, PathBuf};

use ferrolex::dictionaries::find_locale;
use ferrolex::{
    Dictionary, SuggestOptions, Suggester, WordList, catalog_import_options, import_with_options,
};

const MISSPELLINGS: &str = include_str!("data/misspellings.tsv");
const BLIND: &str = include_str!("data/misspellings-blind.tsv");
const INDEPENDENT: &str = include_str!("data/misspellings-independent.tsv");
const HOLDOUT: &str = include_str!("data/misspellings-holdout.tsv");
const PHRASES: &str = include_str!("data/phrases.tsv");
const REGIONAL: &str = include_str!("data/regional.tsv");
const SWAPS: &str = include_str!("data/swaps.tsv");

#[test]
fn every_misspelling_has_one_target_in_a_measured_locale() {
    let mut seen = std::collections::HashSet::new();
    for line in [
        MISSPELLINGS,
        HOLDOUT,
        INDEPENDENT,
        BLIND,
        PHRASES,
        REGIONAL,
        SWAPS,
    ]
    .into_iter()
    .flat_map(str::lines)
    .filter(|line| !line.starts_with('#'))
    {
        let fields: Vec<_> = line.split('\t').collect();
        let [locale, typo, target] = fields[..] else {
            panic!("expected three fields in {line:?}");
        };
        assert!(matches!(locale, "en_US" | "de_DE" | "de_AT"), "{line}");
        for field in [typo, target] {
            assert!(!field.is_empty() && field.trim() == field, "{line}");
        }
        assert_ne!(typo, target, "{line}");
        assert!(seen.insert((locale, typo)), "duplicate typo in {line}");
    }
}

#[test]
fn independent_cases_share_neither_typos_nor_targets_with_tuning_data() {
    let locales = ["en_US", "de_DE", "de_AT"];
    let mut seen: std::collections::HashSet<_> = locales
        .into_iter()
        .flat_map(|locale| {
            [MISSPELLINGS, HOLDOUT]
                .into_iter()
                .flat_map(move |data| misspellings(data, locale))
        })
        .flat_map(|(typo, target)| [typo.to_lowercase(), target.to_lowercase()])
        .collect();
    for locale in locales {
        for (data, size) in [(INDEPENDENT, 50), (BLIND, 360)] {
            assert_eq!(misspellings(data, locale).count(), size);
            for (typo, target) in misspellings(data, locale) {
                for word in [typo, target] {
                    assert!(seen.insert(word.to_lowercase()), "reused word: {word}");
                }
            }
        }
    }
}

#[test]
fn ranking_cases_have_their_kind_of_error_and_no_word_of_a_frozen_sample() {
    for locale in ["en_US", "de_DE", "de_AT"] {
        let frozen: std::collections::HashSet<_> = [INDEPENDENT, BLIND]
            .into_iter()
            .flat_map(|data| misspellings(data, locale))
            .flat_map(|(typo, target)| [typo.to_lowercase(), target.to_lowercase()])
            .collect();
        for data in [PHRASES, REGIONAL, SWAPS] {
            assert_eq!(misspellings(data, locale).count(), 40);
            for (typo, target) in misspellings(data, locale) {
                let [typo, target] = [typo, target].map(str::to_lowercase);
                assert!(
                    !frozen.contains(&typo) && !frozen.contains(&target),
                    "{typo}"
                );
                if data == PHRASES {
                    let words: Vec<_> = target.split(' ').collect();
                    assert_eq!(words.len(), 2, "{typo}");
                    assert_eq!(words.concat(), typo);
                } else if data == SWAPS {
                    let mut letters: Vec<_> = target.chars().collect();
                    let same = letters
                        .iter()
                        .zip(typo.chars())
                        .take_while(|(a, b)| **a == *b);
                    let first = same.count();
                    letters.swap(first, first + 1);
                    assert_eq!(letters.iter().collect::<String>(), typo);
                }
            }
        }
    }
}

/// Pairs of a misspelled word and the intended one.
fn misspellings(
    data: &'static str,
    locale: &str,
) -> impl Iterator<Item = (&'static str, &'static str)> {
    data.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(move |line| {
            let mut fields = line.split('\t');
            let mut field = || fields.next().expect("every line has three fields");
            let (word_locale, misspelled, intended) = (field(), field(), field());
            (word_locale == locale).then_some((misspelled, intended))
        })
}

/// The results for one dictionary as a row of the table in the documentation.
fn measure(data: &'static str, name: &str, locale: &str, dictionary: &dyn Dictionary) -> String {
    // The results must not depend on the speed of the computer.
    let options = SuggestOptions::default().with_time_limit(None);
    let suggester = Suggester::new(dictionary, options);
    let (mut words, mut first, mut first_three, mut all) = (0, 0, 0, 0);
    for (misspelled, intended) in misspellings(data, locale) {
        assert!(
            !dictionary.contains(misspelled),
            "{name}: {misspelled} is correct"
        );
        for word in intended.split_whitespace() {
            assert!(
                dictionary.contains(word),
                "{name}: missing {word} in {intended}"
            );
        }
        let suggestions = suggester.suggest(misspelled).words;
        let place = suggestions.iter().position(|word| word == intended);
        words += 1;
        first += u32::from(place == Some(0));
        first_three += u32::from(place.is_some_and(|place| place < 3));
        all += u32::from(place.is_some());
        if place != Some(0) {
            println!("{name}: {misspelled} -> {intended}: {suggestions:?}");
        }
    }
    format!("| {name} | {words} | {first} | {first_three} | {all} |")
}

/// The entries of an English dictionary file without their flags, and the intended words.
fn english_words(dic: &str) -> WordList {
    let entries = dic
        .lines()
        .skip(1)
        .filter_map(|line| line.split('/').next());
    let intended = misspellings(MISSPELLINGS, "en_US").map(|(_, intended)| intended);
    let words = entries.chain(intended).filter(|word| !word.is_empty());
    WordList::new(words).expect("the entries are words")
}

#[test]
fn extended_search_keeps_replacements_and_tries_swaps() {
    let dictionary = ferrolex::import(
        b"SET UTF-8\nREP 1\nREP ie i\n",
        b"2\nparadesir\nparadeiser\n",
    )
    .unwrap();
    let suggest =
        |dict: &ferrolex::HunspellDictionary| dict.suggest_within("paradesier", None).words;
    let words = suggest(&dictionary);
    assert!(words.iter().any(|word| word == "paradesir"));
    assert!(words.iter().any(|word| word == "paradeiser"));
    assert_eq!(
        suggest(&dictionary.with_extended_suggestions(false)),
        ["paradesir"]
    );
}

#[test]
fn only_compounds_without_an_independent_entry_move_back() {
    let aff = b"SET UTF-8\nCOMPOUNDFLAG C\nTRY i\nREP 1\nREP dg dog\n";
    let suggest = |dic: &[u8]| {
        ferrolex::import(aff, dic)
            .unwrap()
            .suggest_within("catdg", None)
            .words
    };
    assert_eq!(suggest(b"3\ncat/C\ndog/C\ncatdig\n"), ["catdig", "catdog"]);
    assert_eq!(
        suggest(b"4\ncat/C\ndog/C\ncatdig\ncatdog\n"),
        ["catdog", "catdig"]
    );
}

#[test]
fn a_missing_doubled_letter_outranks_an_unrelated_deletion() {
    let dictionary = ferrolex::import(b"SET UTF-8\nTRY d\n", b"2\ndress\naddress\n").unwrap();
    assert_eq!(
        dictionary.suggest_within("adress", None).words,
        ["address", "dress"]
    );
    let lucene = dictionary.with_extended_suggestions(false);
    assert_eq!(
        lucene.suggest_within("adress", None).words,
        ["dress", "address"]
    );
}

#[test]
fn lowercasing_does_not_promote_a_verb_over_a_capitalized_compound() {
    let dictionary = ferrolex::import(
        b"SET UTF-8\nCOMPOUNDFLAG C\nTRY oi\n",
        b"3\nCat/C\ndog/C\ncatdig\n",
    )
    .unwrap();
    assert_eq!(
        dictionary.suggest_within("Catdag", None).words,
        ["Catdog", "Catdig"]
    );
}

#[test]
#[ignore = "needs dictionaries"]
fn the_documented_suggestion_quality_is_the_measured_one() {
    let directory = PathBuf::from(
        std::env::var_os("FERROLEX_DICTIONARIES").expect("the variable names a directory"),
    );
    let load = |locale| {
        let source = find_locale(locale).expect("the dictionary is in the catalog");
        let read = |name: &str| fs::read(directory.join(name)).expect("the file can be read");
        let dic = read(source.dic_file_name());
        let options = catalog_import_options(source);
        let dictionary = import_with_options(&read(source.aff_file_name()), &dic, options)
            .expect("the dictionary can be loaded");
        (dictionary, dic)
    };
    let mut rows = Vec::new();
    for locale in ["en_US", "de_DE", "de_AT"] {
        let (dictionary, dic) = load(locale);
        if locale == "en_US" {
            let words = english_words(&String::from_utf8(dic).expect("the file is UTF-8"));
            rows.push(measure(MISSPELLINGS, "English word list", locale, &words));
        }
        // Aggregate scores can hide a regression offset by another gain.
        let compounds = match locale {
            "de_DE" => &[
                ("Innnenstadt", "Innenstadt"),
                ("Kopfhöhrer", "Kopfhörer"),
                ("Fussball", "Fußball"),
                ("Rückrad", "Rückgrat"),
            ][..],
            "de_AT" => &[
                ("Kaffeehuas", "Kaffeehaus"),
                ("Maturaprüfng", "Maturaprüfung"),
            ],
            _ => &[],
        };
        for &(typo, expected) in compounds {
            let words = dictionary.suggest_within(typo, None).words;
            assert_eq!(words.first().map(String::as_str), Some(expected), "{typo}");
        }
        let mut record = |engine: &str, dictionary: &dyn Dictionary| {
            for (sample, data) in [
                ("", MISSPELLINGS),
                ("Holdout ", HOLDOUT),
                ("Blind ", BLIND),
                ("Independent ", INDEPENDENT),
                ("Phrases ", PHRASES),
                ("Regional ", REGIONAL),
                ("Swaps ", SWAPS),
            ] {
                let name = format!("{sample}{engine} {locale}");
                rows.push(measure(data, &name, locale, dictionary));
            }
        };
        record("ferrolex", &dictionary);
        record("Lucene mode", &dictionary.with_extended_suggestions(false));
    }

    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/suggestions.md");
    let page = fs::read_to_string(page).expect("the page exists");
    for row in &rows {
        assert!(
            page.lines().any(|line| line == row),
            "docs/suggestions.md needs these rows:\n{}",
            rows.join("\n")
        );
    }
}
