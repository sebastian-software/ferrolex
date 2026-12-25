#![no_main]

use std::time::Duration;

use ferrolex_hunspell::{import, import_with_options, HunspellDictionary, ImportOptions};
use libfuzzer_sys::fuzz_target;

const PAIR_SEPARATOR: &[u8] = b"\n---FERROLEX-DIC---\n";
const QUERIES: [&str; 4] = ["foo", "Foobar", "BARFOO", "10-baz's"];
const SUGGESTION_TIME: Duration = Duration::from_millis(20);

fn split_pair(data: &[u8]) -> (&[u8], &[u8]) {
    if let Some(offset) = data
        .windows(PAIR_SEPARATOR.len())
        .position(|window| window == PAIR_SEPARATOR)
    {
        return (&data[..offset], &data[offset + PAIR_SEPARATOR.len()..]);
    }
    data.split_at(data.len() / 2)
}

fn query(dictionary: &HunspellDictionary) {
    for word in QUERIES {
        let _ = dictionary.contains(word);
        let _ = dictionary.explain(word);
        let _ = dictionary.stems(word);
        let _ = dictionary.suggest_within(word, Some(SUGGESTION_TIME));
    }
}

fuzz_target!(|data: &[u8]| {
    let (aff, dic) = split_pair(data);
    if let Ok(dictionary) = import(aff, dic) {
        query(&dictionary);
    }
    if let Ok(dictionary) = import_with_options(aff, dic, ImportOptions::tolerant()) {
        query(&dictionary);
    }
});
