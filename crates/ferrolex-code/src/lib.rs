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

mod analyzer;
mod config;
mod document;
mod finding;
mod identifier;
#[cfg(test)]
mod tests;
mod token;

pub use analyzer::{Analyzer, AnalyzerBuilder, AnalyzerConfigError};
pub use config::{ProjectConfig, ProjectConfigError};
pub use document::{CommentSyntax, DirectiveDiagnostic, DirectiveProblem, Document};
pub use finding::{Analysis, Finding};
pub use identifier::{
    IdentifierSegment, IdentifierSplitConfig, SingleLetterPrefix, split_identifier,
};
pub use token::TokenClass;
