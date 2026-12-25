//! Generic source-code analysis for ferrolex.
//!
//! This is a supporting helper crate, not a language-specific parser or a
//! separate product boundary.
//!
//! The analyzer classifies generic tokens and splits identifiers without
//! depending on a programming-language parser. Language-specific adapters can
//! provide a [`Document`] with the appropriate [`CommentSyntax`].
//!
//! ```
//! use ferrolex_code::{Analyzer, Document};
//! use ferrolex_core::WordList;
//!
//! let dictionary = WordList::new(["ferrolex"])?;
//! let analysis = Analyzer::builder(&dictionary).build().check(&Document::new("ferrolex typo"));
//! assert_eq!(analysis.findings().len(), 1);
//! # Ok::<(), ferrolex_core::WordListError>(())
//! ```

#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;
use std::ops::Range;

use ferrolex_core::{Dictionary, Normalization};
use regex::Regex;
use unicode_normalization::char::canonical_combining_class;

/// The classification assigned to a complete source token.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[non_exhaustive]
pub enum TokenClass {
    /// A natural-language word.
    NaturalWord,
    /// A mixed-case or separator-delimited identifier.
    Identifier,
    /// An all-uppercase alphabetic token.
    Acronym,
    /// A URL-like token.
    Url,
    /// An email-address-like token.
    Email,
    /// A numeric token.
    Number,
    /// A hexadecimal hash or hexadecimal literal.
    Hash,
    /// A local or relative file-system path.
    Path,
    /// A long ASCII token shaped like padded or unpadded Base64 data.
    Base64,
    /// A conventional hyphen-separated UUID.
    Uuid,
    /// A bare DNS-like domain name.
    Domain,
    /// A conventionally delimited generated token.
    GeneratedToken,
    /// A token without a more specific classification.
    Unknown,
}

impl TokenClass {
    fn from_config_name(name: &str) -> Option<Self> {
        Some(match name {
            "natural-word" => Self::NaturalWord,
            "identifier" => Self::Identifier,
            "acronym" => Self::Acronym,
            "url" => Self::Url,
            "email" => Self::Email,
            "number" => Self::Number,
            "hash" => Self::Hash,
            "path" => Self::Path,
            "base64" => Self::Base64,
            "uuid" => Self::Uuid,
            "domain" => Self::Domain,
            "generated-token" => Self::GeneratedToken,
            "unknown" => Self::Unknown,
            _ => return None,
        })
    }

    fn config_name(self) -> &'static str {
        match self {
            Self::NaturalWord => "natural-word",
            Self::Identifier => "identifier",
            Self::Acronym => "acronym",
            Self::Url => "url",
            Self::Email => "email",
            Self::Number => "number",
            Self::Hash => "hash",
            Self::Path => "path",
            Self::Base64 => "base64",
            Self::Uuid => "uuid",
            Self::Domain => "domain",
            Self::GeneratedToken => "generated-token",
            Self::Unknown => "unknown",
        }
    }
}

/// The comment syntax used to recognize ferrolex inline directives.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CommentSyntax {
    /// Do not recognize inline directives.
    None,
    /// Recognize directives in comments with this line prefix.
    Line(String),
    /// Recognize directives in HTML comments.
    Html,
}

impl CommentSyntax {
    /// Creates a line-comment syntax from a non-empty prefix such as `//`.
    #[must_use]
    pub fn line(prefix: impl Into<String>) -> Self {
        Self::Line(prefix.into())
    }
}

/// Source text and the context needed for generic analysis.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Document<'source> {
    source: &'source str,
    comment_syntax: CommentSyntax,
}

impl<'source> Document<'source> {
    /// Creates a document that has no recognized directive syntax.
    #[must_use]
    pub const fn new(source: &'source str) -> Self {
        Self {
            source,
            comment_syntax: CommentSyntax::None,
        }
    }

    /// Uses `comment_syntax` to recognize inline ferrolex directives.
    #[must_use]
    pub fn with_comment_syntax(mut self, comment_syntax: CommentSyntax) -> Self {
        self.comment_syntax = comment_syntax;
        self
    }

    /// Returns the original source text.
    #[must_use]
    pub fn source(&self) -> &'source str {
        self.source
    }
}

/// A source segment produced by [`split_identifier`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IdentifierSegment<'source> {
    text: &'source str,
    range: Range<usize>,
    is_number: bool,
}

impl<'source> IdentifierSegment<'source> {
    /// Returns the original segment text.
    #[must_use]
    pub fn text(&self) -> &'source str {
        self.text
    }

    /// Returns the UTF-8 byte range relative to the identifier input.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// Returns whether this segment contains only Unicode decimal digits.
    #[must_use]
    pub fn is_number(&self) -> bool {
        self.is_number
    }
}

/// Controls how a leading single-letter uppercase prefix is segmented.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SingleLetterPrefix {
    /// Keep `OAuth` as a single segment.
    #[default]
    Join,
    /// Split `OAuth` into `O` and `Auth`.
    Separate,
}

/// Identifier segmentation settings.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IdentifierSplitConfig {
    single_letter_prefix: SingleLetterPrefix,
}

impl IdentifierSplitConfig {
    /// Uses the supplied leading-prefix policy.
    #[must_use]
    pub const fn with_single_letter_prefix(single_letter_prefix: SingleLetterPrefix) -> Self {
        Self {
            single_letter_prefix,
        }
    }
}

/// Splits an identifier into Unicode-safe alphabetic and numeric segments.
///
/// Separators, symbols, and digit-to-letter boundaries terminate a segment.
/// Lowercase-to-uppercase and acronym-to-word boundaries create segments as
/// well. The returned text is borrowed from `identifier` without normalization.
#[must_use]
pub fn split_identifier(
    identifier: &str,
    config: IdentifierSplitConfig,
) -> Vec<IdentifierSegment<'_>> {
    let mut segments = Vec::new();
    split_identifier_into(identifier, config, &mut segments);
    segments
}

fn split_identifier_into<'source>(
    identifier: &'source str,
    config: IdentifierSplitConfig,
    segments: &mut Vec<IdentifierSegment<'source>>,
) {
    segments.clear();
    let mut run_start = None;

    let mut characters = identifier.char_indices().peekable();
    while let Some((offset, character)) = characters.next() {
        let apostrophe_between_words = matches!(character, '\'' | '’')
            && run_start.is_some()
            && characters
                .peek()
                .is_some_and(|(_, next)| next.is_alphabetic());
        if is_word_character(character) || character.is_numeric() || apostrophe_between_words {
            run_start.get_or_insert(offset);
            continue;
        }

        if let Some(start) = run_start.take() {
            split_run(identifier, start, offset, config, segments);
        }
    }

    if let Some(start) = run_start {
        split_run(identifier, start, identifier.len(), config, segments);
    }
}

/// Configuration for [`Analyzer`].
#[derive(Clone, Debug)]
pub struct AnalyzerConfig {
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
            ignored_classes: [
                TokenClass::Url,
                TokenClass::Email,
                TokenClass::Number,
                TokenClass::Hash,
                TokenClass::Path,
                TokenClass::Base64,
                TokenClass::Uuid,
                TokenClass::Domain,
                TokenClass::GeneratedToken,
            ]
            .into_iter()
            .collect(),
            ignored_words: BTreeSet::new(),
            ignored_patterns: Vec::new(),
            minimum_word_length: 2,
        }
    }
}

/// A small, deterministic project-level analysis policy.
///
/// The text form is deliberately line-oriented so it can be stored as
/// `.ferrolex/config` without introducing a generic configuration dependency:
/// `ignore-word = value`, `ignore-pattern = regex`,
/// `minimum-word-length = number`, `single-letter-prefix = join|separate`,
/// `include = glob`, and `exclude = glob`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProjectConfig {
    ignored_words: BTreeSet<Box<str>>,
    ignored_patterns: BTreeSet<Box<str>>,
    minimum_word_length: Option<usize>,
    single_letter_prefix: Option<SingleLetterPrefix>,
    include_patterns: BTreeSet<Box<str>>,
    exclude_patterns: BTreeSet<Box<str>>,
    ignored_classes: BTreeSet<TokenClass>,
    checked_classes: BTreeSet<TokenClass>,
    dictionary_paths: BTreeSet<Box<str>>,
    compiled_dictionary_paths: BTreeSet<Box<str>>,
    hunspell_paths: BTreeSet<Box<str>>,
    comment_syntax: Option<CommentSyntax>,
}

impl ProjectConfig {
    /// Parses the stable line-oriented project configuration format.
    ///
    /// # Errors
    ///
    /// Returns [`ProjectConfigError::InvalidLine`] when an entry is malformed,
    /// empty, or uses an unsupported key or value.
    pub fn from_text(text: &str) -> Result<Self, ProjectConfigError> {
        let mut config = Self::default();
        for (index, line) in text.lines().enumerate() {
            let line_number = index + 1;
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(ProjectConfigError::InvalidLine {
                    line: line_number,
                    message: "expected `key = value`".to_owned(),
                });
            };
            let key = key.trim();
            let value = value.trim();
            if value.is_empty() {
                return Err(ProjectConfigError::InvalidLine {
                    line: line_number,
                    message: "value must not be empty".to_owned(),
                });
            }
            match key {
                "ignore-word" => {
                    config.ignored_words.insert(Box::from(value));
                }
                "ignore-pattern" => {
                    config.ignored_patterns.insert(Box::from(value));
                }
                "minimum-word-length" => {
                    let value = value.parse().map_err(|_| ProjectConfigError::InvalidLine {
                        line: line_number,
                        message: "minimum-word-length must be a non-negative integer".to_owned(),
                    })?;
                    config.minimum_word_length = Some(value);
                }
                "single-letter-prefix" => {
                    let value = match value {
                        "join" => SingleLetterPrefix::Join,
                        "separate" => SingleLetterPrefix::Separate,
                        _ => {
                            return Err(ProjectConfigError::InvalidLine {
                                line: line_number,
                                message: "single-letter-prefix must be `join` or `separate`"
                                    .to_owned(),
                            });
                        }
                    };
                    config.single_letter_prefix = Some(value);
                }
                "include" => {
                    config.include_patterns.insert(Box::from(value));
                }
                "exclude" => {
                    config.exclude_patterns.insert(Box::from(value));
                }
                "ignore-class" | "check-class" => {
                    let class = TokenClass::from_config_name(value).ok_or_else(|| {
                        ProjectConfigError::InvalidLine {
                            line: line_number,
                            message: format!("unknown token class `{value}`"),
                        }
                    })?;
                    let destination = if key == "ignore-class" {
                        &mut config.ignored_classes
                    } else {
                        &mut config.checked_classes
                    };
                    destination.insert(class);
                }
                "dictionary" => {
                    config.dictionary_paths.insert(Box::from(value));
                }
                "compiled-dictionary" => {
                    config.compiled_dictionary_paths.insert(Box::from(value));
                }
                "hunspell" => {
                    config.hunspell_paths.insert(Box::from(value));
                }
                "comment-syntax" => {
                    config.comment_syntax =
                        Some(parse_config_comment_syntax(value).ok_or_else(|| {
                            ProjectConfigError::InvalidLine {
                                line: line_number,
                                message: "comment-syntax must be `html` or `line:<prefix>`"
                                    .to_owned(),
                            }
                        })?);
                }
                _ => {
                    return Err(ProjectConfigError::InvalidLine {
                        line: line_number,
                        message: format!("unknown key `{key}`"),
                    });
                }
            }
        }
        Ok(config)
    }

    /// Serializes this configuration in canonical deterministic order.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        for word in &self.ignored_words {
            text.push_str("ignore-word = ");
            text.push_str(word);
            text.push('\n');
        }
        for pattern in &self.ignored_patterns {
            text.push_str("ignore-pattern = ");
            text.push_str(pattern);
            text.push('\n');
        }
        if let Some(minimum) = self.minimum_word_length {
            text.push_str("minimum-word-length = ");
            text.push_str(&minimum.to_string());
            text.push('\n');
        }
        if let Some(prefix) = self.single_letter_prefix {
            text.push_str("single-letter-prefix = ");
            text.push_str(match prefix {
                SingleLetterPrefix::Join => "join",
                SingleLetterPrefix::Separate => "separate",
            });
            text.push('\n');
        }
        for pattern in &self.include_patterns {
            text.push_str("include = ");
            text.push_str(pattern);
            text.push('\n');
        }
        for pattern in &self.exclude_patterns {
            text.push_str("exclude = ");
            text.push_str(pattern);
            text.push('\n');
        }
        for class in &self.ignored_classes {
            text.push_str("ignore-class = ");
            text.push_str(class.config_name());
            text.push('\n');
        }
        for class in &self.checked_classes {
            text.push_str("check-class = ");
            text.push_str(class.config_name());
            text.push('\n');
        }
        for path in &self.dictionary_paths {
            text.push_str("dictionary = ");
            text.push_str(path);
            text.push('\n');
        }
        for path in &self.compiled_dictionary_paths {
            text.push_str("compiled-dictionary = ");
            text.push_str(path);
            text.push('\n');
        }
        for path in &self.hunspell_paths {
            text.push_str("hunspell = ");
            text.push_str(path);
            text.push('\n');
        }
        if let Some(syntax) = &self.comment_syntax {
            text.push_str("comment-syntax = ");
            match syntax {
                CommentSyntax::None => text.push_str("none"),
                CommentSyntax::Html => text.push_str("html"),
                CommentSyntax::Line(prefix) => {
                    text.push_str("line:");
                    text.push_str(prefix);
                }
            }
            text.push('\n');
        }
        text
    }

    /// Returns configured file-selection include globs in deterministic order.
    pub fn include_patterns(&self) -> impl Iterator<Item = &str> {
        self.include_patterns.iter().map(AsRef::as_ref)
    }

    /// Returns configured file-selection exclude globs in deterministic order.
    pub fn exclude_patterns(&self) -> impl Iterator<Item = &str> {
        self.exclude_patterns.iter().map(AsRef::as_ref)
    }

    /// Returns configured plain word-list dictionaries in deterministic order.
    pub fn dictionary_paths(&self) -> impl Iterator<Item = &str> {
        self.dictionary_paths.iter().map(AsRef::as_ref)
    }

    /// Returns configured compiled dictionaries in deterministic order.
    pub fn compiled_dictionary_paths(&self) -> impl Iterator<Item = &str> {
        self.compiled_dictionary_paths.iter().map(AsRef::as_ref)
    }

    /// Returns configured Hunspell affix paths in deterministic order.
    pub fn hunspell_paths(&self) -> impl Iterator<Item = &str> {
        self.hunspell_paths.iter().map(AsRef::as_ref)
    }

    /// Returns an optional file-comment syntax override for one analysis invocation.
    #[must_use]
    pub fn comment_syntax(&self) -> Option<CommentSyntax> {
        self.comment_syntax.clone()
    }
}

fn parse_config_comment_syntax(value: &str) -> Option<CommentSyntax> {
    match value {
        "none" => Some(CommentSyntax::None),
        "html" => Some(CommentSyntax::Html),
        _ => value
            .strip_prefix("line:")
            .filter(|prefix| !prefix.is_empty())
            .map(CommentSyntax::line),
    }
}

/// A syntactic error in [`ProjectConfig`].
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ProjectConfigError {
    /// A non-comment configuration line was invalid.
    InvalidLine {
        /// One-based line number.
        line: usize,
        /// A concise diagnostic.
        message: String,
    },
}

impl fmt::Display for ProjectConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLine { line, message } => {
                write!(formatter, "project config line {line}: {message}")
            }
        }
    }
}

impl Error for ProjectConfigError {}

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
        let lines = document_lines(document.source);
        let mut directives = DirectiveState::default();
        let mut directive_lines = BTreeSet::new();
        let mut diagnostics = Vec::new();

        for (line_index, line) in lines.iter().enumerate() {
            if let Some(directive) = parse_directive(line.text, &document.comment_syntax) {
                directive_lines.insert(line_index);
                directives.record_ignore_words(&directive);
                if let Some(problem) = directive.problem() {
                    diagnostics.push(DirectiveDiagnostic {
                        range: line.start..line.end,
                        problem,
                    });
                }
            }
        }

        let mut findings = Vec::new();
        let mut raw_token_scratch = Vec::new();
        let mut segments = Vec::new();
        for (line_index, line) in lines.iter().enumerate() {
            if let Some(directive) = parse_directive(line.text, &document.comment_syntax) {
                directives.apply_switch(&directive);
                continue;
            }
            if directive_lines.contains(&line_index) || directives.disabled {
                continue;
            }

            raw_tokens(line.text, line.start, &mut raw_token_scratch);
            for raw_token in &raw_token_scratch {
                self.check_token(
                    document.source,
                    raw_token,
                    &directives.ignored_words,
                    &mut segments,
                    &mut findings,
                );
            }
        }

        Analysis {
            findings,
            directive_diagnostics: diagnostics,
        }
    }

    fn check_token<'source>(
        &self,
        source: &'source str,
        raw_token: &RawToken<'source>,
        directive_ignored_words: &BTreeSet<Box<str>>,
        segments: &mut Vec<IdentifierSegment<'source>>,
        findings: &mut Vec<Finding<'source>>,
    ) {
        let mut class = classify(raw_token.text);
        // A project dictionary may deliberately contain an unprefixed
        // alphanumeric term that otherwise resembles a hexadecimal hash.
        // Recognition takes precedence over this lossy classifier heuristic.
        if class == TokenClass::Hash && self.dictionary.contains(raw_token.text) {
            class = TokenClass::NaturalWord;
        }
        if self.config.ignored_classes.contains(&class)
            || self.matches_ignored_pattern(raw_token.text)
            || self.config.ignored_words.contains(raw_token.text)
            || directive_ignored_words.contains(raw_token.text)
        {
            return;
        }

        split_identifier_into(raw_token.text, self.config.identifier_split, segments);
        let is_identifier = class == TokenClass::Identifier;

        for (segment_index, segment) in segments.iter().enumerate() {
            if segment.is_number()
                || segment.text().chars().count() < self.config.minimum_word_length
            {
                continue;
            }
            if self.config.ignored_words.contains(segment.text())
                || directive_ignored_words.contains(segment.text())
                || contains_normalized(self.dictionary, segment.text())
            {
                continue;
            }

            let range = shift_range(segment.range(), raw_token.range.start);
            findings.push(Finding {
                word: &source[range.clone()],
                range,
                token: raw_token.text,
                token_range: raw_token.range.clone(),
                class,
                segment_index: is_identifier.then_some(segment_index),
            });
        }
    }

    fn matches_ignored_pattern(&self, token: &str) -> bool {
        self.config.ignored_patterns.iter().any(|pattern| {
            pattern
                .find(token)
                .is_some_and(|matched| matched.start() == 0 && matched.end() == token.len())
        })
    }
}

/// A spelling finding for one word or identifier segment.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Finding<'source> {
    word: &'source str,
    range: Range<usize>,
    token: &'source str,
    token_range: Range<usize>,
    class: TokenClass,
    segment_index: Option<usize>,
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
        let relative_start = self.range.start.checked_sub(self.token_range.start)?;
        let relative_end = self.range.end.checked_sub(self.token_range.start)?;
        let replacement = preserve_segment_casing(self.word, suggestion);
        let mut token = String::with_capacity(self.token.len() + replacement.len());
        token.push_str(&self.token[..relative_start]);
        token.push_str(&replacement);
        token.push_str(&self.token[relative_end..]);
        Some(token)
    }
}

/// Replaces an identifier finding with `suggestion` in its complete token.
///
/// The replacement follows the finding's lower-, upper-, or initial-uppercase
/// casing so callers can offer one whole-identifier edit.
#[must_use]
pub fn recombine_identifier_suggestion(finding: &Finding<'_>, suggestion: &str) -> Option<String> {
    finding.whole_identifier_suggestion(suggestion)
}

fn preserve_segment_casing(original: &str, suggestion: &str) -> String {
    if original.chars().all(char::is_lowercase) {
        return suggestion.to_lowercase();
    }
    if original.chars().all(char::is_uppercase) {
        return suggestion.to_uppercase();
    }
    let mut original_characters = original.chars();
    if original_characters.next().is_some_and(char::is_uppercase)
        && original_characters.all(char::is_lowercase)
    {
        let mut characters = suggestion.chars();
        let Some(first) = characters.next() else {
            return String::new();
        };
        return first
            .to_uppercase()
            .chain(characters.flat_map(char::to_lowercase))
            .collect();
    }
    suggestion.to_owned()
}

/// A non-fatal inline-directive error.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirectiveDiagnostic {
    range: Range<usize>,
    problem: DirectiveProblem,
}

impl DirectiveDiagnostic {
    /// Returns the source range of the malformed directive line.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// Returns the structured reason for the diagnostic.
    #[must_use]
    pub fn problem(&self) -> DirectiveProblem {
        self.problem
    }
}

/// The reason an inline directive is malformed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum DirectiveProblem {
    /// `ferrolex:ignore` did not name a word.
    MissingIgnoredWords,
    /// `ferrolex:disable` or `ferrolex:enable` received arguments.
    UnexpectedArguments,
    /// The directive name is not recognized.
    UnknownDirective,
}

/// The result of a complete document analysis.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Analysis<'source> {
    findings: Vec<Finding<'source>>,
    directive_diagnostics: Vec<DirectiveDiagnostic>,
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

#[derive(Clone, Copy)]
struct Line<'source> {
    text: &'source str,
    start: usize,
    end: usize,
}

fn document_lines(source: &str) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut start = 0;

    for line in source.split_inclusive('\n') {
        let without_newline = line.strip_suffix('\n').unwrap_or(line);
        let text = without_newline
            .strip_suffix('\r')
            .unwrap_or(without_newline);
        let end = start + text.len();
        lines.push(Line { text, start, end });
        start += line.len();
    }

    if source.is_empty() || (!source.ends_with('\n') && start < source.len()) {
        let text = &source[start..];
        lines.push(Line {
            text,
            start,
            end: source.len(),
        });
    }

    lines
}

#[derive(Default)]
struct DirectiveState {
    disabled: bool,
    ignored_words: BTreeSet<Box<str>>,
}

impl DirectiveState {
    fn record_ignore_words(&mut self, directive: &Directive<'_>) {
        if let DirectiveKind::Ignore(words) = &directive.kind {
            self.ignored_words
                .extend(words.iter().copied().map(Box::<str>::from));
        }
    }

    fn apply_switch(&mut self, directive: &Directive<'_>) {
        match directive.kind {
            DirectiveKind::Disable => self.disabled = true,
            DirectiveKind::Enable => self.disabled = false,
            DirectiveKind::Ignore(_) | DirectiveKind::Problem(_) => {}
        }
    }
}

enum DirectiveKind<'source> {
    Ignore(Vec<&'source str>),
    Disable,
    Enable,
    Problem(DirectiveProblem),
}

struct Directive<'source> {
    kind: DirectiveKind<'source>,
}

impl Directive<'_> {
    fn problem(&self) -> Option<DirectiveProblem> {
        match self.kind {
            DirectiveKind::Problem(problem) => Some(problem),
            DirectiveKind::Ignore(_) | DirectiveKind::Disable | DirectiveKind::Enable => None,
        }
    }
}

fn parse_directive<'source>(
    line: &'source str,
    syntax: &CommentSyntax,
) -> Option<Directive<'source>> {
    let comment = match syntax {
        CommentSyntax::None => return None,
        CommentSyntax::Line(prefix) => line.trim_start().strip_prefix(prefix)?.trim_start(),
        CommentSyntax::Html => line
            .trim_start()
            .strip_prefix("<!--")?
            .trim_start()
            .strip_suffix("-->")?
            .trim_end(),
    };
    let content = comment.strip_prefix("ferrolex:")?;
    let mut parts = content.split_whitespace();
    let name = parts.next()?;
    let arguments = parts.collect::<Vec<_>>();

    let kind = match name {
        "ignore" if arguments.is_empty() => {
            DirectiveKind::Problem(DirectiveProblem::MissingIgnoredWords)
        }
        "ignore" => DirectiveKind::Ignore(arguments),
        "disable" if arguments.is_empty() => DirectiveKind::Disable,
        "enable" if arguments.is_empty() => DirectiveKind::Enable,
        "disable" | "enable" => DirectiveKind::Problem(DirectiveProblem::UnexpectedArguments),
        _ => DirectiveKind::Problem(DirectiveProblem::UnknownDirective),
    };

    Some(Directive { kind })
}

#[derive(Clone)]
struct RawToken<'source> {
    text: &'source str,
    range: Range<usize>,
}

fn raw_tokens<'source>(line: &'source str, line_start: usize, tokens: &mut Vec<RawToken<'source>>) {
    tokens.clear();
    let mut start = None;

    for (offset, character) in line.char_indices() {
        if character.is_whitespace() {
            if let Some(start) = start.take() {
                push_raw_token(line, line_start, start, offset, tokens);
            }
        } else {
            start.get_or_insert(offset);
        }
    }
    if let Some(start) = start {
        push_raw_token(line, line_start, start, line.len(), tokens);
    }
}

fn push_raw_token<'source>(
    line: &'source str,
    line_start: usize,
    start: usize,
    end: usize,
    tokens: &mut Vec<RawToken<'source>>,
) {
    let token = &line[start..end];
    let trimmed = token.trim_matches(|character: char| {
        character.is_ascii_punctuation()
            && !matches!(character, '_' | '-' | '.' | '@' | ':' | '/' | '+' | '=')
    });
    if trimmed.is_empty() {
        return;
    }
    let leading = token
        .find(trimmed)
        .expect("trimmed token is a substring of its source token");
    let start = line_start + start + leading;
    let end = start + trimmed.len();
    tokens.push(RawToken {
        text: trimmed,
        range: start..end,
    });
}

fn classify(token: &str) -> TokenClass {
    if token.contains("://") || token.starts_with("www.") {
        TokenClass::Url
    } else if token.matches('@').count() == 1
        && token
            .split_once('@')
            .is_some_and(|(local, domain)| !local.is_empty() && domain.contains('.'))
    {
        TokenClass::Email
    } else if is_uuid_token(token) {
        TokenClass::Uuid
    } else if is_hex_token(token) {
        TokenClass::Hash
    } else if is_path_token(token) {
        TokenClass::Path
    } else if is_base64_token(token) {
        TokenClass::Base64
    } else if is_domain_token(token) {
        TokenClass::Domain
    } else if is_generated_token(token) {
        TokenClass::GeneratedToken
    } else if token.chars().all(char::is_numeric) {
        TokenClass::Number
    } else if identifier_segment_count(token, IdentifierSplitConfig::default()) > 1 {
        TokenClass::Identifier
    } else if token.chars().all(char::is_alphabetic) && token.chars().all(char::is_uppercase) {
        TokenClass::Acronym
    } else if token.chars().all(is_word_character) {
        TokenClass::NaturalWord
    } else {
        TokenClass::Unknown
    }
}

fn is_path_token(token: &str) -> bool {
    let mut parts = token.split(['/', '\\']);
    let first = parts.next().unwrap_or_default();
    !first.is_empty() && parts.any(|part| !part.is_empty() && part != "." && part != "..")
}

fn is_base64_token(token: &str) -> bool {
    token.len() >= 24
        && token.is_ascii()
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'='))
        && token.contains(['+', '/', '='])
}

fn is_hex_token(token: &str) -> bool {
    let prefixed = token.starts_with("0x") || token.starts_with("0X");
    let hexadecimal = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"));
    let hexadecimal = hexadecimal.unwrap_or(token);
    hexadecimal.len() >= 7
        && hexadecimal
            .chars()
            .all(|character| character.is_ascii_hexdigit())
        && (prefixed || hexadecimal.bytes().any(|byte| byte.is_ascii_digit()))
}

fn is_uuid_token(token: &str) -> bool {
    let mut groups = token.split('-');
    [8, 4, 4, 4, 12].into_iter().all(|length| {
        groups.next().is_some_and(|group| {
            group.len() == length && group.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
    }) && groups.next().is_none()
}

fn is_domain_token(token: &str) -> bool {
    let mut labels = token.split('.');
    let first = labels.next().unwrap_or_default();
    !first.is_empty()
        && labels.clone().next().is_some()
        && labels.all(is_domain_label)
        && is_domain_label(first)
}

fn is_domain_label(label: &str) -> bool {
    !label.is_empty()
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn is_generated_token(token: &str) -> bool {
    token.len() > 4 && token.starts_with("__") && token.ends_with("__")
}

fn contains_normalized(dictionary: &dyn Dictionary, token: &str) -> bool {
    if dictionary.contains(token) {
        return true;
    }
    match Normalization::Nfc.normalize(token) {
        Cow::Borrowed(_) => false,
        Cow::Owned(normalized) => dictionary.contains(&normalized),
    }
}

fn is_word_character(character: char) -> bool {
    character.is_alphabetic() || canonical_combining_class(character) != 0
}

fn identifier_segment_count(identifier: &str, config: IdentifierSplitConfig) -> usize {
    let mut count = 0;
    let mut run_start = None;
    let mut characters = identifier.char_indices().peekable();
    while let Some((offset, character)) = characters.next() {
        let apostrophe_between_words = matches!(character, '\'' | '’')
            && run_start.is_some()
            && characters
                .peek()
                .is_some_and(|(_, next)| next.is_alphabetic());
        if is_word_character(character) || character.is_numeric() || apostrophe_between_words {
            run_start.get_or_insert(offset);
            continue;
        }

        if let Some(start) = run_start.take() {
            count += run_segment_count(identifier, start, offset, config);
        }
    }
    if let Some(start) = run_start {
        count += run_segment_count(identifier, start, identifier.len(), config);
    }
    count
}

fn run_segment_count(
    identifier: &str,
    start: usize,
    end: usize,
    config: IdentifierSplitConfig,
) -> usize {
    let mut characters = identifier[start..end].char_indices().peekable();
    let Some((_, first)) = characters.next() else {
        return 0;
    };

    let mut segment_count = 1;
    let mut first_segment_length = 1;
    let mut current_segment_length = 1;
    let first_segment_is_uppercase = first.is_uppercase();
    let mut second_segment_is_numeric = true;
    let mut segment_index = 0;
    let mut previous = first;

    while let Some((_, current)) = characters.next() {
        let next = characters.peek().map(|(_, character)| *character);
        let changes_kind = previous.is_numeric() != current.is_numeric();
        let starts_word = current.is_uppercase()
            && (previous.is_lowercase()
                || (previous.is_uppercase() && next.is_some_and(char::is_lowercase)));
        if changes_kind || starts_word {
            if segment_index == 0 {
                first_segment_length = current_segment_length;
                second_segment_is_numeric = current.is_numeric();
            }
            segment_index += 1;
            segment_count += 1;
            current_segment_length = 1;
        } else {
            current_segment_length += 1;
            if segment_index == 1 {
                second_segment_is_numeric &= current.is_numeric();
            }
        }
        previous = current;
    }
    if segment_index == 0 {
        first_segment_length = current_segment_length;
    }

    if config.single_letter_prefix == SingleLetterPrefix::Join
        && segment_count >= 2
        && first_segment_length == 1
        && first_segment_is_uppercase
        && !second_segment_is_numeric
    {
        segment_count - 1
    } else {
        segment_count
    }
}

fn split_run<'source>(
    identifier: &'source str,
    start: usize,
    end: usize,
    config: IdentifierSplitConfig,
    segments: &mut Vec<IdentifierSegment<'source>>,
) {
    let run_segment_start = segments.len();
    let mut characters = identifier[start..end].char_indices().peekable();
    let Some((_, first)) = characters.next() else {
        return;
    };
    let mut segment_start = start;
    let mut previous = first;
    while let Some((offset, current)) = characters.next() {
        let next = characters.peek().map(|(_, character)| *character);
        let changes_kind = previous.is_numeric() != current.is_numeric();
        let starts_word = current.is_uppercase()
            && (previous.is_lowercase()
                || (previous.is_uppercase() && next.is_some_and(char::is_lowercase)));
        if changes_kind || starts_word {
            push_identifier_segment(identifier, segment_start, start + offset, segments);
            segment_start = start + offset;
        }
        previous = current;
    }
    push_identifier_segment(identifier, segment_start, end, segments);

    if config.single_letter_prefix == SingleLetterPrefix::Join
        && segments.len() - run_segment_start >= 2
    {
        let first = &segments[run_segment_start];
        let second = &segments[run_segment_start + 1];
        let joins_prefix = first.text.chars().count() == 1
            && first.text.chars().all(char::is_uppercase)
            && !second.is_number;
        if joins_prefix {
            let range = first.range.start..second.range.end;
            segments[run_segment_start] = IdentifierSegment {
                text: &identifier[range.clone()],
                range,
                is_number: false,
            };
            segments.remove(run_segment_start + 1);
        }
    }
}

fn push_identifier_segment<'source>(
    identifier: &'source str,
    start: usize,
    end: usize,
    segments: &mut Vec<IdentifierSegment<'source>>,
) {
    let range = start..end;
    let text = &identifier[range.clone()];
    segments.push(IdentifierSegment {
        text,
        is_number: text.chars().all(char::is_numeric),
        range,
    });
}

fn shift_range(range: Range<usize>, offset: usize) -> Range<usize> {
    (range.start + offset)..(range.end + offset)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use ferrolex_core::{Checker, Dictionary, Normalization, UserDictionary, WordList};

    use super::{
        Analyzer, CommentSyntax, DirectiveProblem, Document, IdentifierSplitConfig, ProjectConfig,
        ProjectConfigError, SingleLetterPrefix, TokenClass, classify,
        recombine_identifier_suggestion, split_identifier,
    };

    struct CountingDictionary {
        accepted: &'static str,
        lookups: AtomicUsize,
    }

    impl CountingDictionary {
        const fn new(accepted: &'static str) -> Self {
            Self {
                accepted,
                lookups: AtomicUsize::new(0),
            }
        }
    }

    impl Dictionary for CountingDictionary {
        fn contains(&self, word: &str) -> bool {
            self.lookups.fetch_add(1, Ordering::Relaxed);
            word == self.accepted
        }
    }

    struct ChangingDictionary {
        lookups: AtomicUsize,
    }

    impl Dictionary for ChangingDictionary {
        fn contains(&self, word: &str) -> bool {
            word == "typo" && self.lookups.fetch_add(1, Ordering::Relaxed) > 0
        }
    }

    #[test]
    fn splits_rfc_identifiers_with_unicode_and_digits() {
        let segments = |identifier| {
            split_identifier(identifier, IdentifierSplitConfig::default())
                .into_iter()
                .map(|segment| segment.text().to_owned())
                .collect::<Vec<_>>()
        };

        assert_eq!(segments("userAuthenticator"), ["user", "Authenticator"]);
        assert_eq!(
            segments("OAuthAuthenticationProvider"),
            ["OAuth", "Authentication", "Provider"]
        );
        assert_eq!(segments("HTTPResponseCode"), ["HTTP", "Response", "Code"]);
        assert_eq!(segments("user_profile_image"), ["user", "profile", "image"]);
        assert_eq!(segments("StraßeÜberblick"), ["Straße", "Überblick"]);
        assert_eq!(segments("version2Parser"), ["version", "2", "Parser"]);
        assert_eq!(segments("cafe\u{301}"), ["cafe\u{301}"]);
    }

    #[test]
    fn allocation_free_identifier_count_matches_public_splitter() {
        for identifier in [
            "userAuthenticator",
            "OAuthAuthenticationProvider",
            "HTTPResponseCode",
            "user_profile_image",
            "version2Parser",
            "A1Parser",
            "StraßeÜberblick",
            "cafe\u{301}",
            "one-two",
            "AAuth",
        ] {
            let config = IdentifierSplitConfig::default();
            assert_eq!(
                super::identifier_segment_count(identifier, config),
                split_identifier(identifier, config).len(),
                "segment count differs for {identifier}"
            );
        }
        assert_eq!(
            super::identifier_segment_count(
                "OAuth",
                IdentifierSplitConfig::with_single_letter_prefix(SingleLetterPrefix::Separate)
            ),
            2
        );
    }

    #[test]
    fn avoids_duplicate_nfc_lookups_without_hiding_live_updates() {
        let misses = CountingDictionary::new("");
        let analyzer = Analyzer::builder(&misses).build();
        assert_eq!(analyzer.check(&Document::new("typo")).findings().len(), 1);
        assert_eq!(misses.lookups.load(Ordering::Relaxed), 1);

        let normalized = CountingDictionary::new("café");
        let analyzer = Analyzer::builder(&normalized).build();
        assert!(
            analyzer
                .check(&Document::new("cafe\u{301}"))
                .findings()
                .is_empty()
        );
        assert_eq!(normalized.lookups.load(Ordering::Relaxed), 2);

        let changing = ChangingDictionary {
            lookups: AtomicUsize::new(0),
        };
        let analyzer = Analyzer::builder(&changing).build();
        assert_eq!(
            analyzer.check(&Document::new("typo typo")).findings().len(),
            1
        );
    }

    #[test]
    fn supports_the_alternative_single_letter_prefix_policy() {
        let segments = split_identifier(
            "OAuth",
            IdentifierSplitConfig::with_single_letter_prefix(SingleLetterPrefix::Separate),
        );

        assert_eq!(
            segments
                .into_iter()
                .map(|segment| segment.text())
                .collect::<Vec<_>>(),
            ["O", "Auth"]
        );
    }

    #[test]
    fn project_configuration_round_trips_and_changes_analysis() {
        let config = ProjectConfig::from_text(
            "# project policy\nignore-word = Ferrolex\nignore-pattern = ^generated_[a-z]+$\nminimum-word-length = 3\nsingle-letter-prefix = separate\ninclude = **/*.rs\nexclude = target/**\n",
        )
        .expect("configuration is valid");
        assert_eq!(
            ProjectConfig::from_text(&config.to_text()),
            Ok(config.clone())
        );

        let dictionary = WordList::new(["Auth"]).expect("test words are valid");
        let analyzer = Analyzer::builder(&dictionary)
            .project_config(&config)
            .expect("pattern compiles")
            .build();
        let analysis = analyzer.check(&Document::new("Ferrolex generated_token OAuth"));

        assert!(analysis.findings().is_empty());
        assert_eq!(config.include_patterns().collect::<Vec<_>>(), ["**/*.rs"]);
        assert_eq!(config.exclude_patterns().collect::<Vec<_>>(), ["target/**"]);
    }

    #[test]
    fn project_configuration_reports_line_or_pattern_errors() {
        assert_eq!(
            ProjectConfig::from_text("unknown = value\n"),
            Err(ProjectConfigError::InvalidLine {
                line: 1,
                message: "unknown key `unknown`".to_owned(),
            })
        );

        let config =
            ProjectConfig::from_text("ignore-pattern = [\n").expect("syntax alone is preserved");
        let empty = WordList::new(std::iter::empty::<&str>()).expect("empty dictionary is valid");
        assert!(Analyzer::builder(&empty).project_config(&config).is_err());
    }

    #[test]
    fn classifies_unambiguous_special_tokens_before_identifiers() {
        assert_eq!(classify("https://example.com"), TokenClass::Url);
        assert_eq!(classify("maintainer@example.com"), TokenClass::Email);
        assert_eq!(classify("0xdeadbeef"), TokenClass::Hash);
        assert_eq!(classify("2026"), TokenClass::Number);
        assert_eq!(
            classify("crates/ferrolex-code/src/lib.rs"),
            TokenClass::Path
        );
        assert_eq!(
            classify(r"crates\ferrolex-code\src\lib.rs"),
            TokenClass::Path
        );
        assert_eq!(
            classify("QXV0aGVudGljYXRpb25Qcm92aWRlcg=="),
            TokenClass::Base64
        );
        assert_eq!(
            classify("6f1c2b3a-4d5e-6f70-8123-456789abcdef"),
            TokenClass::Uuid
        );
        assert_eq!(classify("example.com"), TokenClass::Domain);
        assert_eq!(classify("__generated_token__"), TokenClass::GeneratedToken);
        assert_eq!(classify("HTTP"), TokenClass::Acronym);
    }

    #[test]
    fn keeps_words_and_identifiers_out_of_machine_token_classes() {
        assert_eq!(classify("defaced"), TokenClass::NaturalWord);
        assert_eq!(classify("acceded"), TokenClass::NaturalWord);
        assert_eq!(
            classify("sha256HexDigestValidatorTyop"),
            TokenClass::Identifier
        );
    }

    #[test]
    fn checks_identifier_segments_and_preserves_the_whole_identifier() {
        let dictionary = WordList::new(["let", "user", "Authentication", "Provider", "build"])
            .expect("test words are valid");
        let analyzer = Analyzer::builder(&dictionary).build();
        let source = "let userAuthentcationProvider = build();";

        let analysis = analyzer.check(&Document::new(source));
        let finding = analysis.findings().first().expect("the typo is reported");

        assert_eq!(finding.word(), "Authentcation");
        assert_eq!(finding.token(), "userAuthentcationProvider");
        assert_eq!(finding.class(), TokenClass::Identifier);
        assert_eq!(&source[finding.range()], finding.word());
        assert_eq!(&source[finding.token_range()], finding.token());
    }

    #[test]
    fn checks_one_identifier_and_exposes_a_whole_identifier_suggestion() {
        let dictionary =
            WordList::new(["OAuth", "Authentication", "Provider"]).expect("test words are valid");
        let analyzer = Analyzer::builder(&dictionary).build();

        let analysis = analyzer.check_identifier("OAuthAuthentcationProvider");
        let finding = analysis.findings().first().expect("the typo is reported");

        assert_eq!(finding.word(), "Authentcation");
        assert_eq!(
            finding.whole_identifier_suggestion("authentication"),
            Some("OAuthAuthenticationProvider".to_owned())
        );
    }

    #[test]
    fn normalizes_nfd_lookup_and_keeps_apostrophes_in_prose_words() {
        let dictionary = WordList::new(["café", "don't"]).expect("test words are valid");
        let analyzer = Analyzer::builder(&dictionary).build();
        let source = "cafe\u{301} don't typo";

        let analysis = analyzer.check(&Document::new(source));
        let findings = analysis.findings();

        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].word(), "typo");
        assert_eq!(&source[findings[0].range()], "typo");
    }

    #[test]
    fn ignores_default_machine_tokens_and_full_regex_matches() {
        let dictionary = WordList::new(["generated", "token"]).expect("test words are valid");
        let analyzer = Analyzer::builder(&dictionary)
            .ignore_pattern("generated_[A-Za-z]+")
            .expect("pattern is valid")
            .build();
        let source = "https://example.com maintainer@example.com 0xdeadbeef crates/ferrolex-code/src/lib.rs QXV0aGVudGljYXRpb25Qcm92aWRlcg== generated_value";

        assert!(analyzer.check(&Document::new(source)).findings().is_empty());
    }

    #[test]
    fn anchors_ignore_patterns_before_compilation() {
        let dictionary =
            WordList::new(std::iter::empty::<&str>()).expect("empty dictionary is valid");
        let analyzer = Analyzer::builder(&dictionary)
            .ignore_pattern("foo|foobar")
            .expect("pattern is valid")
            .build();

        assert!(
            analyzer
                .check(&Document::new("foobar"))
                .findings()
                .is_empty()
        );
    }

    #[test]
    fn directives_only_apply_inside_configured_comments() {
        let dictionary = WordList::new(["known"]).expect("test words are valid");
        let analyzer = Analyzer::builder(&dictionary).build();
        let source = "// ferrolex:ignore local\nlocal typo\n// ferrolex:disable\ntypo\n// ferrolex:enable\ntypo";

        let analysis =
            analyzer.check(&Document::new(source).with_comment_syntax(CommentSyntax::line("//")));

        assert_eq!(
            analysis
                .findings()
                .iter()
                .map(super::Finding::word)
                .collect::<Vec<_>>(),
            ["typo", "typo"]
        );
        assert!(
            analyzer
                .check(&Document::new(source))
                .findings()
                .iter()
                .any(|finding| finding.word() == "local")
        );
    }

    #[test]
    fn directives_in_trailing_comments_are_ignored() {
        let dictionary = WordList::new(["known"]).expect("test words are valid");
        let analyzer = Analyzer::builder(&dictionary).build();
        let source = "let value = 1; // ferrolex:ignore typo\ntypo";

        let analysis =
            analyzer.check(&Document::new(source).with_comment_syntax(CommentSyntax::line("//")));

        assert!(analysis.directive_diagnostics().is_empty());
        assert!(
            analysis
                .findings()
                .iter()
                .any(|finding| finding.word() == "typo")
        );
    }

    #[test]
    fn recognizes_html_comment_directives() {
        let dictionary = WordList::new(["known"]).expect("test words are valid");
        let analyzer = Analyzer::builder(&dictionary).build();
        let source = "<!-- ferrolex:ignore typo -->\ntypo";

        assert!(
            analyzer
                .check(&Document::new(source).with_comment_syntax(CommentSyntax::Html))
                .findings()
                .is_empty()
        );
    }

    #[test]
    fn reports_malformed_directives_without_stopping_analysis() {
        let dictionary = WordList::new(["known"]).expect("test words are valid");
        let analyzer = Analyzer::builder(&dictionary).build();
        let source = "# ferrolex:ignore\nunknown";

        let analysis =
            analyzer.check(&Document::new(source).with_comment_syntax(CommentSyntax::line("#")));

        assert_eq!(
            analysis.directive_diagnostics()[0].problem(),
            DirectiveProblem::MissingIgnoredWords
        );
        assert_eq!(analysis.findings()[0].word(), "unknown");
    }

    #[test]
    fn project_overlay_participates_in_code_analysis_immediately() {
        let base = WordList::new(["Project"]).expect("test words are valid");
        let overlay = UserDictionary::new(Normalization::Exact);
        overlay.insert("Ferrolex").expect("word is valid");
        let checker = Checker::builder()
            .dictionary(base)
            .dictionary(overlay)
            .build();
        let analyzer = Analyzer::builder(&checker).build();

        assert!(
            analyzer
                .check(&Document::new("FerrolexProject"))
                .findings()
                .is_empty()
        );
    }

    #[test]
    fn recombines_identifier_suggestions_with_segment_casing() {
        let dictionary = WordList::new(["OAuth", "Provider"]).expect("test words");
        let analyzer = Analyzer::builder(&dictionary).build();
        let analysis = analyzer.check(&Document::new("OAuthAuthentcationProvider"));
        let finding = analysis.findings().first().expect("one misspelled segment");

        assert_eq!(
            recombine_identifier_suggestion(finding, "authentication"),
            Some("OAuthAuthenticationProvider".to_owned())
        );
    }
}
