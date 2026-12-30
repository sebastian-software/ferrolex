//! Run with `FERROLEX_BUNDLES` pointing at three unpacked locale directories.
use ferrolex_hunspell::import;
use std::{env, fs, path::Path};

#[test]
#[ignore = "requires released dictionaries with ranking data"]
fn bundled_suggestions() {
    let dir = env::var("FERROLEX_BUNDLES").expect("FERROLEX_BUNDLES");
    let cases = fs::read_to_string("../../tests/data/misspellings-blind.tsv").expect("cases");
    for (locale, minimum) in [("en_US", 335), ("de_DE", 321), ("de_AT", 319)] {
        let path = Path::new(&dir).join(locale).join(format!("{locale}.aff"));
        let aff = fs::read(&path).expect("aff");
        let dic = fs::read(path.with_extension("dic")).expect("dic");
        let dictionary = import(&aff, &dic)
            .expect("import")
            .with_bundle(&path, &aff, &dic);
        assert!(dictionary.has_ranking());
        let mut first = 0;
        for row in cases.lines().filter(|row| row.starts_with(locale)) {
            let mut fields = row.split('\t').skip(1);
            let word = fields.next().expect("input");
            let target = fields.next().expect("target");
            let list = dictionary.suggest_within(word, None);
            first += usize::from(list.words.first().is_some_and(|w| w == target));
        }
        println!("{locale} {first}/360");
        assert!(first >= minimum);
    }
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
    ] {
        let list = dictionary.suggest_within(word, None);
        assert_eq!(list.words[0], target, "{word}");
    }
}
