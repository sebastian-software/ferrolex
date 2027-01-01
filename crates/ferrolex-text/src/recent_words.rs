//! Remembers which words a dictionary accepts, because most words of a text occur again.

use std::hash::BuildHasher;

use ferrolex_core::{Dictionary, contains_normalized};
use rustc_hash::FxBuildHasher;

/// Enough for most repetitions. They take up 512 KiB, which fits into the second-level cache
/// of many processors.
const MAX_PLACES: usize = 16_384;

/// For each place, how long the text has to be. So the places take up at most twice as much
/// memory as the text.
const BYTES_PER_PLACE: usize = 32;

/// Shorter texts repeat too few words.
const MIN_TEXT_LENGTH: usize = 1024;

/// The answers of a dictionary for the last words of a text.
///
/// The hash of a word determines its only place, and a new word replaces the one that is
/// there. So a text can neither take up much memory nor make the search slow, whatever
/// its words are.
#[derive(Clone, Debug)]
pub(crate) struct RecentWords<'text> {
    /// The length is a power of two, or zero.
    places: Box<[Answer<'text>]>,
}

#[derive(Clone, Copy, Debug)]
struct Answer<'text> {
    /// Empty if there is no answer yet.
    word: &'text str,
    /// The state of the dictionary that gave the answer.
    revision: u64,
    is_accepted: bool,
}

impl<'text> RecentWords<'text> {
    pub(crate) fn for_text(text: &str) -> Self {
        let count = if text.len() < MIN_TEXT_LENGTH {
            0
        } else {
            (text.len() / BYTES_PER_PLACE)
                .next_power_of_two()
                .min(MAX_PLACES)
        };
        let unknown = Answer {
            word: "",
            revision: 0,
            is_accepted: false,
        };
        Self {
            places: vec![unknown; count].into_boxed_slice(),
        }
    }

    /// Returns the same as [`contains_normalized`].
    pub(crate) fn is_accepted(&mut self, dictionary: &dyn Dictionary, word: &'text str) -> bool {
        let Some(last_place) = self.places.len().checked_sub(1) else {
            return contains_normalized(dictionary, word);
        };
        let Some(revision) = dictionary.revision() else {
            return contains_normalized(dictionary, word);
        };
        let place = FxBuildHasher.hash_one(word) & last_place as u64;
        let answer = &mut self.places[usize::try_from(place).expect("the place exists")];
        // The revision was read before the lookup. If the dictionary changes in between,
        // the answer belongs to an old revision and is not used again.
        if answer.word != word || answer.revision != revision {
            *answer = Answer {
                word,
                revision,
                is_accepted: contains_normalized(dictionary, word),
            };
        }
        answer.is_accepted
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use ferrolex_core::{Checker, Normalization, UserDictionary, WordList};

    use super::*;
    use crate::check_text;

    #[derive(Debug, Default)]
    struct CountingDictionary {
        lookups: AtomicUsize,
        revision: Option<u64>,
    }

    impl Dictionary for CountingDictionary {
        fn contains(&self, word: &str) -> bool {
            self.lookups.fetch_add(1, Ordering::Relaxed);
            word == "known" || word == "well-known"
        }

        fn revision(&self) -> Option<u64> {
            self.revision
        }
    }

    #[test]
    fn takes_up_little_memory() {
        for (length, places) in [
            (0, 0),
            (MIN_TEXT_LENGTH - 1, 0),
            (MIN_TEXT_LENGTH, 32),
            (100_000, 4096),
            (10_000_000, MAX_PLACES),
        ] {
            let text = "a".repeat(length);
            let recent_words = RecentWords::for_text(&text);
            assert_eq!(recent_words.places.len(), places, "{length}");
            assert!(size_of_val(&*recent_words.places) <= 2 * length);
        }
    }

    #[test]
    fn asks_for_repeated_words_only_once() {
        let text = "known typo well-known ".repeat(100);
        for (revision, lookups) in [(Some(7), 3), (None, 300)] {
            let dictionary = CountingDictionary {
                revision,
                ..CountingDictionary::default()
            };
            assert_eq!(check_text(&dictionary, &text).count(), 100);
            assert_eq!(dictionary.lookups.load(Ordering::Relaxed), lookups);
        }
    }

    #[test]
    fn notices_changes_of_the_dictionary() {
        let user_words = Arc::new(UserDictionary::new(Normalization::Exact));
        let checker = Checker::builder()
            .dictionary(WordList::new(["known"]).expect("the word is valid"))
            .dictionary(Arc::clone(&user_words))
            .build();
        let text = "known typo ".repeat(100);
        let mut misspellings = check_text(&checker, &text);

        assert_eq!(misspellings.by_ref().take(10).count(), 10);
        user_words.insert("typo").expect("the word is valid");
        let mut rest = misspellings.clone();
        assert!(misspellings.next().is_none());

        // The clone has not looked at the text after the change yet.
        assert!(user_words.remove("typo"));
        assert_eq!(rest.by_ref().count(), 90);
    }

    #[test]
    fn words_can_take_the_place_of_others() {
        // There are more words than places.
        let words: Vec<_> = (0..MAX_PLACES * 5 / 4).map(letters).collect();
        let known = words.iter().step_by(2).map(String::as_str);
        let dictionary = WordList::new(known).expect("the words are valid");
        let text = words.join(" ").repeat(2);

        let expected = contains_all(&dictionary, &text);
        let found: Vec<_> = check_text(&dictionary, &text)
            .map(|misspelling| misspelling.word())
            .collect();
        assert_eq!(found, expected);
    }

    /// The words of the text that the dictionary does not have.
    fn contains_all<'text>(dictionary: &WordList, text: &'text str) -> Vec<&'text str> {
        text.split(' ')
            .filter(|word| !dictionary.contains(word))
            .collect()
    }

    /// A different word for each number.
    fn letters(mut number: usize) -> String {
        let mut word = String::from("w");
        while number > 0 {
            word.extend(char::from_digit(
                u32::try_from(number % 16).unwrap() + 10,
                36,
            ));
            number /= 16;
        }
        word
    }
}
