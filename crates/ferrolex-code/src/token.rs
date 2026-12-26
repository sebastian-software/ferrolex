//! Words between spaces and what they probably are.

use std::ops::Range;

use crate::IdentifierSplitConfig;
use crate::document::Line;
use crate::identifier::{
    base_characters, is_joiner, is_letter, is_letter_or_digit, is_word_character, segments,
};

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
    const ALL: [Self; 13] = [
        Self::NaturalWord,
        Self::Identifier,
        Self::Acronym,
        Self::Url,
        Self::Email,
        Self::Number,
        Self::Hash,
        Self::Path,
        Self::Base64,
        Self::Uuid,
        Self::Domain,
        Self::GeneratedToken,
        Self::Unknown,
    ];

    pub(crate) fn from_config_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|class| class.config_name() == name)
    }

    pub(crate) fn config_name(self) -> &'static str {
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

/// A word of the source without the punctuation around it.
pub(crate) struct RawToken<'source> {
    pub(crate) text: &'source str,
    pub(crate) range: Range<usize>,
}

pub(crate) fn raw_tokens(line: Line<'_>) -> impl Iterator<Item = RawToken<'_>> {
    line.text.split_whitespace().filter_map(move |word| {
        let ends = |character| {
            is_letter_or_digit(character) || matches!(character, '_' | '-' | '@' | '/' | '+' | '=')
        };
        // At the end, these two are punctuation and not a part of a path or a URL.
        let begins = |character| ends(character) || matches!(character, '.' | ':');
        let text = &word[word.find(begins)?..];
        let last = text.rfind(ends)?;
        let mut rest = text[last..].chars();
        let last_character = rest.next()?;
        // The marks of a letter belong to it.
        let marks = rest.take_while(|character| {
            is_letter(last_character) && (is_word_character(*character) || is_joiner(*character))
        });
        let length = last_character.len_utf8() + marks.map(char::len_utf8).sum::<usize>();
        let text = &text[..last + length];
        let start = line.start + line.text.substr_range(text)?.start;
        Some(RawToken {
            text,
            range: start..start + text.len(),
        })
    })
}

/// Classifies a token. Whether it is an identifier depends on how it is split.
pub(crate) fn classify(token: &str, split: IdentifierSplitConfig) -> TokenClass {
    if token.contains("://") || token.starts_with("www.") {
        TokenClass::Url
    } else if is_email(token) {
        TokenClass::Email
    } else if is_uuid(token) {
        TokenClass::Uuid
    } else if is_hash(token) {
        TokenClass::Hash
    } else if is_path(token) {
        TokenClass::Path
    } else if is_base64(token) {
        TokenClass::Base64
    } else if is_domain(token) {
        TokenClass::Domain
    } else if token.len() > 4 && token.starts_with("__") && token.ends_with("__") {
        TokenClass::GeneratedToken
    } else if token.chars().all(char::is_numeric) {
        TokenClass::Number
    } else if segments(token, split).nth(1).is_some() {
        TokenClass::Identifier
    } else if base_characters(token)
        .all(|character| character.is_alphabetic() && character.is_uppercase())
    {
        TokenClass::Acronym
    } else if token
        .chars()
        .all(|character| is_word_character(character) || is_joiner(character))
    {
        TokenClass::NaturalWord
    } else {
        TokenClass::Unknown
    }
}

fn is_email(token: &str) -> bool {
    token.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && domain.contains('.') && !domain.contains('@')
    })
}

fn is_uuid(token: &str) -> bool {
    let mut groups = token.split('-');
    [8, 4, 4, 4, 12].into_iter().all(|length| {
        groups
            .next()
            .is_some_and(|group| group.len() == length && is_hexadecimal(group))
    }) && groups.next().is_none()
}

fn is_hash(token: &str) -> bool {
    let prefixed = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"));
    let digits = prefixed.unwrap_or(token);
    // Without a prefix or a digit, it can also be a word such as "defaced".
    digits.len() >= 7
        && is_hexadecimal(digits)
        && (prefixed.is_some() || digits.bytes().any(|byte| byte.is_ascii_digit()))
}

fn is_hexadecimal(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_path(token: &str) -> bool {
    let mut parts = token.split(['/', '\\']);
    parts.next().is_some_and(|first| !first.is_empty())
        && parts.any(|part| !matches!(part, "" | "." | ".."))
}

fn is_base64(token: &str) -> bool {
    token.len() >= 24
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'='))
        && token.contains(['+', '/', '='])
}

fn is_domain(token: &str) -> bool {
    token.contains('.') && token.split('.').all(is_domain_label)
}

fn is_domain_label(label: &str) -> bool {
    !label.is_empty()
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}
