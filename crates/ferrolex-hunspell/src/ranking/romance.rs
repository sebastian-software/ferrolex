//! Bounded spelling alternatives for contextual Spanish and French bundles.
use super::{Hunspell, HunspellDictionary};
use crate::timeout::TimeLimit;
use std::time::Duration;

fn alternatives(locale: &str, typo: &str, mut emit: impl FnMut(String)) {
    let endings: &[(&str, &str)] = match locale {
        "fr_FR" => &[
            ("als", "aux"),
            ("aux", "ots"),
            ("quet", "cket"),
            ("quets", "ckets"),
        ],
        "es_ES" => &[("dució", "dujo"), ("ducieron", "dujeron")],
        _ => return,
    };
    for &(from, to) in endings {
        if let Some(stem) = typo.strip_suffix(from)
            && !stem.is_empty()
        {
            emit(format!("{stem}{to}"));
        }
    }
}

pub(super) fn add(
    dictionary: &HunspellDictionary,
    locale: &str,
    typo: &str,
    words: &mut Vec<String>,
    remaining: Option<Duration>,
) {
    if !matches!(locale, "es_ES" | "fr_FR") {
        return;
    }
    let limit = TimeLimit::new(remaining);
    let checker = Hunspell::for_suggestions(
        &dictionary.dictionary,
        &limit,
        dictionary.suggester_cache.compound_starts(),
    );
    alternatives(locale, typo, |word| {
        if words.len() < 24
            && !words.contains(&word)
            && checker.spell(&word.chars().collect::<Vec<_>>()) == Ok(true)
        {
            words.push(word);
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn endings_respect_suggestion_flags_and_do_not_duplicate_words() {
        let dictionary =
            crate::import(b"SET UTF-8\nNOSUGGEST !\n", b"2\njournaux\nchevaux/!\n").unwrap();
        let mut words = Vec::new();
        for typo in ["journals", "journals", "chevals", "animals"] {
            super::add(&dictionary, "fr_FR", typo, &mut words, None);
        }
        assert_eq!(words, ["journaux"]);
    }
}
