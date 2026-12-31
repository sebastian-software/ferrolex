//! Phrases that were written as one word.
//!
//! Hunspell only looks for them if it finds nothing better, and does not change the case of
//! their words.
use super::engine::HunspellDictionary;
use super::{Derivations, Dictionary, pairs::Pairs};
use rustc_hash::FxHashMap;

/// Words that are not in the frequency table need at least this many letters. Shorter ones
/// are often correct by accident, while most of the long ones are compounds.
const LEAST_UNKNOWN: usize = 7;

/// Words with up to three letters need this frequency. Rarer ones are often endings.
const LEAST_COUNT: u64 = 30;

/// German words before nouns, without those that are also common before verbs.
const BEFORE_NOUNS: [&str; 19] = [
    "der", "die", "den", "dem", "des", "im", "am", "zum", "zur", "vom", "beim", "ins", "ans",
    "kein", "mein", "dein", "unser", "manch", "welch",
];

/// The same for words that also have an ending.
const STEMS_BEFORE_NOUNS: [&str; 12] = [
    "dies", "jed", "jen", "kein", "mein", "dein", "sein", "ihr", "unser", "ein", "manch", "welch",
];

/// German words that are common before verbs.
const BEFORE_VERBS: [&str; 18] = [
    "ich", "du", "er", "sie", "es", "wir", "ihr", "man", "mich", "dich", "sich", "uns", "euch",
    "mir", "dir", "ihm", "ihn", "nicht",
];

/// How often a word follows these words tells whether it mostly is a German noun or not.
const SIGNS_OF_NOUNS: [&str; 6] = ["der", "die", "den", "dem", "eine", "keine"];
const SIGNS_OF_VERBS: [&str; 7] = ["ich", "du", "er", "wir", "sie", "zu", "nicht"];

fn is_before_noun(word: &str) -> bool {
    let has_ending = |ending: &str| {
        let stem = word.strip_suffix(ending);
        stem.is_some_and(|stem| STEMS_BEFORE_NOUNS.contains(&stem))
    };
    BEFORE_NOUNS.contains(&word) || ["e", "en", "em", "er", "es"].into_iter().any(has_ending)
}

/// The word with a capital initial instead of a small one, or the other way around.
fn with_other_initial(word: &[char]) -> Vec<char> {
    let initial = word[0];
    let mut variants = initial.to_lowercase().chain(initial.to_uppercase());
    let other = variants.find(|&c| c != initial).unwrap_or(initial);
    [&[other], &word[1..]].concat()
}

/// A correct word.
struct Word {
    /// Whether it is a name or a German noun, which always have a capital initial.
    is_name: bool,
    /// Whether it only is a form of a dictionary entry.
    is_form: bool,
}

pub(super) struct Phrases<'a> {
    pub(super) dictionary: &'a HunspellDictionary,
    pub(super) counts: &'a FxHashMap<&'a str, u64>,
    pub(super) pairs: Option<&'a Pairs>,
    pub(super) is_german: bool,
}

impl Phrases<'_> {
    /// Adds phrases that differ from the word in a space, and in the initials of their words.
    pub(super) fn add(&self, typo: &[char], words: &mut Vec<String>) {
        let lower: String = typo.iter().flat_map(|c| c.to_lowercase()).collect();
        if lower.chars().count() != typo.len() {
            return;
        }
        let mut derivations = None;
        for (index, (offset, _)) in lower.char_indices().enumerate().skip(1) {
            let (first, second) = typo.split_at(index);
            let keys = lower.split_at(offset);
            let is_break = first[index - 1].is_lowercase() && second[0].is_uppercase();
            if !is_break && !self.is_plausible(keys, (first.len(), second.len())) {
                continue;
            }
            let derivations =
                derivations.get_or_insert_with(|| super::derivations(self.dictionary));
            // Most of the splits fail here, and the second word often is the shorter one.
            let ends = self.second_words(derivations, second, keys);
            if ends.is_empty() {
                continue;
            }
            let Some(mut phrase) = self.first_word(derivations, first) else {
                continue;
            };
            phrase.push(' ');
            let phrases = ends.iter().map(|end| phrase.iter().chain(end).collect());
            let phrases: Vec<String> = phrases.collect();
            // Hunspell might have found the phrase in another case. Put the likely one there.
            let position = words.iter().position(|word| {
                let letters = word.chars().flat_map(char::to_lowercase);
                letters.eq(keys.0.chars().chain([' ']).chain(keys.1.chars()))
            });
            if let Some(position) = position {
                match words.iter().position(|word| *word == phrases[0]) {
                    Some(other) => words.swap(position, other),
                    None => words[position].clone_from(&phrases[0]),
                }
            }
            for phrase in phrases {
                if !words.contains(&phrase) {
                    words.push(phrase);
                }
            }
        }
    }

    /// Quickly rejects most splits. The keys are in lower case.
    fn is_plausible(&self, keys: (&str, &str), lengths: (usize, usize)) -> bool {
        let counts = (self.counts.get(keys.0), self.counts.get(keys.1));
        let is_common = |count: u64, length| length > 3 || length > 1 && count >= LEAST_COUNT;
        match counts {
            (Some(&first), Some(&second)) => {
                is_common(first, lengths.0) && is_common(second, lengths.1)
                    || self
                        .pairs
                        .is_some_and(|pairs| pairs.count(keys.0, keys.1) > 0)
            }
            (Some(&first), None) => is_common(first, lengths.0) && lengths.1 >= LEAST_UNKNOWN,
            (None, Some(&second)) => is_common(second, lengths.1) && lengths.0 >= LEAST_UNKNOWN,
            (None, None) => false,
        }
    }

    /// Whether the second word probably is a German noun although it also is another word.
    fn is_noun(&self, (first, second): (&str, &str), is_form: bool) -> bool {
        if is_before_noun(first) {
            true
        } else if BEFORE_VERBS.contains(&first) {
            false
        } else if first == "zu" {
            // The infinitives are dictionary entries.
            is_form
        } else {
            let Some(pairs) = self.pairs else {
                return false;
            };
            let count = |signs: &[&str]| -> u64 {
                let counts = signs.iter().map(|sign| pairs.count(sign, second));
                counts.map(u64::from).sum()
            };
            count(&SIGNS_OF_NOUNS) > count(&SIGNS_OF_VERBS)
        }
    }

    /// Looks up a word that can be suggested.
    fn look_up(&self, derivations: &mut Derivations<'_>, word: &[char]) -> Option<Word> {
        // The small letter is a word on its own as well, but hardly in a phrase.
        if !self.is_german && word == ['i'] {
            return None;
        }
        let dictionary: &Dictionary = &self.dictionary.dictionary;
        let directives = &dictionary.directives;
        let excluded = [directives.no_suggest, directives.sub_standard];
        let is_excluded = |flags| {
            excluded
                .iter()
                .any(|&flag| dictionary.has_flag(flags, flag))
        };
        let parts = derivations.parts(&word.iter().collect::<String>());
        if parts.iter().any(|part| is_excluded(part.root.flag_set)) {
            return None;
        }
        let root = &parts.last()?.root;
        Some(Word {
            is_name: root.word[0].is_uppercase(),
            is_form: !root.affixes.is_empty(),
        })
    }

    /// The correct spelling of the first word, which can be a noun or a name.
    fn first_word(&self, derivations: &mut Derivations<'_>, typed: &[char]) -> Option<Vec<char>> {
        if self.look_up(derivations, typed).is_some() {
            return Some(typed.to_vec());
        }
        if !typed.iter().all(|c| c.is_lowercase()) {
            return None;
        }
        let title = with_other_initial(typed);
        self.look_up(derivations, &title).map(|_| title)
    }

    /// The correct spellings of the second word, the most likely one first.
    fn second_words(
        &self,
        derivations: &mut Derivations<'_>,
        typed: &[char],
        keys: (&str, &str),
    ) -> Vec<Vec<char>> {
        let other = with_other_initial(typed);
        let other_word = self.look_up(derivations, &other);
        let is_capital = typed[0].is_uppercase();
        // Most words with a capital initial are correct if they are correct without it.
        if other_word.is_none() && !is_capital && !self.counts.contains_key(keys.1) {
            return Vec::new();
        }
        let typed_word = self.look_up(derivations, typed);
        match (typed_word, other_word) {
            (Some(word), Some(_)) if is_capital && !word.is_name => vec![typed.to_vec(), other],
            (Some(word), Some(name)) if !is_capital && name.is_name => {
                if self.is_german && self.is_noun(keys, word.is_form) {
                    vec![other, typed.to_vec()]
                } else {
                    vec![typed.to_vec(), other]
                }
            }
            (Some(_), _) => vec![typed.to_vec()],
            (None, Some(_)) => vec![other],
            (None, None) => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import;

    const AFF: &str = "SET UTF-8\nNOSUGGEST !\nSUBSTANDARD ?\nCOMPOUNDFLAG C\nONLYINCOMPOUND O\n\
        SFX E Y 1\nSFX E n 0 en\nSFX S Y 1\nSFX S 0 n .\n";
    const DIC: &str = "27\nzum\njedes\nich\nviel\nzu\nam\nBeispiel\nMal\nmal\nEnde\nenden/E\nLeben\n\
        leben\nDampf/C\nSchiff/S\nschiff/CO\nHaus\nund\nmit\nMenschen\nmist/!\nshit/?\nI\ni\na\nlot\nen\n";

    /// All words that a phrase can have here, with their counts.
    const COUNTS: &str = "zum jedes ich viel zu am beispiel mal ende leben und mit menschen \
        mist shit i a lot was";

    fn add(is_german: bool, typo: &str, words: &[&str]) -> Vec<String> {
        let dictionary = import(AFF.as_bytes(), DIC.as_bytes()).expect("dictionary");
        let mut counts: FxHashMap<_, _> = COUNTS
            .split_whitespace()
            .map(|word| (word, LEAST_COUNT))
            .collect();
        counts.insert("en", LEAST_COUNT - 1);
        counts.insert("haus", 2);
        let header = format!("de\n# Source SHA-256: {}\n", "a".repeat(64));
        let rows = "a\tlot\t9\nder\tmal\t3\ndie\tmal\t3\nich\tleben\t5\nich\tmal\t5\nkeine\tleben\t5\n\
            zu\ten\t1\nzu\ti\t1\n";
        let pairs = format!("# ferrolex-pairs-v1 {header}{rows}");
        let frequencies = format!("# ferrolex-frequency-v1 {header}");
        let pairs = Pairs::load(pairs.as_bytes(), &frequencies, "de").expect("pairs");
        let phrases = Phrases {
            dictionary: &dictionary,
            counts: &counts,
            pairs: Some(&pairs),
            is_german,
        };
        let mut words: Vec<_> = words.iter().map(|&word| word.to_owned()).collect();
        phrases.add(&typo.chars().collect::<Vec<_>>(), &mut words);
        words
    }

    #[test]
    fn nouns_get_a_capital_initial() {
        for (typo, expected) in [
            ("zumbeispiel", &["zum Beispiel"][..]),
            ("Zumbeispiel", &["Zum Beispiel"]),
            ("menschenmit", &["Menschen mit"]),
            // The words before and the pair table tell whether it is a noun.
            ("jedesmal", &["jedes Mal", "jedes mal"]),
            ("jedesleben", &["jedes Leben", "jedes leben"]),
            ("amleben", &["am Leben", "am leben"]),
            ("ichmal", &["ich mal", "ich Mal"]),
            ("vielmal", &["viel Mal", "viel mal"]),
            ("vielleben", &["viel leben", "viel Leben"]),
            ("zuende", &["zu Ende", "zu ende"]),
            ("zuleben", &["zu leben", "zu Leben"]),
        ] {
            assert_eq!(add(true, typo, &[]), expected, "{typo}");
        }
        assert_eq!(add(false, "jedesmal", &[]), ["jedes mal", "jedes Mal"]);
    }

    #[test]
    fn a_capital_letter_shows_where_the_next_word_starts() {
        assert_eq!(add(true, "amHaus", &[]), ["am Haus"]);
        assert_eq!(add(true, "hausUnd", &[]), ["Haus Und", "Haus und"]);
        // No matter whether the words are common. Names keep their case.
        assert_eq!(add(true, "undSchiff", &[]), ["und Schiff"]);
        assert_eq!(add(true, "vielLeben", &[]), ["viel Leben"]);
        assert_eq!(add(true, "undschiff", &[]), [""; 0]);
        assert_eq!(add(true, "UNDSCHIFF", &[]), [""; 0]);
        assert_eq!(add(true, "zUmit", &[]), [""; 0]);
    }

    #[test]
    fn rare_words_need_to_be_long_or_known_neighbors() {
        for (typo, expected) in [
            ("mitdampfschiff", "mit Dampfschiff"),
            ("Dampfschiffmit", "Dampfschiff mit"),
            ("undschiffn", "und Schiffn"),
            ("Schiffnund", "Schiffn und"),
            // Four letters are enough if the word is in the table.
            ("mithaus", "mit Haus"),
            // The pair table has these.
            ("zuen", "zu en"),
            ("Alot", "A lot"),
        ] {
            assert_eq!(add(true, typo, &[]), [expected], "{typo}");
        }
        for typo in [
            "schiffund",
            "dampfschiffschiff",
            "mitdampfschifk",
            "Hausen",
            "amit",
            "alo",
        ] {
            assert!(add(true, typo, &[]).is_empty(), "{typo}");
        }
    }

    #[test]
    fn words_that_must_not_be_suggested_are_left_out() {
        for typo in ["ichmist", "mistmit", "vielshit", "vielShit"] {
            assert!(add(true, typo, &[]).is_empty(), "{typo}");
        }
    }

    #[test]
    fn the_english_pronoun_is_a_capital_letter() {
        assert_eq!(add(false, "zui", &[]), ["zu I"]);
        assert_eq!(add(true, "zui", &[]), ["zu i", "zu I"]);
    }

    #[test]
    fn the_likely_phrase_replaces_another_case() {
        let words = ["jede", "jedes mal", "jedes-mal"];
        let expected = ["jede", "jedes Mal", "jedes-mal", "jedes mal"];
        assert_eq!(add(true, "jedesmal", &words), expected);
        let words = ["jedes mal", "jede", "jedes Mal"];
        assert_eq!(
            add(true, "jedesmal", &words),
            ["jedes Mal", "jede", "jedes mal"]
        );
        let words = ["Jedes Mal", "Jedes mal"];
        assert_eq!(add(true, "Jedesmal", &words), words);
        assert_eq!(add(false, "zui", &["zu i"]), ["zu I"]);
    }

    #[test]
    fn letters_with_a_longer_small_form_are_not_split() {
        assert_eq!(add(true, "İmitmit", &[]), [""; 0]);
    }
}
