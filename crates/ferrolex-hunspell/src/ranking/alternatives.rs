//! Bounded spelling alternatives for contextual dictionary bundles.
use super::{Hunspell, HunspellDictionary};
use crate::timeout::TimeLimit;
use std::time::Duration;

pub(super) fn add(
    dictionary: &HunspellDictionary,
    model: &ferrolex_suggest::LearnedRanker,
    typo: &str,
    words: &mut Vec<String>,
    remaining: Option<Duration>,
) {
    let limit = TimeLimit::new(remaining);
    let checker = Hunspell::for_suggestions(
        &dictionary.dictionary,
        &limit,
        dictionary.suggester_cache.compound_starts(),
    );
    model.alternatives(typo, |word| {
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
        let mut model = ferrolex_suggest::LearnedRanker::from_tsv(
            "ferrolex-errors-v2\tfr\n0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0\t0",
        )
        .unwrap();
        assert!(model.load_rules("fr_FR", "ferrolex-rules-v1\tfr_FR\ngenerate\tals\taux"));
        let mut words = Vec::new();
        for typo in ["journals", "journals", "chevals", "animals"] {
            super::add(&dictionary, &model, typo, &mut words, None);
        }
        assert_eq!(words, ["journaux"]);
    }
}
