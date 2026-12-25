//! Checks the words of a document.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

use ferrolex_core::{Dictionary, contains_normalized};
use regex::Regex;

use crate::document::Directive;
use crate::identifier::segments;
use crate::token::{RawToken, classify, raw_tokens};
use crate::{
    Analysis, DirectiveDiagnostic, Document, Finding, IdentifierSplitConfig, ProjectConfig,
    TokenClass,
};

#[derive(Clone, Debug)]
struct AnalyzerConfig {
    identifier_split: IdentifierSplitConfig,
    ignored_classes: BTreeSet<TokenClass>,
    ignored_words: BTreeSet<Box<str>>,
    ignored_patterns: Vec<Regex>,
    minimum_word_length: usize,
}

impl Default for AnalyzerConfig {
    fn default() -> Self {
        Self {
            identifier_split: IdentifierSplitConfig::default(),
            ignored_classes: BTreeSet::from([
                TokenClass::Url,
                TokenClass::Email,
                TokenClass::Number,
                TokenClass::Hash,
                TokenClass::Path,
                TokenClass::Base64,
                TokenClass::Uuid,
                TokenClass::Domain,
                TokenClass::GeneratedToken,
            ]),
            ignored_words: BTreeSet::new(),
            ignored_patterns: Vec::new(),
            minimum_word_length: 2,
        }
    }
}

/// A configuration error for [`AnalyzerBuilder`].
#[derive(Debug)]
#[non_exhaustive]
pub enum AnalyzerConfigError {
    /// An ignore pattern is not a valid regular expression.
    InvalidIgnorePattern(regex::Error),
}

impl fmt::Display for AnalyzerConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIgnorePattern(error) => {
                write!(formatter, "invalid ignore pattern: {error}")
            }
        }
    }
}

impl Error for AnalyzerConfigError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidIgnorePattern(error) => Some(error),
        }
    }
}

/// Configures a generic source-code [`Analyzer`].
pub struct AnalyzerBuilder<'dictionary> {
    dictionary: &'dictionary dyn Dictionary,
    config: AnalyzerConfig,
}

impl<'dictionary> AnalyzerBuilder<'dictionary> {
    /// Applies a parsed persistent project policy.
    ///
    /// # Errors
    ///
    /// Returns [`AnalyzerConfigError::InvalidIgnorePattern`] when a configured
    /// `ignore-pattern` is not a valid regular expression.
    pub fn project_config(mut self, project: &ProjectConfig) -> Result<Self, AnalyzerConfigError> {
        for word in &project.ignored_words {
            self = self.ignore_word(word.clone());
        }
        for pattern in &project.ignored_patterns {
            self = self.ignore_pattern(pattern)?;
        }
        for class in &project.ignored_classes {
            self = self.ignore_class(*class);
        }
        for class in &project.checked_classes {
            self = self.check_class(*class);
        }
        if let Some(minimum) = project.minimum_word_length {
            self = self.minimum_word_length(minimum);
        }
        if let Some(prefix) = project.single_letter_prefix {
            self = self.identifier_split(IdentifierSplitConfig::with_single_letter_prefix(prefix));
        }
        Ok(self)
    }

    /// Ignores every token with `class`.
    #[must_use]
    pub fn ignore_class(mut self, class: TokenClass) -> Self {
        self.config.ignored_classes.insert(class);
        self
    }

    /// Removes the default or previously configured ignore for `class`.
    #[must_use]
    pub fn check_class(mut self, class: TokenClass) -> Self {
        self.config.ignored_classes.remove(&class);
        self
    }

    /// Ignores this exact source word or identifier segment.
    #[must_use]
    pub fn ignore_word(mut self, word: impl Into<Box<str>>) -> Self {
        self.config.ignored_words.insert(word.into());
        self
    }

    /// Ignores full raw tokens matching `pattern`.
    ///
    /// # Errors
    ///
    /// Returns [`AnalyzerConfigError::InvalidIgnorePattern`] when `pattern`
    /// cannot be compiled.
    pub fn ignore_pattern(mut self, pattern: &str) -> Result<Self, AnalyzerConfigError> {
        let pattern = Regex::new(&format!(r"\A(?:{pattern})\z"))
            .map_err(AnalyzerConfigError::InvalidIgnorePattern)?;
        self.config.ignored_patterns.push(pattern);
        Ok(self)
    }

    /// Sets the shortest alphabetic segment that will be checked.
    #[must_use]
    pub fn minimum_word_length(mut self, minimum_word_length: usize) -> Self {
        self.config.minimum_word_length = minimum_word_length;
        self
    }

    /// Sets the identifier-segmentation policy.
    #[must_use]
    pub fn identifier_split(mut self, identifier_split: IdentifierSplitConfig) -> Self {
        self.config.identifier_split = identifier_split;
        self
    }

    /// Builds the analyzer.
    #[must_use]
    pub fn build(self) -> Analyzer<'dictionary> {
        Analyzer {
            dictionary: self.dictionary,
            config: self.config,
        }
    }
}

/// A generic source-code spell checker.
pub struct Analyzer<'dictionary> {
    dictionary: &'dictionary dyn Dictionary,
    config: AnalyzerConfig,
}

impl<'dictionary> Analyzer<'dictionary> {
    /// Starts configuring analysis against `dictionary`.
    #[must_use]
    pub fn builder(dictionary: &'dictionary impl Dictionary) -> AnalyzerBuilder<'dictionary> {
        AnalyzerBuilder {
            dictionary,
            config: AnalyzerConfig::default(),
        }
    }

    /// Checks one identifier without constructing a [`Document`].
    ///
    /// This applies the analyzer's configured identifier splitting and ignore
    /// policy. The returned findings keep ranges relative to `identifier`.
    #[must_use]
    pub fn check_identifier<'source>(&self, identifier: &'source str) -> Analysis<'source> {
        self.check(&Document::new(identifier))
    }

    /// Checks a document and returns findings plus directive diagnostics.
    #[must_use]
    pub fn check<'source>(&self, document: &Document<'source>) -> Analysis<'source> {
        let mut analysis = Analysis::default();
        let lines: Vec<_> = document
            .lines()
            .map(|line| (line, Directive::parse(line.text, &document.comment_syntax)))
            .collect();

        // Ignored words apply to the whole document, also to earlier lines.
        let mut ignored_words = BTreeSet::new();
        for (line, directive) in &lines {
            match directive {
                Some(Directive::Ignore(words)) => ignored_words.extend(words),
                Some(Directive::Malformed(problem)) => analysis
                    .directive_diagnostics
                    .push(DirectiveDiagnostic::new(line.range(), *problem)),
                _ => {}
            }
        }

        let mut is_enabled = true;
        for (line, directive) in &lines {
            match directive {
                Some(Directive::Disable) => is_enabled = false,
                Some(Directive::Enable) => is_enabled = true,
                None if is_enabled => {
                    for token in raw_tokens(*line) {
                        self.check_token(&token, &ignored_words, &mut analysis.findings);
                    }
                }
                _ => {}
            }
        }
        analysis
    }

    fn check_token<'source>(
        &self,
        token: &RawToken<'source>,
        ignored_words: &BTreeSet<&str>,
        findings: &mut Vec<Finding<'source>>,
    ) {
        let config = &self.config;
        let is_ignored =
            |word: &str| config.ignored_words.contains(word) || ignored_words.contains(word);

        let mut class = classify(token.text);
        // A project dictionary may deliberately contain an unprefixed
        // alphanumeric term that otherwise resembles a hexadecimal hash.
        // Recognition takes precedence over this lossy classifier heuristic.
        if class == TokenClass::Hash && self.dictionary.contains(token.text) {
            class = TokenClass::NaturalWord;
        }
        if config.ignored_classes.contains(&class)
            || is_ignored(token.text)
            || config
                .ignored_patterns
                .iter()
                .any(|pattern| pattern.is_match(token.text))
        {
            return;
        }

        let is_identifier = class == TokenClass::Identifier;
        for (index, segment) in segments(token.text, config.identifier_split).enumerate() {
            let word = segment.text();
            if segment.is_number()
                || word.chars().count() < config.minimum_word_length
                || is_ignored(word)
                || contains_normalized(self.dictionary, word)
            {
                continue;
            }
            let start = token.range.start + segment.range().start;
            findings.push(Finding {
                word,
                range: start..start + word.len(),
                token: token.text,
                token_range: token.range.clone(),
                class,
                segment_index: is_identifier.then_some(index),
            });
        }
    }
}
