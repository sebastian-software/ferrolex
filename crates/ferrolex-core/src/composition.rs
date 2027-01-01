use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::{Candidate, CandidateSource, Completeness, Dictionary, SuggestionSource, Suggestions};

/// A read-only composition of dictionaries.
///
/// A word is recognized when at least one constituent dictionary recognizes
/// it. An [`Arc`] shares a dictionary with other checkers. Suggestions come from all constituents that
/// provide candidates or suggestions of their own. The others are only used
/// for lookup.
#[derive(Clone, Debug, Default)]
pub struct Checker {
    dictionaries: Vec<Arc<dyn Dictionary>>,
}

impl Checker {
    /// Starts building an empty dictionary composition.
    pub fn builder() -> CheckerBuilder {
        CheckerBuilder::default()
    }

    /// Returns whether at least one dictionary recognizes `word`.
    #[must_use]
    pub fn contains(&self, word: &str) -> bool {
        self.dictionaries
            .iter()
            .any(|dictionary| dictionary.contains(word))
    }

    /// Returns the number of constituent dictionaries.
    #[must_use]
    pub fn dictionary_count(&self) -> usize {
        self.dictionaries.len()
    }

    fn candidate_sources(&self) -> impl Iterator<Item = &dyn CandidateSource> {
        self.dictionaries
            .iter()
            .filter_map(|dictionary| dictionary.as_candidate_source())
    }

    fn suggestion_sources(&self) -> impl Iterator<Item = &dyn SuggestionSource> {
        self.dictionaries
            .iter()
            .filter_map(|dictionary| dictionary.as_suggestion_source())
    }
}

impl Dictionary for Checker {
    fn contains(&self, word: &str) -> bool {
        self.contains(word)
    }

    fn revision(&self) -> Option<u64> {
        // No revision ever gets smaller, so the sum tells whether one of them grew.
        let mut dictionaries = self.dictionaries.iter();
        dictionaries.try_fold(0, |sum: u64, dictionary| {
            Some(sum.wrapping_add(dictionary.revision()?))
        })
    }

    fn as_candidate_source(&self) -> Option<&dyn CandidateSource> {
        self.candidate_sources().next().map(|_| self as _)
    }

    fn as_suggestion_source(&self) -> Option<&dyn SuggestionSource> {
        self.suggestion_sources().next().map(|_| self as _)
    }
}

impl SuggestionSource for Checker {
    fn uses_context(&self) -> bool {
        self.suggestion_sources()
            .any(SuggestionSource::uses_context)
    }

    /// Asks all dictionaries that have suggestions of their own.
    ///
    /// The result starts with the best suggestion of each dictionary, in the order
    /// in which they were added, followed by the second best, and so on. The
    /// dictionaries share the time limit.
    fn suggest_within(&self, word: &str, time_limit: Option<Duration>) -> Suggestions {
        self.suggest_with_context(word, None, None, time_limit)
    }

    fn suggest_with_context(
        &self,
        word: &str,
        previous: Option<&str>,
        next: Option<&str>,
        time_limit: Option<Duration>,
    ) -> Suggestions {
        // A limit beyond the range of the clock is no limit.
        let deadline = time_limit.and_then(|limit| Instant::now().checked_add(limit));
        let mut remaining_sources = u32::try_from(self.suggestion_sources().count())
            .expect("there are not that many dictionaries");
        let mut completeness = Completeness::Complete;
        let mut lists = Vec::new();
        for source in self.suggestion_sources() {
            // A slow dictionary must not use up the time of those after it.
            let share = deadline.map(|deadline| {
                deadline.saturating_duration_since(Instant::now()) / remaining_sources
            });
            remaining_sources -= 1;
            let suggestions = source.suggest_with_context(word, previous, next, share);
            if suggestions.completeness != Completeness::Complete {
                completeness = suggestions.completeness;
            }
            lists.push(suggestions.words);
        }
        Suggestions::new(alternate(lists), completeness)
    }
}

/// Merges lists by taking one word from each in turn. Duplicates are left out.
fn alternate(lists: Vec<Vec<String>>) -> Vec<String> {
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut words = Vec::new();
    while !lists.is_empty() {
        lists.retain_mut(|list| {
            let Some(word) = list.next() else {
                return false;
            };
            if !words.contains(&word) {
                words.push(word);
            }
            true
        });
    }
    words
}

impl CandidateSource for Checker {
    fn visit_candidates(
        &self,
        word: &str,
        max_distance: usize,
        visitor: &mut dyn FnMut(Candidate<'_>),
    ) {
        for source in self.candidate_sources() {
            source.visit_candidates(word, max_distance, visitor);
        }
    }
}

/// Builds an immutable [`Checker`] composition.
#[derive(Debug, Default)]
#[must_use]
pub struct CheckerBuilder {
    dictionaries: Vec<Arc<dyn Dictionary>>,
}

impl CheckerBuilder {
    /// Adds a dictionary, which can also be an [`Arc`] that the caller shares.
    pub fn dictionary(mut self, dictionary: impl Dictionary + 'static) -> Self {
        self.dictionaries.push(Arc::new(dictionary));
        self
    }

    /// Finishes the immutable composition.
    #[must_use]
    pub fn build(self) -> Checker {
        Checker {
            dictionaries: self.dictionaries,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    use crate::{
        CandidateSource, Checker, Completeness, Dictionary, Normalization, SuggestionSource,
        Suggestions, UserDictionary, WordList,
    };

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn recognizes_words_from_any_constituent_dictionary() {
        let natural_language =
            WordList::new(["authentication"]).expect("all test entries are non-empty");
        let technical = WordList::new(["OAuth"]).expect("all test entries are non-empty");
        let checker = Checker::builder()
            .dictionary(natural_language)
            .dictionary(technical)
            .build();

        assert_eq!(checker.dictionary_count(), 2);
        assert!(checker.contains("authentication"));
        assert!(checker.contains("OAuth"));
        assert!(!checker.contains("authentcation"));
    }

    #[test]
    fn has_a_new_revision_when_a_constituent_changes() {
        let words = WordList::new(["word"]).expect("all test entries are non-empty");
        let user_words = [(); 2].map(|()| Arc::new(UserDictionary::new(Normalization::Exact)));
        let mut builder = Checker::builder().dictionary(words);
        for dictionary in &user_words {
            builder = builder.dictionary(Arc::clone(dictionary));
        }
        let checker = builder.build();

        let mut last = checker.revision();
        for dictionary in &user_words {
            assert_eq!(checker.revision(), last);
            dictionary.insert("typo").expect("the word is valid");
            assert!(checker.revision() > last);
            last = checker.revision();
        }
        assert!(user_words[0].remove("typo"));
        assert!(checker.revision() > last);
    }

    #[test]
    fn has_no_revision_if_a_constituent_has_none() {
        #[derive(Debug)]
        struct Untracked;
        impl Dictionary for Untracked {
            fn contains(&self, _word: &str) -> bool {
                false
            }
        }
        let builder = Checker::builder().dictionary(UserDictionary::new(Normalization::Exact));
        let checker = builder.dictionary(Untracked).build();
        assert_eq!(checker.revision(), None);
    }

    #[test]
    fn supports_sharing_an_immutable_dictionary() {
        let dictionary: Arc<dyn Dictionary> =
            Arc::new(WordList::new(["shared"]).expect("all test entries are non-empty"));
        let checker = Checker::builder()
            .dictionary(Arc::clone(&dictionary))
            .build();

        assert!(checker.contains("shared"));
        assert!(dictionary.contains("shared"));
    }

    #[test]
    fn is_send_sync_and_supports_parallel_lookups() {
        assert_send_sync::<Checker>();

        let checker = Arc::new(
            Checker::builder()
                .dictionary(WordList::new(["parallel"]).expect("valid test entry"))
                .build(),
        );

        thread::scope(|scope| {
            for _ in 0..4 {
                let checker = Arc::clone(&checker);
                scope.spawn(move || {
                    assert!(checker.contains("parallel"));
                    assert!(!checker.contains("missing"));
                });
            }
        });
    }

    #[test]
    fn composes_candidate_sources_for_suggestions() {
        let natural_language =
            WordList::new(["authentication"]).expect("all test entries are non-empty");
        let technical = WordList::new(["OAuth"]).expect("all test entries are non-empty");
        let checker = Checker::builder()
            .dictionary(natural_language)
            .dictionary(technical)
            .build();

        let mut candidates = Vec::new();
        checker.visit_candidates("oath", 100, &mut |candidate| {
            candidates.push(candidate.word.to_owned());
        });

        assert_eq!(candidates, ["authentication", "OAuth"]);
        assert!(checker.as_suggestion_source().is_none());
    }

    /// Knows a few words and always suggests all of them.
    #[derive(Debug)]
    struct Suggesting {
        words: Vec<&'static str>,
        completeness: Completeness,
        /// The time limits of the calls so far.
        limits: Mutex<Vec<Option<Duration>>>,
    }

    impl Suggesting {
        fn new(words: &[&'static str], completeness: Completeness) -> Self {
            Self {
                words: words.to_vec(),
                completeness,
                limits: Mutex::default(),
            }
        }
    }

    impl Dictionary for Suggesting {
        fn contains(&self, word: &str) -> bool {
            self.words.contains(&word)
        }

        fn as_suggestion_source(&self) -> Option<&dyn SuggestionSource> {
            Some(self)
        }
    }

    impl SuggestionSource for Suggesting {
        fn suggest_within(&self, _word: &str, time_limit: Option<Duration>) -> Suggestions {
            self.limits.lock().unwrap().push(time_limit);
            let words = self.words.iter().map(ToString::to_string).collect();
            Suggestions::new(words, self.completeness)
        }
    }

    #[test]
    fn suggestions_of_several_dictionaries_alternate_without_duplicates() {
        let checker = Checker::builder()
            .dictionary(Suggesting::new(
                &["a", "b", "c", "d"],
                Completeness::Complete,
            ))
            .dictionary(WordList::new(["candidate"]).expect("valid test entry"))
            .dictionary(Suggesting::new(&["b", "x"], Completeness::TimeLimitReached))
            .build();

        let source = checker.as_suggestion_source().unwrap();
        let suggestions = source.suggest_within("word", None);

        assert_eq!(suggestions.words, ["a", "b", "x", "c", "d"]);
        assert_eq!(suggestions.completeness, Completeness::TimeLimitReached);
    }

    #[test]
    fn dictionaries_share_the_time_limit() {
        let first = Arc::new(Suggesting::new(&["a"], Completeness::Complete));
        let second = Arc::new(Suggesting::new(&["b"], Completeness::Complete));
        let checker = Checker::builder()
            .dictionary(Arc::clone(&first))
            .dictionary(Arc::clone(&second))
            .build();
        let limit = Duration::from_secs(60);

        let _ = checker.suggest_within("word", Some(limit));
        let _ = checker.suggest_within("word", None);

        let first = first.limits.lock().unwrap().clone();
        assert!(first[0].unwrap() <= limit / 2);
        assert_eq!(first[1], None);
        // The first dictionary was fast, so nearly everything is left.
        let second = second.limits.lock().unwrap().clone();
        assert!(second[0].unwrap() > limit / 2);
        assert_eq!(second[1], None);
    }
}
