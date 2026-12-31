//! Character functions with the semantics of `java.lang.Character` and
//! `java.lang.String`.
//!
//! Lucene inherits its notion of case, letters, white space, and splitting from
//! the Java runtime. Rust's functions with similar names differ for hundreds of
//! characters, so the engine uses these instead. Characters outside the Basic
//! Multilingual Plane have neither case nor class, because Lucene only ever sees
//! their two surrogate halves.

use crate::char_data::{CLASSES, DIGIT_ZEROS, PAGE_INDEX, PAGES, SPECIAL_UPPER};

/// Exact inline key for common suggestion candidates. Zero pads the unused
/// tail, so words containing NUL must use the full character slice instead.
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(crate) struct ShortWord([u8; 16]);

impl ShortWord {
    pub(crate) fn new(word: &[char]) -> Option<Self> {
        let mut key = [0; 16];
        for (slot, &c) in key.get_mut(..word.len())?.iter_mut().zip(word) {
            if c == '\0' {
                return None;
            }
            *slot = u8::try_from(c).ok()?;
        }
        Some(Self(key))
    }
}

/// Hardly any word is longer.
const MAX_BUFFERED_LENGTH: usize = 48;

const UPPER: u8 = 1;
const LOWER: u8 = 2;
const LETTER: u8 = 4;

fn class(c: char) -> (u8, i32, i32) {
    match u16::try_from(u32::from(c)) {
        Ok(unit) => {
            let [page, low] = unit.to_be_bytes();
            let page = &PAGES[usize::from(PAGE_INDEX[usize::from(page)])];
            CLASSES[usize::from(page[usize::from(low)])]
        }
        Err(_) => (0, 0, 0),
    }
}

fn shift(c: char, distance: i32) -> char {
    u32::from(c)
        .checked_add_signed(distance)
        .and_then(char::from_u32)
        .unwrap_or(c)
}

/// `Character.toUpperCase(char)`: always exactly one character.
pub(crate) fn to_upper(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_uppercase();
    }
    shift(c, class(c).1)
}

/// `Character.toLowerCase(char)`: always exactly one character.
pub(crate) fn to_lower(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    shift(c, class(c).2)
}

/// `Character.isUpperCase(char)`.
pub(crate) fn is_upper(c: char) -> bool {
    class(c).0 & UPPER != 0
}

/// `Character.isLowerCase(char)`.
pub(crate) fn is_lower(c: char) -> bool {
    class(c).0 & LOWER != 0
}

/// `Character.isLetter(char)`.
pub(crate) fn is_letter(c: char) -> bool {
    class(c).0 & LETTER != 0
}

/// `Character.isWhitespace(char)`: no non-breaking spaces, but the separators
/// U+001C to U+001F.
pub(crate) fn is_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}'
            | '\u{1c}'..='\u{20}'
            | '\u{1680}'
            | '\u{2000}'..='\u{2006}'
            | '\u{2008}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

/// `String.toUpperCase(Locale.ROOT)`: may be longer than the input.
pub(crate) fn to_upper_string(word: &[char]) -> Vec<char> {
    let mut upper = Vec::with_capacity(word.len());
    for &c in word {
        if c.is_ascii() {
            upper.push(c.to_ascii_uppercase());
        } else if let Ok(index) = SPECIAL_UPPER.binary_search_by_key(&c, |&(from, _)| from) {
            upper.extend(SPECIAL_UPPER[index].1.chars());
        } else {
            upper.push(to_upper(c));
        }
    }
    upper
}

/// Whether `c` matches `\s` in a Java regular expression.
pub(crate) fn is_regex_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r')
}

/// `String.split("\\s+")`: a leading separator yields a leading empty part,
/// trailing empty parts are dropped.
pub(crate) fn split_by_space(line: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find(is_regex_space) {
        parts.push(&rest[..start]);
        rest = rest[start..].trim_start_matches(is_regex_space);
    }
    if !rest.is_empty() || parts.is_empty() {
        parts.push(rest);
    }
    if parts.iter().all(|part| part.is_empty()) && !line.is_empty() {
        parts.clear();
    }
    parts
}

/// `String.trim()`: removes everything up to U+0020 at both ends.
pub(crate) fn trim(text: &str) -> &str {
    text.trim_matches(|c| c <= ' ')
}

/// `String.strip()`.
pub(crate) fn strip(text: &str) -> &str {
    text.trim_matches(is_whitespace)
}

/// `String.isBlank()`.
pub(crate) fn is_blank(text: &str) -> bool {
    text.chars().all(is_whitespace)
}

/// `Integer.parseInt(String)`: accepts a sign and the decimal digits of every
/// script.
pub(crate) fn parse_int(text: &str) -> Option<i32> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    if digits.is_empty() {
        return None;
    }
    let mut value = 0_i64;
    for c in digits.chars() {
        value = value * 10 + i64::from(digit(c)?);
        if value > i64::from(i32::MAX) + 1 {
            return None;
        }
    }
    i32::try_from(if negative { -value } else { value }).ok()
}

fn digit(c: char) -> Option<u32> {
    if c.is_ascii() {
        return c.to_digit(10);
    }
    let index = DIGIT_ZEROS.partition_point(|&zero| zero <= c);
    let zero = *DIGIT_ZEROS.get(index.checked_sub(1)?)?;
    Some(u32::from(c) - u32::from(zero)).filter(|&value| value < 10)
}

pub(crate) fn to_chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

/// Passes the characters of a text to a function. Only long texts need an allocation.
pub(crate) fn with_chars<T>(text: &str, read: impl FnOnce(&[char]) -> T) -> T {
    let mut buffer = ['\0'; MAX_BUFFERED_LENGTH];
    let mut length = 0;
    for c in text.chars() {
        let Some(slot) = buffer.get_mut(length) else {
            return read(&to_chars(text));
        };
        *slot = c;
        length += 1;
    }
    read(&buffer[..length])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_case_like_java() {
        assert_eq!(to_upper('ß'), 'ß');
        assert_eq!(to_upper('ŉ'), 'ŉ');
        assert_eq!(to_upper('ᾀ'), 'ᾈ');
        assert_eq!(to_lower('İ'), 'i');
        assert_eq!(to_lower('Σ'), 'σ');
        assert_eq!(to_upper('𐐨'), '𐐨');
        assert!(is_upper('Ⓐ'));
        assert!(is_lower('ª'));
        assert!(!is_letter('Ⅷ'));
    }

    #[test]
    fn upper_cases_strings_like_java() {
        let upper = |word: &str| -> String {
            to_upper_string(&word.chars().collect::<Vec<_>>())
                .into_iter()
                .collect()
        };
        assert_eq!(upper("straße"), "STRASSE");
        assert_eq!(upper("ŉ"), "ʼN");
        assert_eq!(upper("éa"), "ÉA");
    }

    #[test]
    fn passes_all_characters_of_a_text() {
        for length in [0, 1, MAX_BUFFERED_LENGTH, MAX_BUFFERED_LENGTH + 1, 1000] {
            let text: String = "aß𐐨".chars().cycle().take(length).collect();
            with_chars(&text, |chars| assert_eq!(chars, to_chars(&text)));
        }
    }

    #[test]
    fn splits_like_java() {
        assert_eq!(split_by_space("a  b\tc"), ["a", "b", "c"]);
        assert_eq!(split_by_space(" a b "), ["", "a", "b"]);
        assert_eq!(split_by_space(""), [""]);
        assert_eq!(split_by_space("  "), [] as [&str; 0]);
        assert_eq!(split_by_space("a\u{a0}b"), ["a\u{a0}b"]);
    }

    #[test]
    fn trims_like_java() {
        assert_eq!(trim("\u{1} a\u{a0} "), "a\u{a0}");
        assert_eq!(strip("\u{2003}a\u{1f}"), "a");
        assert!(is_blank(" \u{3000}"));
        assert!(!is_blank("\u{a0}"));
    }

    #[test]
    fn parses_integers_like_java() {
        assert_eq!(parse_int("+12"), Some(12));
        assert_eq!(parse_int("-2147483648"), Some(i32::MIN));
        assert_eq!(parse_int("2147483648"), None);
        assert_eq!(parse_int("१२"), Some(12));
        assert_eq!(parse_int("2$"), None);
        assert_eq!(parse_int(""), None);
        assert_eq!(parse_int("-"), None);
    }

    #[test]
    fn short_words_preserve_case_and_reject_ambiguous_or_oversized_keys() {
        let key = |text: &str| ShortWord::new(&text.chars().collect::<Vec<_>>());
        assert!(key("Ärger") != key("ärger"));
        assert!(key("a") != key("aa"));
        assert!(key("a\0").is_none());
        assert!(key("ā").is_none());
        assert!(key("ÿ").is_some());
        assert!(ShortWord::new(&['ß'; 16]).is_some());
        assert!(ShortWord::new(&['ß'; 17]).is_none());
    }
}
