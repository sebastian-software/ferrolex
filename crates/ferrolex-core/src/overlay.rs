use std::borrow::Cow;
use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LockResult, PoisonError, RwLock};

use crate::lexicon::{text_entries, trim_entry};
use crate::{Candidate, CandidateSource, Dictionary, Normalization};

/// Why a [`UserDictionary`] cannot contain a word.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum UserWordError {
    /// There is nothing but whitespace.
    Empty,
    /// The word would get lost or change when the dictionary is saved. It begins
    /// or ends with whitespace or a byte order mark, begins with `#`, or contains
    /// a line break, at least in its normalized form.
    NotStorable,
}

impl fmt::Display for UserWordError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Empty => "the word is empty",
            Self::NotStorable => "a plain word list cannot store the word",
        })
    }
}

impl Error for UserWordError {}

/// A line of a saved [`UserDictionary`] that has no valid word.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UserDictionaryError {
    line: usize,
    source: UserWordError,
}

impl UserDictionaryError {
    /// Returns the one-based number of the line.
    #[must_use]
    pub fn line(&self) -> usize {
        self.line
    }

    /// Returns what is wrong with the word in this line.
    #[must_use]
    pub fn reason(&self) -> UserWordError {
        self.source
    }
}

impl fmt::Display for UserDictionaryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid word in line {}", self.line)
    }
}

impl Error for UserDictionaryError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.source)
    }
}

/// A small, mutable dictionary layer for user- or project-specific words.
///
/// Base dictionaries remain immutable. This overlay intentionally owns its
/// synchronization so that a shared [`std::sync::Arc`] can take effect in
/// concurrent checkers immediately without a global lock.
///
/// ```
/// use std::sync::Arc;
///
/// use ferrolex_core::{Checker, Normalization, UserDictionary, WordList};
///
/// let user_dictionary = Arc::new(UserDictionary::new(Normalization::Nfc));
/// let checker = Checker::builder()
///     .dictionary(WordList::new(["word"])?)
///     .dictionary(Arc::clone(&user_dictionary))
///     .build();
/// assert!(!checker.contains("ferrolex"));
/// user_dictionary.insert("ferrolex")?;
/// assert!(checker.contains("ferrolex"));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub struct UserDictionary {
    normalization: Normalization,
    words: RwLock<BTreeSet<Box<str>>>,
    /// How often the words have changed. It only grows after the change, so that nobody
    /// can take an old answer for a new one.
    changes: AtomicU64,
}

impl fmt::Debug for UserDictionary {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("UserDictionary")
            .field("len", &self.len())
            .field("normalization", &self.normalization)
            .finish_non_exhaustive()
    }
}

impl UserDictionary {
    /// Creates an empty user dictionary with an explicit normalization policy.
    #[must_use]
    pub fn new(normalization: Normalization) -> Self {
        Self {
            normalization,
            words: RwLock::new(BTreeSet::new()),
            changes: AtomicU64::new(0),
        }
    }

    /// Loads an overlay from the project's UTF-8 plain-word-list syntax.
    ///
    /// Blank lines and lines beginning with `#` are ignored, matching
    /// [`crate::WordList::from_text`]. The returned overlay is immediately
    /// available for concurrent updates and lookups.
    ///
    /// # Errors
    ///
    /// Returns an error with the number of the first line whose word
    /// [`Self::insert`] rejects.
    pub fn from_text(
        normalization: Normalization,
        text: &str,
    ) -> Result<Self, UserDictionaryError> {
        let words = text_entries(text)
            .map(|(line, word)| {
                stored_form(normalization, word)
                    .map(Box::from)
                    .map_err(|source| UserDictionaryError { line, source })
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            normalization,
            words: RwLock::new(words),
            changes: AtomicU64::new(0),
        })
    }

    /// Returns a deterministic snapshot of the current overlay entries.
    #[must_use]
    pub fn snapshot(&self) -> Vec<String> {
        recover_lock(self.words.read())
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    /// Serializes the current overlay as a deterministic UTF-8 word list.
    ///
    /// The output ends with a newline when non-empty, which makes it suitable
    /// for atomic replacement by a caller-owned persistence layer.
    /// [`Self::from_text`] reads exactly the same words from it.
    #[must_use]
    pub fn to_text(&self) -> String {
        let words = recover_lock(self.words.read());
        let mut text = String::new();
        for word in words.iter() {
            text.push_str(word);
            text.push('\n');
        }
        text
    }

    /// Adds `word` and returns whether it is new.
    ///
    /// # Errors
    ///
    /// Returns [`UserWordError::Empty`] when only whitespace was given, and
    /// [`UserWordError::NotStorable`] when [`Self::to_text`] could not
    /// represent the word.
    pub fn insert(&self, word: &str) -> Result<bool, UserWordError> {
        let word = stored_form(self.normalization, word)?;
        Ok(self.change(|words| words.insert(Box::from(word))))
    }

    /// Removes `word` and returns whether it existed.
    pub fn remove(&self, word: &str) -> bool {
        let word = self.normalization.normalize(word);
        self.change(|words| words.remove(word.as_ref()))
    }

    fn change(&self, apply: impl FnOnce(&mut BTreeSet<Box<str>>) -> bool) -> bool {
        let mut words = recover_lock(self.words.write());
        let has_changed = apply(&mut words);
        if has_changed {
            self.changes.fetch_add(1, Ordering::Release);
        }
        has_changed
    }

    /// Returns whether the overlay has this word after normalization.
    #[must_use]
    pub fn contains(&self, word: &str) -> bool {
        let word = self.normalization.normalize(word);
        recover_lock(self.words.read()).contains(word.as_ref())
    }

    /// Returns the number of words in this overlay.
    #[must_use]
    pub fn len(&self) -> usize {
        recover_lock(self.words.read()).len()
    }

    /// Returns whether this overlay has no words.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        recover_lock(self.words.read()).is_empty()
    }
}

/// Returns a word the way it is kept in memory and in a saved word list.
fn stored_form(normalization: Normalization, word: &str) -> Result<Cow<'_, str>, UserWordError> {
    if trim_entry(word).is_empty() {
        return Err(UserWordError::Empty);
    }
    let stored = normalization.normalize(word);
    let is_storable = [word, &stored].map(trim_entry) == [word, &stored]
        && !stored.starts_with('#')
        && !stored.contains(['\r', '\n']);
    is_storable
        .then_some(stored)
        .ok_or(UserWordError::NotStorable)
}

impl Dictionary for UserDictionary {
    fn contains(&self, word: &str) -> bool {
        self.contains(word)
    }

    fn revision(&self) -> Option<u64> {
        Some(self.changes.load(Ordering::Acquire))
    }

    fn as_candidate_source(&self) -> Option<&dyn CandidateSource> {
        Some(self)
    }
}

impl CandidateSource for UserDictionary {
    fn visit_candidates(
        &self,
        _word: &str,
        _max_distance: usize,
        visitor: &mut dyn FnMut(Candidate<'_>),
    ) {
        // The copy keeps the dictionary unlocked while the visitor works.
        for word in self.snapshot() {
            visitor(Candidate::new(&word));
        }
    }
}

fn recover_lock<T>(result: LockResult<T>) -> T {
    // A panic may poison a lock, but Rust has already restored the BTreeSet's
    // invariants during unwinding. The Dictionary trait cannot surface an
    // operational error, so a later lookup continues from that valid state.
    result.unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;
    use std::sync::Arc;
    use std::thread;

    use proptest::prelude::*;

    use crate::{Dictionary, Normalization, UserDictionary, UserWordError};

    const NORMALIZATIONS: [Normalization; 3] = [
        Normalization::Exact,
        Normalization::Nfc,
        Normalization::Nfkc,
    ];

    fn load(normalization: Normalization, text: &str) -> UserDictionary {
        UserDictionary::from_text(normalization, text).expect("the text has only valid words")
    }

    proptest! {
        /// The interesting characters are those that the syntax or the
        /// normalization treats specially.
        #[test]
        fn words_survive_saving_and_loading(
            words in prop::collection::vec("[a#＃ \u{a0}¨é\u{301}\u{feff}\u{2028}\r\n]{1,4}|\\PC{1,4}", 0..8),
        ) {
            for normalization in NORMALIZATIONS {
                let dictionary = UserDictionary::new(normalization);
                for word in &words {
                    if dictionary.insert(word).is_ok() {
                        prop_assert!(dictionary.contains(word));
                    }
                }
                let loaded = load(normalization, &dictionary.to_text());
                prop_assert_eq!(loaded.snapshot(), dictionary.snapshot());

                if let Ok(dictionary) = UserDictionary::from_text(normalization, &words.join("\n")) {
                    let loaded = load(normalization, &dictionary.to_text());
                    prop_assert_eq!(loaded.snapshot(), dictionary.snapshot());
                }
            }
        }
    }

    #[test]
    fn changes_are_immediately_visible_to_lookup() {
        let dictionary = UserDictionary::new(Normalization::Nfc);

        assert_eq!(dictionary.insert("café"), Ok(true));
        assert!(dictionary.contains("cafe\u{301}"));
        assert_eq!(dictionary.insert("café"), Ok(false));
        assert!(dictionary.remove("cafe\u{301}"));
        assert!(!dictionary.contains("café"));
        assert!(!dictionary.remove("café"));
    }

    #[test]
    fn only_changes_lead_to_a_new_revision() {
        let dictionary = UserDictionary::new(Normalization::Exact);
        let mut revisions = vec![dictionary.revision()];
        for (is_change, word) in [(true, "word"), (false, "word"), (false, "")] {
            assert_eq!(dictionary.insert(word).unwrap_or(false), is_change);
            revisions.push(dictionary.revision());
        }
        for is_change in [true, false] {
            assert_eq!(dictionary.remove("word"), is_change);
            revisions.push(dictionary.revision());
        }
        assert_eq!(revisions, [0, 1, 1, 1, 2, 2].map(Some));
    }

    #[test]
    fn rejects_empty_words() {
        let dictionary = UserDictionary::new(Normalization::Exact);

        for word in ["", " \t", "\u{feff}", "\r\n"] {
            assert_eq!(dictionary.insert(word), Err(UserWordError::Empty));
        }
    }

    #[test]
    fn rejects_words_that_saving_would_change() {
        let dictionary = UserDictionary::new(Normalization::Exact);
        for word in [
            "#hashtag",
            "multi\nline",
            "multi\rline",
            "line\n",
            " padded",
            "separated\u{2028}",
            "\u{feff}marked",
        ] {
            assert_eq!(dictionary.insert(word), Err(UserWordError::NotStorable));
            assert!(!dictionary.remove(word));
        }

        // NFKC turns these into `#hashtag` and into a space with a diaeresis.
        let dictionary = UserDictionary::new(Normalization::Nfkc);
        for word in ["＃hashtag", "¨"] {
            assert_eq!(dictionary.insert(word), Err(UserWordError::NotStorable));
        }
        assert!(dictionary.is_empty());
    }

    #[test]
    fn reports_the_line_of_a_word_that_saving_would_change() {
        let error = UserDictionary::from_text(Normalization::Nfkc, "# words\nfirst\n＃tag\n")
            .expect_err("the word would become a comment");

        assert_eq!(error.line(), 3);
        assert_eq!(error.reason(), UserWordError::NotStorable);
        assert_eq!(error.to_string(), "invalid word in line 3");
        assert_eq!(
            error.source().map(ToString::to_string).as_deref(),
            Some("a plain word list cannot store the word")
        );
        assert!(load(Normalization::Nfc, "＃tag\n").contains("＃tag"));
    }

    #[test]
    fn ignores_whitespace_around_the_words_of_a_list() {
        let dictionary = load(Normalization::Exact, "\u{feff}  padded  \r\n");

        assert_eq!(dictionary.to_text(), "padded\n");
    }

    #[test]
    fn supports_concurrent_updates_and_lookups() {
        let dictionary = Arc::new(UserDictionary::new(Normalization::Exact));

        thread::scope(|scope| {
            let writer = Arc::clone(&dictionary);
            scope.spawn(move || {
                writer.insert("shared").expect("word is valid");
            });
        });

        assert!(dictionary.contains("shared"));
    }

    #[test]
    fn round_trips_a_deterministic_persistent_word_list() {
        let dictionary = load(
            Normalization::Nfc,
            "\u{feff}# project vocabulary\n cafe\u{301}\n\nAlpha\n",
        );

        assert_eq!(dictionary.snapshot(), ["Alpha", "café"]);
        assert_eq!(dictionary.to_text(), "Alpha\ncafé\n");
        assert!(dictionary.contains("cafe\u{301}"));
    }
}
