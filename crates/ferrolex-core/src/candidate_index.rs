//! Finds the words of a list that can be similar to another word.

use std::fmt;

/// Longer words get no suggestions and are not suggested.
const MAX_CHARS: usize = 64;

/// An index for word lists that implement [`crate::CandidateSource`].
///
/// It keeps the positions of the words, but no copies. The number of characters and the
/// set of characters are enough to leave most of the words out.
///
/// ```
/// use ferrolex_core::CandidateIndex;
///
/// let index = CandidateIndex::new(["apple", "word", "words"]);
/// assert_eq!(index.similar_to("wrod", 1).collect::<Vec<_>>(), [1, 2]);
/// ```
#[derive(Clone, Default)]
pub struct CandidateIndex {
    /// The words with each number of characters.
    by_length: Vec<Vec<Entry>>,
}

impl fmt::Debug for CandidateIndex {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let words: usize = self.by_length.iter().map(Vec::len).sum();
        formatter
            .debug_struct("CandidateIndex")
            .field("words", &words)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy)]
struct Entry {
    characters: CharacterSet,
    position: usize,
}

impl CandidateIndex {
    /// Creates an index for words. Their positions count from zero.
    ///
    /// Empty words and those with more than 64 lowercase characters have a position, but are
    /// never found.
    #[must_use]
    pub fn new<'word>(words: impl IntoIterator<Item = &'word str>) -> Self {
        let mut by_length = Vec::new();
        for (position, word) in words.into_iter().enumerate() {
            if let Some((length, characters)) = summarize(word) {
                if by_length.len() <= length {
                    by_length.resize_with(length + 1, Vec::new);
                }
                by_length[length].push(Entry {
                    characters,
                    position,
                });
            }
        }
        Self { by_length }
    }

    /// Returns the positions of all words that are at most `max_distance` edits away from
    /// `word`, and of some others.
    ///
    /// Edits are counted as in [`crate::CandidateSource::visit_candidates`]. There are no
    /// similar words if `word` is empty or has more than 64 lowercase characters.
    pub fn similar_to(&self, word: &str, max_distance: usize) -> impl Iterator<Item = usize> {
        let (length, characters) = summarize(word).unwrap_or_default();
        let lengths = if length == 0 {
            0..0
        } else {
            let end = length.saturating_add(max_distance).saturating_add(1);
            length.saturating_sub(max_distance)..end.min(self.by_length.len())
        };
        self.by_length
            .get(lengths)
            .unwrap_or_default()
            .iter()
            .flatten()
            .filter(move |entry| characters.is_within(entry.characters, max_distance))
            .map(|entry| entry.position)
    }
}

/// Returns the number of lowercase characters and their set, unless the word is empty or
/// too long.
fn summarize(word: &str) -> Option<(usize, CharacterSet)> {
    let mut length = 0;
    let mut characters = CharacterSet::default();
    for character in word.chars().flat_map(char::to_lowercase) {
        if length == MAX_CHARS {
            return None;
        }
        length += 1;
        characters.insert(character);
    }
    (length > 0).then_some((length, characters))
}

/// A set of characters in which some of them share a place.
///
/// The letters of an alphabet are close together in Unicode, so they have different places.
#[derive(Clone, Copy, Default)]
struct CharacterSet(u64);

impl CharacterSet {
    fn insert(&mut self, character: char) {
        self.0 |= 1 << (u32::from(character) % u64::BITS);
    }

    /// Whether so few edits can be enough to turn words with these characters into each other.
    ///
    /// One edit removes at most one character of the first word and adds at most one of the
    /// second. Characters that share a place can only hide a difference.
    const fn is_within(self, other: Self, max_distance: usize) -> bool {
        (self.0 & !other.0).count_ones() as usize <= max_distance
            && (other.0 & !self.0).count_ones() as usize <= max_distance
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::CandidateIndex;

    fn similar(words: &[&str], word: &str, max_distance: usize) -> Vec<usize> {
        let index = CandidateIndex::new(words.iter().copied());
        index.similar_to(word, max_distance).collect()
    }

    /// Changes a word with one edit per number.
    fn edit(word: &str, edits: &[(usize, char)]) -> String {
        let mut characters: Vec<_> = word.chars().collect();
        for &(number, character) in edits {
            let position = number / 4 % (characters.len() + 1);
            match number % 4 {
                0 => characters.insert(position, character),
                1 if position < characters.len() => characters[position] = character,
                2 if position < characters.len() => _ = characters.remove(position),
                3 if position + 1 < characters.len() => characters.swap(position, position + 1),
                _ => {}
            }
        }
        characters.into_iter().collect()
    }

    proptest! {
        #[test]
        fn similar_words_are_never_missing(
            word in "[a-eäß東京и]{1,12}",
            edits in prop::collection::vec((any::<usize>(), "[a-eäß東京и]"), 0..=3),
        ) {
            let edits: Vec<_> = edits
                .iter()
                .map(|(number, character)| (*number, character.chars().next().unwrap_or('a')))
                .collect();
            let edited = edit(&word, &edits);
            prop_assume!(!edited.is_empty());
            prop_assert_eq!(similar(&[&word], &edited, edits.len()), [0]);
            prop_assert_eq!(similar(&[&edited], &word, edits.len()), [0]);
        }
    }

    #[test]
    fn leaves_out_words_that_are_too_different() {
        let words = ["word", "Word", "words", "wordings", "sword", "wxyz", "abcd"];
        assert_eq!(similar(&words, "WORD", 0), [0, 1]);
        assert_eq!(similar(&words, "word", 1), [0, 1, 2, 4]);
        assert_eq!(similar(&words, "word", usize::MAX).len(), words.len());
        assert_eq!(similar(&[], "word", 2), []);
    }

    #[test]
    fn never_finds_empty_and_very_long_words() {
        let longest = "x".repeat(64);
        let too_long = "x".repeat(65);
        let words = ["", &longest, &too_long];
        assert_eq!(similar(&words, "a", 2), []);
        assert_eq!(similar(&words, "", 100), []);
        assert_eq!(similar(&words, &longest, 1), [1]);
        assert_eq!(similar(&words, &too_long, 1), []);
        // In lower case, each of these letters is two characters.
        let expanding = "İ".repeat(33);
        assert_eq!(similar(&[&expanding], &expanding, 0), []);
    }
}
