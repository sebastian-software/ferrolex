//! Malformed files and unusual words must never cause a panic.

use std::sync::OnceLock;
use std::time::Duration;

use ferrolex_core::Completeness;
use ferrolex_hunspell::{
    Explanation, HunspellDictionary, ImportOptions, import, import_with_options,
};
use proptest::prelude::*;

/// Uses as many directives as possible.
const AFFIX: &str = "SET UTF-8
FLAG UTF-8
LANG de_DE
TRY esnéß
KEY qwertz|asdf
WORDCHARS '
IGNORE x
ICONV 1
ICONV ’ '
OCONV 1
OCONV ' ’
BREAK 3
BREAK -
BREAK ^-
BREAK -$
REP 3
REP ss ß
REP ^f ph
REP alot a_lot
MAP 2
MAP uü
MAP ß(ss)
FORBIDDENWORD !
NOSUGGEST N
KEEPCASE K
NEEDAFFIX Z
FULLSTRIP
CIRCUMFIX X
CHECKSHARPS
COMPOUNDFLAG C
COMPOUNDBEGIN B
COMPOUNDPERMITFLAG Y
COMPOUNDFORBIDFLAG F
COMPOUNDMIN 2
COMPOUNDWORDMAX 4
COMPOUNDRULE 2
COMPOUNDRULE D*T
COMPOUNDRULE D?DT
CHECKCOMPOUNDDUP
CHECKCOMPOUNDREP
CHECKCOMPOUNDCASE
CHECKCOMPOUNDTRIPLE
CHECKCOMPOUNDPATTERN 1
CHECKCOMPOUNDPATTERN n/C n/C
ONLYINCOMPOUND O
MAXNGRAMSUGS 4
MAXDIFF 5
SFX S Y 3
SFX S 0 s/YP [^sy]
SFX S y ies [^aeiou]y
SFX S 0 es/P s
SFX P Y 1
SFX P 0 haft .
PFX A Y 2
PFX A 0 un .
PFX A f gef/X f
";
const DICTIONARY: &str = "12
Haus/CS
tür/CBS po:noun
straße/KC
party/SA
foo/NC
wrong/!
pseudo/ZS
inner/OC
1/D
th/T
fehler/SP ph:feler
km\\/h
";

fn dictionary() -> &'static HunspellDictionary {
    static LOADED: OnceLock<HunspellDictionary> = OnceLock::new();
    LOADED.get_or_init(|| {
        import(AFFIX.as_bytes(), DICTIONARY.as_bytes()).expect("the dictionary is valid")
    })
}

fn use_with(dictionary: &HunspellDictionary, word: &str) {
    let is_accepted = matches!(dictionary.explain(word), Explanation::Accepted(_));
    assert_eq!(dictionary.contains(word), is_accepted, "{word:?}");
    let _ = dictionary.stems(word);
    let _ = dictionary.suggest_within(word, Some(Duration::from_millis(5)));
}

/// Loads files that may be malformed and uses them if they are not.
fn try_files(affix: &[u8], words: &[u8]) {
    for options in [ImportOptions::default(), ImportOptions::tolerant()] {
        if let Ok(dictionary) = import_with_options(affix, words, options) {
            for word in ["Haustür", "STRASSEN", "un-parties", "1th", "fo"] {
                use_with(&dictionary, word);
            }
        }
    }
}

#[test]
fn malformed_directives() {
    for affix in [
        "SET",
        "SET nonsense",
        "FLAG",
        "FLAG numbers",
        "AF",
        "AF -1",
        "AF 1\nAF",
        "AF 99999999999999999999",
        "AF 2\nAF AB\nAF SP\nSFX S Y 1\nSFX S 0 s/3 .",
        "AF 2\nAF AB\nAF SP\nSFX S Y 1\nSFX S 0 s/P .",
        "AM 1\nAM",
        "REP 4294967295",
        "REP 1",
        "REP 1\nREP",
        "MAP 1\nMAP",
        "MAP 1\nMAP (((",
        "MAP 1\nMAP ()()",
        "MAP 2147483647",
        "BREAK -5",
        "BREAK 1\nBREAK",
        "BREAK 3\nBREAK ^\nBREAK $\nBREAK ^$",
        "ICONV 1\nICONV a",
        "ICONV 2\nICONV a b\nICONV a c",
        "COMPOUNDRULE 1\nCOMPOUNDRULE",
        "COMPOUNDRULE 1\nCOMPOUNDRULE *",
        "COMPOUNDRULE 1\nCOMPOUNDRULE ((",
        "FLAG num\nCOMPOUNDRULE 1\nCOMPOUNDRULE (1)*(70000)",
        "FLAG num\nCOMPOUNDFLAG x",
        "FLAG long\nCOMPOUNDFLAG abc",
        "CHECKCOMPOUNDPATTERN 1\nCHECKCOMPOUNDPATTERN",
        "CHECKCOMPOUNDPATTERN 1\nCHECKCOMPOUNDPATTERN / / /",
        "MAXDIFF 11",
        "MAXNGRAMSUGS many",
        "COMPOUNDMIN 0\nCOMPOUNDFLAG C",
        "SFX",
        "SFX S",
        "SFX S Y",
        "SFX S Y 2147483647",
        "SFX S Y 1",
        "SFX S Y 1\nSFX S",
        "SFX S Y 1\nPFX S 0 s .",
        "SFX S Y 1\nSFX S 0 s [",
        "SFX S Y 1\nSFX S 0 s ]",
        "SFX S Y 1\nSFX S 0 s [^",
        "SFX S Y 1\nSFX S 0 s (((",
        "SFX S Y 1\nSFX S 0 s/S .",
        "FULLSTRIP\nSFX S Y 1\nSFX S Haus 0 Haus",
        "TRY",
        "KEY |||",
        "\u{feff}SET UTF-8\nTRY \u{1f600}",
    ] {
        try_files(affix.as_bytes(), DICTIONARY.as_bytes());
    }
}

#[test]
fn malformed_entries() {
    for words in [
        "",
        "\n\n\n",
        "many\nHaus",
        "1\n/",
        "1\n/S",
        "1\n//",
        "1\n\\",
        "1\n\\/",
        "1\nHaus/",
        "1\nHaus/99",
        "1\nHaus/S/S",
        "1\n\u{1f}\u{1e}",
        "1\n \n",
        "1\n\tpo:noun",
        "1\nHaus po: ph: st:",
        "1\nHaus ph:*",
        "1\nHaus ph:->",
        "1\nHaus ph:->*",
        "1\nİ/S\nǅ/S\nŉ/K\n\u{1f600}/S",
    ] {
        try_files(AFFIX.as_bytes(), words.as_bytes());
        try_files(b"FLAG num\n", words.as_bytes());
        try_files(b"FLAG long\n", words.as_bytes());
    }
}

#[test]
fn endless_prefixes() {
    // Lucene reports a stack overflow for both.
    for (rules, word) in [
        // After "a", "b" and "c" replace each other.
        (
            "PFX A Y 3\nPFX A b a/A .\nPFX A c b/A .\nPFX A b c/A .",
            "abba",
        ),
        // The word gets longer and longer.
        ("PFX A Y 2\nPFX A aa a/A .\nPFX A aa a/A .", "abab"),
    ] {
        let affix = format!("COMPLEXPREFIXES\n{rules}\n");
        let dictionary = import(affix.as_bytes(), b"1\nx/A\n").expect("the files are valid");
        use_with(&dictionary, word);
    }
}

#[test]
fn long_words_and_entries() {
    let long = "straße".repeat(2_000);
    use_with(dictionary(), &long);
    use_with(dictionary(), &"-".repeat(5_000));
    use_with(dictionary(), &"1".repeat(5_000));
    try_files(AFFIX.as_bytes(), format!("1\n{long}/S\n").as_bytes());
}

/// Words that have something to do with the dictionary, and arbitrary ones.
fn word() -> impl Strategy<Value = String> {
    prop_oneof![
        "(un|Haus|HAUS|tür|straße|STRASSE|part(y|ies)|foo|inner|1|th|-|'|’|s|haft|x){1,6}",
        "\\PC{0,24}",
        any::<String>(),
    ]
}

proptest! {
    #[test]
    fn any_word(word in word()) {
        use_with(dictionary(), &word);
    }

    #[test]
    fn damaged_files(
        affix_edits in damage(AFFIX.len()),
        word_edits in damage(DICTIONARY.len()),
    ) {
        let apply = |text: &str, edits: Vec<(usize, Vec<u8>)>| {
            let mut bytes = text.as_bytes().to_vec();
            for (position, replacement) in edits {
                let end = (position + replacement.len()).min(bytes.len());
                bytes.splice(position.min(end)..end, replacement);
            }
            bytes
        };
        try_files(&apply(AFFIX, affix_edits), &apply(DICTIONARY, word_edits));
    }

    #[test]
    fn arbitrary_bytes(
        affix in proptest::collection::vec(any::<u8>(), 0..256),
        words in proptest::collection::vec(any::<u8>(), 0..256),
    ) {
        try_files(&affix, &words);
    }
}

/// Positions in a file and the bytes to put there.
fn damage(length: usize) -> impl Strategy<Value = Vec<(usize, Vec<u8>)>> {
    let replacement = prop_oneof![
        proptest::collection::vec(any::<u8>(), 1..4),
        proptest::sample::select(b"\n \t0/[(^$,\\".to_vec()).prop_map(|byte| vec![byte]),
    ];
    proptest::collection::vec((0..length, replacement), 0..4)
}

/// The word `a` repeated.
fn repeated(count: usize) -> String {
    "a".repeat(count)
}

fn load(affix: &str, words: &str) -> HunspellDictionary {
    import(affix.as_bytes(), words.as_bytes()).expect("the dictionary is valid")
}

#[test]
fn conversions_that_make_words_much_longer() {
    let long = "b".repeat(1500);
    let affix = format!("SET UTF-8\nICONV 1\nICONV a {long}\nMAP 1\nMAP yz\nMAXNGRAMSUGS 0\n");
    use_with(&load(&affix, "1\nx\n"), &repeated(90));

    // Every part between word breaks is converted again.
    let affix = "SET UTF-8\nICONV 1\nICONV a aa\nBREAK 1\nBREAK ^a\nMAP 1\nMAP ab\n";
    use_with(&load(affix, "1\nx\n"), "aaa");

    // The converted word has dashes, and the parts between them are converted again.
    let affix = "SET UTF-8\nICONV 1\nICONV a a-b\nMAXNGRAMSUGS 0\n";
    use_with(&load(affix, "1\nx\n"), "a");
}

#[test]
fn the_time_limit_stops_replacements_of_related_characters() {
    // All replacements are beginnings of the entry, but only few of them differ.
    let entry = repeated(200);
    let dictionary = load("MAP 1\nMAP a(aa)\n", &format!("1\n{entry}x\n"));
    let suggestions = dictionary.suggest_within(&repeated(60), Some(Duration::from_millis(5)));
    assert_eq!(suggestions.completeness, Completeness::TimeLimitReached);
}

#[test]
fn nested_repetitions_in_conditions() {
    let stars = "*".repeat(40);
    let affix = format!("SFX A Y 1\nSFX A 0 x .{stars}\n");
    let stem = repeated(41);
    let dictionary = load(&affix, &format!("1\n{stem}/A\n"));
    assert!(dictionary.contains(&format!("{stem}x")));
}

#[test]
fn deeply_nested_and_long_conditions() {
    // Every group can have as many repetitions as groups are left.
    let nested = (1..50).fold("a".to_owned(), |inner, stars| {
        format!("({inner}){}", "*".repeat(stars))
    });
    for condition in [nested.as_str(), &"a*".repeat(3000), &".".repeat(3000)] {
        for strip in ["0", "a", &repeated(200)] {
            let affix = format!("SFX A Y 1\nSFX A {strip} x [a]{condition}\n");
            let entry = repeated(4000);
            if let Ok(dictionary) = import(affix.as_bytes(), format!("1\n{entry}/A\n").as_bytes()) {
                use_with(&dictionary, &format!("{entry}x"));
            }
        }
    }
}

/// Lines for a rule with many affixes.
fn affixes(kind: &str, flag: char, count: u32, line: impl Fn(char) -> String) -> String {
    // Different flags prevent that the lines are the same.
    let lines = ('\u{4e00}'..)
        .take(count as usize)
        .map(|other_flag| format!("{kind} {flag} {}\n", line(other_flag)));
    format!("{kind} {flag} Y {count}\n") + &lines.collect::<String>()
}

#[test]
fn the_time_limit_stops_the_search_for_affixes() {
    let two_suffixes = affixes("SFX", 'A', 4000, |flag| format!("0 a/B{flag} ."))
        + &affixes("SFX", 'B', 4000, |flag| format!("0 a/{flag} ."));
    let cross_product = affixes("SFX", 'A', 4000, |flag| format!("0 aaa/{flag} ."))
        + &affixes("PFX", 'B', 4000, |flag| format!("0 bbb/{flag} ."));
    for (affix, words, misspelled) in [
        (two_suffixes, "1\ncd/C\n", "cdaax"),
        (cross_product, "1\ncde/AB\n", "bbbcdxaaa"),
    ] {
        let dictionary = load(&format!("SET UTF-8\nFLAG UTF-8\n{affix}"), words);
        let suggestions = dictionary.suggest_within(misspelled, Some(Duration::from_millis(5)));
        assert_eq!(suggestions.completeness, Completeness::TimeLimitReached);
    }
}

#[test]
fn the_time_limit_stops_long_lists_of_related_characters() {
    let dictionary = load(
        &format!("MAP 1\nMAP {}\n", "ab".repeat(2000)),
        "1\nbbbbbbbbbbbbc\n",
    );
    let limit = Some(Duration::from_millis(5));
    let suggestions = dictionary.suggest_within("aaaaaaaaaaaaaaaaac", limit);
    assert_eq!(suggestions.completeness, Completeness::TimeLimitReached);
}

#[test]
fn compound_rules_with_many_repetitions() {
    for (rule, length) in [("C*".repeat(50), 60), ("C?".repeat(20_000), 20)] {
        let affix = format!("COMPOUNDMIN 1\nCOMPOUNDRULE 1\nCOMPOUNDRULE {rule}D\n");
        let dictionary = load(&affix, "2\na/C\nb/D\n");
        assert!(dictionary.contains(&(repeated(length) + "b")));
        assert!(!dictionary.contains(&repeated(length)));
    }
}

#[test]
fn affixes_that_share_an_alias_with_many_flags() {
    let flags: String = "A".chars().chain(('\u{4e00}'..).take(20_000)).collect();
    let suffixes = affixes("SFX", 'A', 20_000, |_| "0 b/1 .".to_owned());
    let affix = format!("SET UTF-8\nFLAG UTF-8\nAF 1\nAF {flags}\n{suffixes}");
    assert!(load(&affix, "1\na/1\n").contains("ab"));
}

#[test]
fn replacements_make_words_only_a_little_longer() {
    for (length, is_found) in [(257, true), (258, false)] {
        let long = "b".repeat(length);
        for affix in [
            format!("REP 1\nREP a {long}\nMAXNGRAMSUGS 0\n"),
            format!("MAP 1\nMAP a({long})\nMAXNGRAMSUGS 0\n"),
        ] {
            let suggestions = load(&affix, &format!("1\n{long}c\n")).suggest_within("ac", None);
            assert_eq!(!suggestions.words.is_empty(), is_found);
        }
    }
}

#[test]
fn many_pronunciations() {
    // Every pronunciation would keep a copy of the long word.
    let entry = repeated(50_000) + &" ph:b".repeat(10_000);
    let _ = load("", &format!("1\n{entry}\n"));

    // Every entry would get all pronunciations of the alias.
    let affix = format!("AM 1\nAM {}\n", "ph:b ".repeat(10_000));
    let words = "a\t1\n".repeat(10_000);
    assert!(import(affix.as_bytes(), format!("1\n{words}").as_bytes()).is_err());
}
