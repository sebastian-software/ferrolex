//! Source text and the comments in it that control the analysis.

use std::ops::Range;

/// The comment syntax used to recognize ferrolex inline directives.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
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

    /// Returns the text of a comment that is the only content of a line.
    fn comment<'source>(&self, line: &'source str) -> Option<&'source str> {
        let line = line.trim_start();
        match self {
            Self::None => None,
            Self::Line(prefix) => line.strip_prefix(prefix),
            Self::Html => line.strip_prefix("<!--")?.strip_suffix("-->"),
        }
    }
}

/// Source text and the context needed for generic analysis.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Document<'source> {
    source: &'source str,
    pub(crate) comment_syntax: CommentSyntax,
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

    pub(crate) fn lines(&self) -> impl Iterator<Item = Line<'source>> {
        let mut start = 0;
        self.source.split_inclusive('\n').map(move |full_line| {
            let line = full_line.strip_suffix('\n').unwrap_or(full_line);
            let text = line.strip_suffix('\r').unwrap_or(line);
            let line = Line { text, start };
            start += full_line.len();
            line
        })
    }
}

/// A line without its end.
#[derive(Clone, Copy)]
pub(crate) struct Line<'source> {
    pub(crate) text: &'source str,
    pub(crate) start: usize,
}

impl Line<'_> {
    pub(crate) fn range(&self) -> Range<usize> {
        self.start..self.start + self.text.len()
    }
}

/// A comment such as `ferrolex:ignore word`.
pub(crate) enum Directive<'source> {
    Ignore(Vec<&'source str>),
    Disable,
    Enable,
    Malformed(DirectiveProblem),
}

impl<'source> Directive<'source> {
    pub(crate) fn parse(line: &'source str, syntax: &CommentSyntax) -> Option<Self> {
        let comment = syntax.comment(line)?.trim_start();
        let mut parts = comment.strip_prefix("ferrolex:")?.split_whitespace();
        let name = parts.next()?;
        let arguments: Vec<_> = parts.collect();
        Some(match name {
            "ignore" if arguments.is_empty() => {
                Self::Malformed(DirectiveProblem::MissingIgnoredWords)
            }
            "ignore" => Self::Ignore(arguments),
            "disable" if arguments.is_empty() => Self::Disable,
            "enable" if arguments.is_empty() => Self::Enable,
            "disable" | "enable" => Self::Malformed(DirectiveProblem::UnexpectedArguments),
            _ => Self::Malformed(DirectiveProblem::UnknownDirective),
        })
    }
}

/// A non-fatal inline-directive error.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirectiveDiagnostic {
    range: Range<usize>,
    problem: DirectiveProblem,
}

impl DirectiveDiagnostic {
    pub(crate) fn new(range: Range<usize>, problem: DirectiveProblem) -> Self {
        Self { range, problem }
    }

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
