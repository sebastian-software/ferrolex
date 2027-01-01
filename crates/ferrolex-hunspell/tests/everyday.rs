//! Run against a built ferrolex-words checkout with the five everyday fixtures.

use std::{env, fs, path::PathBuf};

fn adjacent(text: &str, previous: bool) -> Option<&str> {
    let trimmed = if previous {
        text.trim_end()
    } else {
        text.trim_start()
    };
    if trimmed == text {
        return None;
    }
    let mut parts = trimmed.split(|c: char| !c.is_alphabetic());
    let word = if previous {
        parts.next_back()
    } else {
        parts.next()
    }?;
    (!word.is_empty()).then_some(word)
}

#[test]
#[ignore = "requires FERROLEX_WORDS with built dictionaries and everyday fixtures"]
fn everyday_suggestions() {
    let root = PathBuf::from(env::var_os("FERROLEX_WORDS").expect("FERROLEX_WORDS"));
    for (locale, min_first, min_found) in [
        ("en_GB", 98, 100),
        ("es_ES", 99, 100),
        ("fr_FR", 99, 100),
        ("pt_PT", 92, 100),
        ("pt_BR", 99, 100),
    ] {
        let path = root.join("dist").join(locale).join(format!("{locale}.aff"));
        let aff = fs::read(&path).unwrap();
        let dic = fs::read(path.with_extension("dic")).unwrap();
        let dictionary = ferrolex_hunspell::import(&aff, &dic)
            .unwrap()
            .with_bundle(&path, &aff, &dic);
        assert!(dictionary.has_ranking(), "{locale}");
        let tests = root.join("languages").join(locale).join("tests");
        let cases = fs::read_to_string(tests.join("everyday.tsv")).unwrap();
        let (mut total, mut first, mut found) = (0, 0, 0);
        for row in cases
            .lines()
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
        {
            let mut fields = row.split('\t');
            let typo = fields.nth(1).unwrap();
            let (before, rest) = fields.next().unwrap().split_once('[').unwrap();
            let (target, after) = rest.split_once(']').unwrap();
            let result = dictionary.suggest_with_context(
                typo,
                adjacent(before, true),
                adjacent(after, false),
                None,
            );
            total += 1;
            first += usize::from(result.words.first().is_some_and(|w| w == target));
            found += usize::from(result.words.iter().any(|w| w == target));
        }
        assert_eq!(total, 100, "{locale}");
        assert!(
            first >= min_first && found >= min_found,
            "{locale}: {first} first, {found} found"
        );
        for (region, left, typo, right, expected) in [
            ("es_ES", "ha", "silvado", "la", "salvado"),
            ("fr_FR", "pour", "cédre", "son", "céder"),
            ("fr_FR", "la", "crèe", "glacée", "crème"),
            ("fr_FR", "tu", "preses", "sur", "presses"),
            ("pt_BR", "pode", "ajutar", "as", "ajustar"),
            ("pt_PT", "e", "sinero", "e", "sincero"),
            ("pt_PT", "os", "quatos", "são", "quartos"),
            ("pt_PT", "no", "baiheiro", "quando", "banheiro"),
        ] {
            if locale == region {
                let result = dictionary.suggest_with_context(typo, Some(left), Some(right), None);
                assert_eq!(
                    result.words.first().map(String::as_str),
                    Some(expected),
                    "{locale} {typo}"
                );
            }
        }
        if locale == "en_GB" {
            for row in fs::read_to_string(tests.join("suppressed.tsv"))
                .unwrap()
                .lines()
            {
                let (typo, blocked) = row.split_once('\t').unwrap();
                assert!(
                    !dictionary
                        .suggest_with_context(typo, None, None, None)
                        .words
                        .iter()
                        .any(|w| w == blocked),
                    "{row}"
                );
            }
        }
    }
}
