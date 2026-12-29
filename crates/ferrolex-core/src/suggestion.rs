use std::time::Duration;

/// The time after which a search for suggestions stops by default.
pub const DEFAULT_SUGGESTION_TIME_LIMIT: Duration = Duration::from_millis(250);

/// Spelling suggestions, the best one first.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub struct Suggestions {
    /// The suggested words without duplicates.
    pub words: Vec<String>,
    /// Whether the search considered everything.
    pub completeness: Completeness,
}

impl Suggestions {
    /// Creates a list from words that are already in order and unique.
    #[must_use]
    pub const fn new(words: Vec<String>, completeness: Completeness) -> Self {
        Self {
            words,
            completeness,
        }
    }
}

/// Whether a search for suggestions considered everything.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub enum Completeness {
    /// The search came to its end.
    #[default]
    Complete,
    /// The search stopped at the time limit. There may be more or better
    /// suggestions.
    TimeLimitReached,
}

/// A dictionary that finds suggestions with rules of its own.
///
/// Word lists do not need this. They provide a [`crate::CandidateSource`] instead.
pub trait SuggestionSource: Send + Sync {
    /// Finds suggestions for a misspelled word. The search stops after the time
    /// limit, if there is one, and returns what it has found so far.
    fn suggest_within(&self, word: &str, time_limit: Option<Duration>) -> Suggestions;

    /// Whether callers need to include neighboring words in cache keys.
    fn uses_context(&self) -> bool {
        false
    }

    /// Uses immediate neighbors when available. Sources without a context
    /// model retain their usual order and time limit.
    fn suggest_with_context(
        &self,
        word: &str,
        _previous: Option<&str>,
        _next: Option<&str>,
        time_limit: Option<Duration>,
    ) -> Suggestions {
        self.suggest_within(word, time_limit)
    }
}
