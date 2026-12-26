//! What an analysis has found.

use std::ops::Range;

use crate::identifier::base_characters;
use crate::{DirectiveDiagnostic, TokenClass};

/// The result of a complete document analysis.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Analysis<'source> {
    pub(crate) findings: Vec<Finding<'source>>,
    pub(crate) directive_diagnostics: Vec<DirectiveDiagnostic>,
}

impl<'source> Analysis<'source> {
    /// Returns all misspelled source segments in deterministic source order.
    #[must_use]
    pub fn findings(&self) -> &[Finding<'source>] {
        &self.findings
    }

    /// Returns non-fatal malformed-directive diagnostics.
    #[must_use]
    pub fn directive_diagnostics(&self) -> &[DirectiveDiagnostic] {
        &self.directive_diagnostics
    }
}

/// A spelling finding for one word or identifier segment.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Finding<'source> {
    pub(crate) word: &'source str,
    pub(crate) range: Range<usize>,
    pub(crate) token: &'source str,
    pub(crate) token_range: Range<usize>,
    pub(crate) class: TokenClass,
    pub(crate) segment_index: Option<usize>,
}

impl<'source> Finding<'source> {
    /// Returns the original misspelled word or identifier segment.
    #[must_use]
    pub fn word(&self) -> &'source str {
        self.word
    }

    /// Returns the UTF-8 byte range of the word or segment.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// Returns the complete raw token that produced this finding.
    #[must_use]
    pub fn token(&self) -> &'source str {
        self.token
    }

    /// Returns the UTF-8 byte range of the complete raw token.
    #[must_use]
    pub fn token_range(&self) -> Range<usize> {
        self.token_range.clone()
    }

    /// Returns the classification of the complete raw token.
    #[must_use]
    pub fn class(&self) -> TokenClass {
        self.class
    }

    /// Returns this segment's position within an identifier, when applicable.
    #[must_use]
    pub fn segment_index(&self) -> Option<usize> {
        self.segment_index
    }

    /// Replaces this identifier segment in its complete token.
    ///
    /// The replacement follows the segment's lower-, upper-, or
    /// initial-uppercase casing. It returns `None` for a finding that is not
    /// part of an identifier.
    #[must_use]
    pub fn whole_identifier_suggestion(&self, suggestion: &str) -> Option<String> {
        self.segment_index?;
        let before = &self.token[..self.range.start - self.token_range.start];
        let after = &self.token[self.range.end - self.token_range.start..];
        let replacement = with_casing_of(self.word, suggestion);
        Some(format!("{before}{replacement}{after}"))
    }
}

/// Changes the capitalization of `text` to that of `model`, unless that is mixed.
fn with_casing_of(model: &str, text: &str) -> String {
    if base_characters(model).all(char::is_lowercase) {
        return text.to_lowercase();
    }
    if base_characters(model).all(char::is_uppercase) {
        return text.to_uppercase();
    }
    let mut model = base_characters(model);
    let is_title_case =
        model.next().is_some_and(char::is_uppercase) && model.all(char::is_lowercase);
    let mut characters = text.chars();
    match characters.next() {
        Some(first) if is_title_case => first
            .to_uppercase()
            .chain(characters.flat_map(char::to_lowercase))
            .collect(),
        _ => text.to_owned(),
    }
}
