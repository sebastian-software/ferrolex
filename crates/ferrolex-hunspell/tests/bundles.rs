//! Checks the first suggestions with the ranking data of the published dictionaries.
//!
//! `FERROLEX_BUNDLES` names a directory from `scripts/fetch-dictionaries.sh` with `en_US`,
//! `de_DE`, and `de_AT`. CI runs this together with the comparison with Lucene.

use ferrolex_hunspell::import;
use std::{env, fs, path::Path};

/// The least number of correct first suggestions for `en_US`, `de_DE`, and `de_AT`.
const MINIMUM: [(&str, [usize; 3]); 4] = [
    ("misspellings-blind", [336, 325, 324]),
    ("phrases", [39, 40, 39]),
    ("regional", [40, 38, 37]),
    ("swaps", [39, 40, 40]),
];

#[test]
#[ignore = "requires released dictionaries with ranking data"]
fn bundled_suggestions() {
    let dir = env::var("FERROLEX_BUNDLES").expect("FERROLEX_BUNDLES");
    let mut worse = Vec::new();
    for (index, locale) in ["en_US", "de_DE", "de_AT"].into_iter().enumerate() {
        let path = Path::new(&dir).join(locale).join(format!("{locale}.aff"));
        let aff = fs::read(&path).expect("aff");
        let dic = fs::read(path.with_extension("dic")).expect("dic");
        let dictionary = import(&aff, &dic)
            .expect("import")
            .with_bundle(&path, &aff, &dic);
        assert!(dictionary.has_ranking());
        // Check the recovered first hits individually, including a cache hit.
        let recovered: &[(&str, &str)] = match locale {
            "de_AT" => &[
                ("Beisel", "Beisl"),
                ("Hendel", "Hendl"),
                ("Schwazfahrer", "Schwarzfahrer"),
                ("Gascht", "Gatsch"),
                ("Gescheiterl", "Gscheiterl"),
                ("Juase", "Jause"),
                ("Pickrel", "Pickerl"),
                ("Watshcen", "Watschen"),
                ("YouTubre", "YouTuber"),
                ("Burgre", "Burger"),
                ("Traige", "Triage"),
                ("Ukrainekrige", "Ukrainekriege"),
                ("Hastag", "Hashtag"),
                ("gednert", "gendert"),
                ("Chabot", "Chatbot"),
                ("Podcats", "Podcasts"),
            ],
            "de_DE" => &[
                ("YouTubre", "YouTuber"),
                ("Burgre", "Burger"),
                ("Traige", "Triage"),
                ("Ukrainekrige", "Ukrainekriege"),
                ("Hastag", "Hashtag"),
                ("gednert", "gendert"),
                ("Chabot", "Chatbot"),
                ("Podcats", "Podcasts"),
            ],
            "en_US" => &[("esprots", "esports"), ("middlewear", "middleware")],
            _ => unreachable!(),
        };
        for &(typo, target) in recovered {
            for _ in 0..2 {
                let list = dictionary.suggest_within(typo, None);
                assert_eq!(list.words[0], target, "{locale}: {typo}");
            }
        }
        for (sample, minimum) in MINIMUM {
            let cases = fs::read_to_string(format!("../../tests/data/{sample}.tsv"));
            let (mut first, mut all) = (0, 0);
            for row in cases.expect("cases").lines() {
                let fields: Vec<_> = row.split('\t').collect();
                let [language, word, target] = fields[..] else {
                    continue;
                };
                if language == locale {
                    let list = dictionary.suggest_within(word, None);
                    first += usize::from(list.words.first().is_some_and(|w| w == target));
                    all += 1;
                }
            }
            println!("{sample} {locale} {first}/{all}");
            if first < minimum[index] {
                worse.push(format!("{sample} {locale}: {first} < {}", minimum[index]));
            }
        }
    }
    // All of them at once, because a gain in one sample can hide a loss in another.
    assert_eq!(
        worse, [""; 0],
        "scripts/compare-ranking.sh shows the lost words"
    );
}

// Corpora of single words do not show if a ranking rejects correct phrases.
#[test]
#[ignore = "requires released dictionaries with ranking data"]
fn phrases_and_swapped_letters_come_first() {
    let dir = env::var("FERROLEX_BUNDLES").expect("FERROLEX_BUNDLES");
    let path = Path::new(&dir).join("de_DE/de_DE.aff");
    let aff = fs::read(&path).expect("aff");
    let dic = fs::read(path.with_extension("dic")).expect("dic");
    let dictionary = import(&aff, &dic)
        .expect("import")
        .with_bundle(&path, &aff, &dic);
    for (word, target) in [
        ("zuspät", "zu spät"),
        ("zuwenig", "zu wenig"),
        ("aufDauer", "auf Dauer"),
        ("imld", "mild"),
        ("Seig", "Sieg"),
        ("ratistischen", "artistischen"),
        ("zumbeispiel", "zum Beispiel"),
        ("amWochenende", "am Wochenende"),
        ("jedesmal", "jedes Mal"),
        ("zuende", "zu Ende"),
        ("vielzeit", "viel Zeit"),
    ] {
        let list = dictionary.suggest_within(word, None);
        assert_eq!(list.words[0], target, "{word}");
    }
}
