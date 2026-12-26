//! Similar words from word lists.

use std::cmp::Reverse;
use std::collections::HashSet;

use ferrolex_core::{Candidate, Dictionary};

/// The largest accepted distance between a misspelled word and a suggestion.
const MAX_DISTANCE: usize = 2;
/// Longer words get no suggestions and are not suggested.
const MAX_CHARS: usize = 64;

/// A word that is similar to a misspelled word.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct SimilarWord {
    pub(crate) word: String,
    /// The number of edits when case is ignored.
    pub(crate) distance: usize,
}

/// Finds the words of all word lists that are at most two edits away from a misspelled word.
///
/// They are unique and sorted by distance, then by frequency, then alphabetically.
/// Their case follows the misspelled word if the dictionary accepts them in that case.
pub(crate) fn similar_words(dictionary: &dyn Dictionary, misspelled: &str) -> Vec<SimilarWord> {
    let mut query = Vec::new();
    if misspelled.is_empty() || !lowercase_into(misspelled, &mut query) {
        return Vec::new();
    }
    let Some(source) = dictionary.as_candidate_source() else {
        return Vec::new();
    };
    let case = Case::of(misspelled);
    let mut candidate_chars = Vec::new();
    let mut edit_distance = EditDistance::default();
    let mut found = Vec::new();
    source.visit_candidates(misspelled, MAX_DISTANCE, &mut |candidate| {
        let Candidate {
            word, frequency, ..
        } = candidate;
        if lowercase_into(word, &mut candidate_chars)
            && let Some(distance) = edit_distance.within_maximum(&query, &candidate_chars)
        {
            found.push((distance, Reverse(frequency), word.to_owned()));
        }
    });
    for (_, _, word) in &mut found {
        // "Nato" has to become "NATO" if there is no "Nato": it is not correct.
        let recased = case.apply(word);
        if recased != *word && dictionary.contains(&recased) {
            *word = recased;
        }
    }
    found.retain(|(_, _, word)| word != misspelled);
    found.sort_unstable();
    let mut seen = HashSet::new();
    found.retain(|(_, _, word)| seen.insert(word.clone()));
    found
        .into_iter()
        .map(|(distance, _, word)| SimilarWord { word, distance })
        .collect()
}

/// How a misspelled word is capitalized.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Case {
    Upper,
    Title,
    Other,
}

impl Case {
    fn of(word: &str) -> Self {
        let mut chars = word.chars();
        if word.chars().all(char::is_uppercase) {
            Self::Upper
        } else if chars.next().is_some_and(char::is_uppercase) && chars.all(char::is_lowercase) {
            Self::Title
        } else {
            Self::Other
        }
    }

    fn apply(self, word: &str) -> String {
        match self {
            Self::Upper => word.to_uppercase(),
            Self::Title => {
                let mut chars = word.chars();
                let first = chars.next().into_iter().flat_map(char::to_uppercase);
                first.chain(chars.flat_map(char::to_lowercase)).collect()
            }
            Self::Other => word.to_owned(),
        }
    }
}

/// Writes a word in lower case into `chars`. Returns `false` if it is too long.
fn lowercase_into(word: &str, chars: &mut Vec<char>) -> bool {
    chars.clear();
    chars.extend(
        word.chars()
            .flat_map(char::to_lowercase)
            .take(MAX_CHARS + 1),
    );
    chars.len() <= MAX_CHARS
}

/// Counts the insertions, deletions, substitutions, and swaps of neighbors between
/// two words. No part of a word is changed twice (optimal string alignment).
#[derive(Default)]
struct EditDistance {
    // The last three rows of the matrix.
    before_previous: Vec<usize>,
    previous: Vec<usize>,
    current: Vec<usize>,
}

impl EditDistance {
    /// Returns the distance if it is not larger than [`MAX_DISTANCE`].
    fn within_maximum(&mut self, left: &[char], right: &[char]) -> Option<usize> {
        if left.len().abs_diff(right.len()) > MAX_DISTANCE {
            return None;
        }
        self.previous.clear();
        self.previous.extend(0..=right.len());
        for (row, &left_char) in left.iter().enumerate() {
            self.current.clear();
            self.current.push(row + 1);
            for (column, &right_char) in right.iter().enumerate() {
                let substitution = self.previous[column] + usize::from(left_char != right_char);
                let mut distance = substitution
                    .min(self.previous[column + 1] + 1)
                    .min(self.current[column] + 1);
                if row > 0
                    && column > 0
                    && left_char == right[column - 1]
                    && left[row - 1] == right_char
                {
                    distance = distance.min(self.before_previous[column - 1] + 1);
                }
                self.current.push(distance);
            }
            std::mem::swap(&mut self.before_previous, &mut self.previous);
            std::mem::swap(&mut self.previous, &mut self.current);
        }
        Some(self.previous[right.len()]).filter(|&distance| distance <= MAX_DISTANCE)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::{EditDistance, MAX_CHARS, similar_words};
    use ferrolex_core::{Candidate, CandidateSource, Dictionary, WordList};
    use proptest::prelude::*;

    /// Lists words in the given order, with their frequency. Like a dictionary that can
    /// change, it is locked while it is in use.
    #[derive(Debug)]
    struct Candidates<'words>(Mutex<&'words [(&'words str, Option<u64>)]>);

    impl Dictionary for Candidates<'_> {
        fn contains(&self, word: &str) -> bool {
            let words = self.0.try_lock().expect("the search is over");
            words.iter().any(|(known, _)| *known == word)
        }

        fn as_candidate_source(&self) -> Option<&dyn CandidateSource> {
            Some(self)
        }
    }

    impl CandidateSource for Candidates<'_> {
        fn visit_candidates(
            &self,
            _word: &str,
            _max_distance: usize,
            visitor: &mut dyn FnMut(Candidate<'_>),
        ) {
            for &(word, frequency) in *self.0.lock().expect("nothing has failed") {
                visitor(Candidate::new(word).with_frequency(frequency));
            }
        }
    }

    fn find(words: &[&str], misspelled: &str) -> Vec<String> {
        let words = WordList::new(words).expect("valid words");
        similar_words(&words, misspelled)
            .into_iter()
            .map(|similar| similar.word)
            .collect()
    }

    fn distance(left: &str, right: &str) -> Option<usize> {
        let left: Vec<_> = left.chars().collect();
        let right: Vec<_> = right.chars().collect();
        EditDistance::default().within_maximum(&left, &right)
    }

    #[test]
    fn counts_edits() {
        assert_eq!(distance("", ""), Some(0));
        assert_eq!(distance("word", "word"), Some(0));
        assert_eq!(distance("wrd", "word"), Some(1));
        assert_eq!(distance("woord", "word"), Some(1));
        assert_eq!(distance("ward", "word"), Some(1));
        assert_eq!(distance("wrod", "word"), Some(1));
        assert_eq!(distance("wro", "word"), Some(2));
        assert_eq!(distance("ca", "abc"), None);
        assert_eq!(distance("", "abc"), None);
    }

    #[test]
    fn closer_words_come_first() {
        assert_eq!(find(&["cat", "coat", "cut"], "cot"), ["cat", "coat", "cut"]);
        assert_eq!(find(&["ward", "word", "zebra"], "wrod"), ["word", "ward"]);
    }

    #[test]
    fn frequent_words_come_first_at_the_same_distance() {
        let words = [("cat", Some(1)), ("cit", None), ("cut", Some(100))];
        let source = Candidates(Mutex::new(&words));
        for misspelled in ["cot", "Cot"] {
            let words: Vec<_> = similar_words(&source, misspelled)
                .into_iter()
                .map(|similar| similar.word)
                .collect();
            assert_eq!(words, ["cut", "cat", "cit"]);
        }
    }

    #[test]
    fn suggestions_have_the_case_of_the_misspelled_word() {
        assert_eq!(find(&["word"], "wrod"), ["word"]);
        assert_eq!(find(&["Word", "word"], "Wrod"), ["Word"]);
        assert_eq!(find(&["WORD", "word"], "WROD"), ["WORD"]);
    }

    #[test]
    fn stored_case_is_kept_if_the_list_has_no_word_in_the_other_case() {
        assert_eq!(find(&["NATO", "iPhone"], "Nato"), ["NATO"]);
        assert_eq!(find(&["NATO", "iPhone"], "Iphone"), ["iPhone"]);
        assert_eq!(find(&["hello"], "HELLOO"), ["hello"]);
    }

    #[test]
    fn the_word_itself_is_not_suggested() {
        assert_eq!(find(&["Hello"], "Hello"), [""; 0]);
        assert_eq!(find(&["hallo", "hello"], "hello"), ["hallo"]);
    }

    #[test]
    fn empty_and_very_long_words_get_no_suggestions() {
        assert_eq!(find(&["a"], ""), [""; 0]);
        let long = "a".repeat(MAX_CHARS + 1);
        assert_eq!(find(&[&long, &long[1..]], &long), [""; 0]);
        // The dot of the lower-case letter counts as a character of its own.
        assert_eq!(find(&["word"], &"İ".repeat(MAX_CHARS)), [""; 0]);
    }

    proptest! {
        #[test]
        fn all_words_within_two_edits_are_found(
            words in proptest::collection::btree_set("[a-c]{1,5}", 1..24),
            misspelled in "[a-c]{1,5}",
        ) {
            let list = words.iter().map(String::as_str).collect::<Vec<_>>();
            let mut found = find(&list, &misspelled);
            found.sort_unstable();
            let expected: Vec<_> = words
                .iter()
                .filter(|word| **word != misspelled && distance(&misspelled, word).is_some())
                .cloned()
                .collect();
            prop_assert_eq!(found, expected);
        }
    }
}
