#![no_main]

use std::sync::OnceLock;

use ferrolex_hunspell::{import, Explanation, HunspellDictionary};
use libfuzzer_sys::fuzz_target;

const AFFIX: &str = "SET UTF-8
WORDCHARS 0123456789
COMPOUNDFLAG C
COMPOUNDMIN 1
COMPOUNDPERMITFLAG P
CHECKCOMPOUNDCASE
CHECKCOMPOUNDDUP
CHECKCOMPOUNDREP
CHECKSHARPS
CHECKCOMPOUNDPATTERN 1
CHECKCOMPOUNDPATTERN o b
COMPOUNDRULE 1
COMPOUNDRULE N*T
REP 1
REP ss ß
SFX S Y 2
SFX S 0 s/CP .
SFX S y ies [^aeiou]y
PFX U Y 1
PFX U 0 un .
";
const DICTIONARY: &str = "6\nfoo/C\nbar/CS\nstraße/CSU\nparty/CS\n1/N\nth/T\n";

fn dictionary() -> &'static HunspellDictionary {
    static COMPOUNDS: OnceLock<HunspellDictionary> = OnceLock::new();
    COMPOUNDS.get_or_init(|| {
        import(AFFIX.as_bytes(), DICTIONARY.as_bytes()).expect("the static dictionary is valid")
    })
}

fuzz_target!(|data: &[u8]| {
    let query = String::from_utf8_lossy(data);
    let is_accepted = matches!(dictionary().explain(&query), Explanation::Accepted(_));
    assert_eq!(dictionary().contains(&query), is_accepted, "{query:?}");
});
