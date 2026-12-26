//! Uses the library only through the `ferrolex` crate.

use ferrolex::{
    Checker, Completeness, Dictionary, Explanation, HunspellDictionary, ImportOptions, Rejection,
    SuggestOptions, Suggester, WordList, catalog_import_options, find_locale, import,
    import_with_options,
};

const AFFIX: &[u8] = b"SET UTF-8\nTRY esianrtolcdugmphbyfvkwz\nSFX S Y 1\nSFX S 0 s .\n";

#[test]
fn hunspell_dictionaries_check_suggest_and_explain() {
    let dictionary: HunspellDictionary =
        import(AFFIX, b"1\nword/S\n").expect("the files are valid");

    assert!(dictionary.contains("words"));
    assert!(!dictionary.contains("wrods"));
    let suggestions = dictionary.suggest("wrods");
    assert_eq!(suggestions.words, ["words"]);
    assert_eq!(suggestions.completeness, Completeness::Complete);
    assert_eq!(dictionary.stems("words"), ["word"]);
    assert!(matches!(
        dictionary.explain("words"),
        Explanation::Accepted(_)
    ));
    assert_eq!(
        dictionary.explain("wrods"),
        Explanation::Rejected(Rejection::NotFound)
    );
}

#[test]
fn a_checker_combines_hunspell_dictionaries_with_word_lists() {
    let checker = Checker::builder()
        .dictionary(import(AFFIX, b"2\nword/S\nward/S\n").expect("the files are valid"))
        .dictionary(WordList::new(["ferrolex", "worlds"]).expect("the words are valid"))
        .build();

    assert!(checker.contains("words"));
    assert!(checker.contains("ferrolex"));
    let suggester = Suggester::new(&checker, SuggestOptions::default());
    assert_eq!(suggester.suggest("ferolex").words[0], "ferrolex");
    let words = suggester.suggest("wordls").words;
    assert_eq!(words[0], "worlds");
    assert!(words.contains(&"words".to_owned()));
}

#[test]
fn only_malformed_catalog_dictionaries_need_tolerance() {
    let german = find_locale("de_DE").expect("de_DE is in the catalog");
    assert_eq!(catalog_import_options(german), ImportOptions::default());
    let bengali = find_locale("bn_BD").expect("bn_BD is in the catalog");
    let options = catalog_import_options(bengali);
    assert_eq!(options, ImportOptions::tolerant());

    let affix = b"SET UTF-8\nREP 1\nREP a b\nREP c d\n";
    import(affix, b"1\nword\n").unwrap_err();
    import_with_options(affix, b"1\nword\n", options).unwrap();
}

#[test]
fn crates_are_available_as_modules() {
    let _ = ferrolex::suggest::SuggestOptions::default();
    let _ = ferrolex::hunspell::ImportOptions::default();
    let _ = ferrolex::dictionaries::find_locale("en_US");
}
