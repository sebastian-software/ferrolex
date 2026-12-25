//! The configuration file of a project.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::{self, Display, Write as _};

use crate::{CommentSyntax, SingleLetterPrefix, TokenClass};

/// A small, deterministic project-level analysis policy.
///
/// The text form is deliberately line-oriented so it can be stored as
/// `.ferrolex/config` without introducing a generic configuration dependency:
/// `ignore-word = value`, `ignore-pattern = regex`,
/// `minimum-word-length = number`, `single-letter-prefix = join|separate`,
/// `include = glob`, and `exclude = glob`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProjectConfig {
    pub(crate) ignored_words: BTreeSet<Box<str>>,
    pub(crate) ignored_patterns: BTreeSet<Box<str>>,
    pub(crate) minimum_word_length: Option<usize>,
    pub(crate) single_letter_prefix: Option<SingleLetterPrefix>,
    include_patterns: BTreeSet<Box<str>>,
    exclude_patterns: BTreeSet<Box<str>>,
    pub(crate) ignored_classes: BTreeSet<TokenClass>,
    pub(crate) checked_classes: BTreeSet<TokenClass>,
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
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            config
                .read_line(line)
                .map_err(|message| ProjectConfigError::InvalidLine {
                    line: index + 1,
                    message,
                })?;
        }
        Ok(config)
    }

    /// Reads one setting, or returns what is wrong with it.
    fn read_line(&mut self, line: &str) -> Result<(), String> {
        let (key, value) = line.split_once('=').ok_or("expected `key = value`")?;
        let (key, value) = (key.trim(), value.trim());
        if value.is_empty() {
            return Err("value must not be empty".to_owned());
        }
        let class = || {
            TokenClass::from_config_name(value)
                .ok_or_else(|| format!("unknown token class `{value}`"))
        };
        match key {
            "ignore-word" => _ = self.ignored_words.insert(value.into()),
            "ignore-pattern" => _ = self.ignored_patterns.insert(value.into()),
            "minimum-word-length" => {
                let length = value
                    .parse()
                    .map_err(|_| "minimum-word-length must be a non-negative integer")?;
                self.minimum_word_length = Some(length);
            }
            "single-letter-prefix" => {
                self.single_letter_prefix = Some(match value {
                    "join" => SingleLetterPrefix::Join,
                    "separate" => SingleLetterPrefix::Separate,
                    _ => return Err("single-letter-prefix must be `join` or `separate`".to_owned()),
                });
            }
            "include" => _ = self.include_patterns.insert(value.into()),
            "exclude" => _ = self.exclude_patterns.insert(value.into()),
            "ignore-class" => _ = self.ignored_classes.insert(class()?),
            "check-class" => _ = self.checked_classes.insert(class()?),
            "dictionary" => _ = self.dictionary_paths.insert(value.into()),
            "compiled-dictionary" => _ = self.compiled_dictionary_paths.insert(value.into()),
            "hunspell" => _ = self.hunspell_paths.insert(value.into()),
            "comment-syntax" => {
                self.comment_syntax = Some(match (value, value.strip_prefix("line:")) {
                    ("none", _) => CommentSyntax::None,
                    ("html", _) => CommentSyntax::Html,
                    (_, Some(prefix)) if !prefix.is_empty() => CommentSyntax::line(prefix),
                    _ => return Err("comment-syntax must be `html` or `line:<prefix>`".to_owned()),
                });
            }
            _ => return Err(format!("unknown key `{key}`")),
        }
        Ok(())
    }

    /// Serializes this configuration in canonical deterministic order.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut text = ConfigText::default();
        text.add("ignore-word", &self.ignored_words);
        text.add("ignore-pattern", &self.ignored_patterns);
        text.add("minimum-word-length", self.minimum_word_length);
        text.add(
            "single-letter-prefix",
            self.single_letter_prefix.map(|prefix| match prefix {
                SingleLetterPrefix::Join => "join",
                SingleLetterPrefix::Separate => "separate",
            }),
        );
        text.add("include", &self.include_patterns);
        text.add("exclude", &self.exclude_patterns);
        let names = |classes: &BTreeSet<TokenClass>| -> Vec<_> {
            classes.iter().map(|class| class.config_name()).collect()
        };
        text.add("ignore-class", names(&self.ignored_classes));
        text.add("check-class", names(&self.checked_classes));
        text.add("dictionary", &self.dictionary_paths);
        text.add("compiled-dictionary", &self.compiled_dictionary_paths);
        text.add("hunspell", &self.hunspell_paths);
        text.add(
            "comment-syntax",
            self.comment_syntax.as_ref().map(|syntax| match syntax {
                CommentSyntax::None => "none".to_owned(),
                CommentSyntax::Html => "html".to_owned(),
                CommentSyntax::Line(prefix) => format!("line:{prefix}"),
            }),
        );
        text.0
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

#[derive(Default)]
struct ConfigText(String);

impl ConfigText {
    fn add<T: Display>(&mut self, key: &str, values: impl IntoIterator<Item = T>) {
        for value in values {
            writeln!(self.0, "{key} = {value}").expect("writing to a string cannot fail");
        }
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

impl Display for ProjectConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLine { line, message } => {
                write!(formatter, "project config line {line}: {message}")
            }
        }
    }
}

impl Error for ProjectConfigError {}
