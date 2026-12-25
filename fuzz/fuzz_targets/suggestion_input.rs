#![no_main]

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use ferrolex_core::{Checker, Dictionary, WordList};
use ferrolex_hunspell::import;
use ferrolex_suggest::{SuggestOptions, Suggester};
use libfuzzer_sys::fuzz_target;

const AFFIX: &str = "SET UTF-8
TRY esianrtolcdugmphbyfvkwz
REP 1
REP f ph
MAP 1
MAP uü
KEY qwertyuiop|asdfghjkl|zxcvbnm
COMPOUNDFLAG C
SFX S Y 1
SFX S 0 s .
";
const DICTIONARY: &str = "5\nalphabet/S\nüber\ncompound/CS\nword/CS\nsuggestion/S\n";

struct Dictionaries {
    words: Arc<WordList>,
    checker: Checker,
}

fn dictionaries() -> &'static Dictionaries {
    static DICTIONARIES: OnceLock<Dictionaries> = OnceLock::new();
    DICTIONARIES.get_or_init(|| {
        let words = [
            "compound",
            "dictionary",
            "ferrolex",
            "suggestion",
            "unicode",
        ];
        let words = Arc::new(WordList::new(words).expect("the static word list is valid"));
        let hunspell = import(AFFIX.as_bytes(), DICTIONARY.as_bytes())
            .expect("the static dictionary is valid");
        let checker = Checker::builder()
            .shared_dictionary(words.clone())
            .dictionary(hunspell)
            .build();
        Dictionaries { words, checker }
    })
}

fuzz_target!(|data: &[u8]| {
    let query = String::from_utf8_lossy(data);
    let Dictionaries { words, checker } = dictionaries();
    let options = SuggestOptions {
        max_results: Some(8),
        time_limit: Some(Duration::from_millis(50)),
    };

    let own_words = Suggester::new(words.as_ref(), options).suggest(&query);
    assert!(own_words.words.iter().all(|word| words.contains(word)));

    let mixed = Suggester::new(checker, options).suggest(&query);
    assert!(mixed.words.len() <= 8);
});
