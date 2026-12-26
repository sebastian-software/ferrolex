//! The configuration file of a project.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::{self, Display};
use std::str::FromStr;

use crate::{CommentSyntax, SingleLetterPrefix, TokenClass};

/// A small, deterministic project-level analysis policy.
///
/// The text form is deliberately line-oriented so it can be stored as
/// `.ferrolex/config` without introducing a generic configuration dependency:
/// `ignore-word = value`, `ignore-pattern = regex`,
/// `minimum-word-length = number`, `single-letter-prefix = join|separate`,
/// `include = glob`, and `exclude = glob`.
///
/// ```
/// use ferrolex_code::ProjectConfig;
///
/// let config: ProjectConfig = "ignore-word = Ferrolex\ninclude = src/**".parse()?;
/// assert_eq!(config.include_patterns().collect::<Vec<_>>(), ["src/**"]);
/// assert_eq!(config.to_string(), "ignore-word = Ferrolex\ninclude = src/**\n");
/// # Ok::<(), ferrolex_code::ProjectConfigError>(())
/// ```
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

impl FromStr for ProjectConfig {
    type Err = ProjectConfigError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut config = Self::default();
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            config
                .read_line(line)
                .map_err(|message| ProjectConfigError {
                    line: index + 1,
                    message,
                })?;
        }
        Ok(config)
    }
}

/// Writes the text form in canonical deterministic order.
impl Display for ProjectConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut lines = Lines(formatter);
        lines.add("ignore-word", &self.ignored_words)?;
        lines.add("ignore-pattern", &self.ignored_patterns)?;
        lines.add("minimum-word-length", self.minimum_word_length)?;
        lines.add(
            "single-letter-prefix",
            self.single_letter_prefix.map(|prefix| match prefix {
                SingleLetterPrefix::Join => "join",
                SingleLetterPrefix::Separate => "separate",
            }),
        )?;
        lines.add("include", &self.include_patterns)?;
        lines.add("exclude", &self.exclude_patterns)?;
        lines.add("ignore-class", class_names(&self.ignored_classes))?;
        lines.add("check-class", class_names(&self.checked_classes))?;
        lines.add("dictionary", &self.dictionary_paths)?;
        lines.add("compiled-dictionary", &self.compiled_dictionary_paths)?;
        lines.add("hunspell", &self.hunspell_paths)?;
        lines.add(
            "comment-syntax",
            self.comment_syntax.as_ref().map(|syntax| match syntax {
                CommentSyntax::None => "none".to_owned(),
                CommentSyntax::Html => "html".to_owned(),
                CommentSyntax::Line(prefix) => format!("line:{prefix}"),
            }),
        )
    }
}

fn class_names(classes: &BTreeSet<TokenClass>) -> impl Iterator<Item = &'static str> {
    classes.iter().map(|class| class.config_name())
}

struct Lines<'formatter, 'buffer>(&'formatter mut fmt::Formatter<'buffer>);

impl Lines<'_, '_> {
    fn add<T: Display>(&mut self, key: &str, values: impl IntoIterator<Item = T>) -> fmt::Result {
        for value in values {
            writeln!(self.0, "{key} = {value}")?;
        }
        Ok(())
    }
}

/// A line of a [`ProjectConfig`] that is malformed, empty, or has an unsupported key or
/// value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectConfigError {
    line: usize,
    message: String,
}

impl ProjectConfigError {
    /// Returns the one-based number of the line.
    #[must_use]
    pub const fn line(&self) -> usize {
        self.line
    }

    /// Returns what is wrong with the line.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl Display for ProjectConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { line, message } = self;
        write!(formatter, "line {line}: {message}")
    }
}

impl Error for ProjectConfigError {}
