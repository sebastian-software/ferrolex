//! Word lists as a source of suggestions.

/// A dictionary that can list its words, so that similar ones can be suggested.
///
/// The simplest implementation passes all of its words on. Large word lists can leave out
/// most of them with a [`crate::CandidateIndex`].
pub trait CandidateSource: Send + Sync {
    /// Calls `visitor` with every word that is at most `max_distance` edits away from `word`,
    /// in any order.
    ///
    /// An edit inserts, deletes, or replaces a character, or swaps two neighbors. Upper and
    /// lower case count as equal. For that, [`char::to_lowercase`] converts both words
    /// character by character, which can make them longer: `İ` becomes two characters.
    ///
    /// Other words do no harm, because the caller checks the distance. Words with more than
    /// 64 lowercase characters are never suggested and can be left out. The same is true for
    /// all words if `word` is empty or that long. The limit does not depend on the case in
    /// which a word is suggested, where `ß` can become `SS`.
    ///
    /// It is fine to hold a lock during the search: `visitor` does not use the dictionary.
    fn visit_candidates(
        &self,
        word: &str,
        max_distance: usize,
        visitor: &mut dyn FnMut(Candidate<'_>),
    );
}

/// A word that can be suggested.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Candidate<'word> {
    /// The word as the dictionary spells it.
    pub word: &'word str,
    /// How often the word occurs, if that is known. The more frequent one of two equally
    /// similar words is suggested first.
    pub frequency: Option<u64>,
}

impl<'word> Candidate<'word> {
    /// Creates a candidate without a frequency.
    #[must_use]
    pub const fn new(word: &'word str) -> Self {
        Self {
            word,
            frequency: None,
        }
    }

    /// Sets how often the word occurs.
    #[must_use]
    pub const fn with_frequency(mut self, frequency: Option<u64>) -> Self {
        self.frequency = frequency;
        self
    }
}
