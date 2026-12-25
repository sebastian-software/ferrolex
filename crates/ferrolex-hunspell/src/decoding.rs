//! Decoding of dictionary files with the semantics of Java's charset decoders.

use std::borrow::Cow;

use crate::charset_data::{CHARSETS, SingleByteCharset};

const REPLACEMENT: char = '\u{fffd}';
const UNDEFINED: u16 = 0xffff;

/// A charset named by the `SET` directive.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Charset {
    Utf8,
    SingleByte(&'static SingleByteCharset),
}

/// A byte without a character in the declared charset.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct UndefinedByte {
    pub(crate) byte: u8,
    pub(crate) offset: usize,
}

impl Charset {
    /// The charset of files that declare none.
    pub(crate) fn iso_8859_1() -> Self {
        Self::named("ISO-8859-1").expect("the generated table contains ISO-8859-1")
    }

    /// Finds a charset by one of the names Java and Lucene know.
    pub(crate) fn named(name: &str) -> Option<Self> {
        let name = match name {
            "microsoft-cp1251" => "windows-1251",
            "TIS620-2533" => "TIS-620",
            "ISO8859-14" => {
                return CHARSETS
                    .iter()
                    .find(|charset| charset.name == name)
                    .map(Self::SingleByte);
            }
            name => name,
        };
        let name = name.to_ascii_lowercase();
        if matches!(name.as_str(), "utf-8" | "utf8" | "unicode-1-1-utf-8") {
            return Some(Self::Utf8);
        }
        CHARSETS
            .iter()
            .find(|charset| charset.aliases.contains(&name.as_str()))
            .map(Self::SingleByte)
    }

    /// The name used when comparing two `SET` directives. Lucene's own decoder for
    /// ISO8859-14 pretends to be ISO-8859-1.
    pub(crate) fn reported_name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::SingleByte(charset) if charset.name == "ISO8859-14" => "ISO-8859-1",
            Self::SingleByte(charset) => charset.name,
        }
    }

    /// Decodes a file. Malformed UTF-8 is replaced, while a byte that has no
    /// character in a single-byte charset is an error.
    pub(crate) fn decode(self, bytes: &[u8]) -> Result<Cow<'_, str>, UndefinedByte> {
        match self {
            Self::Utf8 => Ok(decode_utf8(bytes)),
            Self::SingleByte(charset) => {
                let mut text = String::with_capacity(bytes.len() + bytes.len() / 8);
                for (offset, &byte) in bytes.iter().enumerate() {
                    if byte < 0x80 {
                        text.push(char::from(byte));
                        continue;
                    }
                    let unit = charset.high[usize::from(byte - 0x80)];
                    let c = char::from_u32(u32::from(unit))
                        .filter(|_| unit != UNDEFINED)
                        .ok_or(UndefinedByte { byte, offset })?;
                    text.push(c);
                }
                Ok(Cow::Owned(text))
            }
        }
    }
}

/// Decodes UTF-8 and replaces malformed input in the same units as Java. This
/// matters because some dictionaries contain malformed flags, and the number of
/// replacement characters becomes the number of flags.
pub(crate) fn decode_utf8(bytes: &[u8]) -> Cow<'_, str> {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(text);
    }
    let mut text = String::with_capacity(bytes.len());
    let mut rest = bytes;
    loop {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                text.push_str(valid);
                return Cow::Owned(text);
            }
            Err(error) => {
                let (valid, malformed) = rest.split_at(error.valid_up_to());
                text.push_str(std::str::from_utf8(valid).unwrap_or_default());
                text.push(REPLACEMENT);
                rest = &malformed[malformed_length(malformed)..];
            }
        }
    }
}

/// The number of bytes Java replaces with one character.
fn malformed_length(bytes: &[u8]) -> usize {
    let is_continuation = |index: usize| bytes.get(index).is_some_and(|b| b & 0xc0 == 0x80);
    let first = bytes[0];
    let second = bytes.get(1).copied();
    match first {
        0xe0..=0xef => {
            let bad_second =
                !is_continuation(1) || first == 0xe0 && second.is_some_and(|b| b & 0xe0 == 0x80);
            if bad_second {
                1
            } else if is_continuation(2) {
                // A complete surrogate is replaced as a whole.
                3
            } else {
                2
            }
        }
        0xf0..=0xf7 => {
            let bad_second = first > 0xf4
                || !is_continuation(1)
                || first == 0xf0 && second.is_some_and(|b| b < 0x90)
                || first == 0xf4 && second.is_some_and(|b| b & 0xf0 != 0x80);
            if bad_second {
                1
            } else if is_continuation(2) {
                3
            } else {
                2
            }
        }
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_charsets_by_java_and_lucene_names() {
        for (name, reported) in [
            ("ISO8859-1", "ISO-8859-1"),
            ("iso8859-2", "ISO-8859-2"),
            ("microsoft-cp1251", "windows-1251"),
            ("TIS620-2533", "TIS-620"),
            ("KOI8-R", "KOI8-R"),
            ("ISO8859-14", "ISO-8859-1"),
            ("UTF-8", "UTF-8"),
        ] {
            let charset = Charset::named(name).expect(name);
            assert_eq!(charset.reported_name(), reported);
        }
        for name in ["ISO8859-10", "Microsoft-CP1251", "ISCII-DEVANAGARI", ""] {
            assert!(Charset::named(name).is_none(), "{name}");
        }
    }

    #[test]
    fn latin_1_keeps_control_characters() {
        let decoded = Charset::iso_8859_1().decode(b"a\x80\xff").unwrap();
        assert_eq!(decoded, "a\u{80}\u{ff}");
    }

    #[test]
    fn undefined_bytes_are_errors() {
        let error = Charset::named("windows-1252")
            .unwrap()
            .decode(b"ab\x81")
            .unwrap_err();
        assert_eq!(
            error,
            UndefinedByte {
                byte: 0x81,
                offset: 2
            }
        );
    }

    #[test]
    fn replaces_malformed_utf8_like_java() {
        for (bytes, expected) in [
            (&b"a\xffb"[..], "a\u{fffd}b"),
            (b"\xc0\xaf", "\u{fffd}\u{fffd}"),
            (b"\xed\xa0\x80", "\u{fffd}"),
            (b"\xe0\x80\x80", "\u{fffd}\u{fffd}\u{fffd}"),
            (b"\xe2\x82", "\u{fffd}"),
            (b"\xe2\x82x", "\u{fffd}x"),
            (b"\xf0\x9f\x98", "\u{fffd}"),
            (b"\xf0\x9f\x98x", "\u{fffd}x"),
            (
                b"\xf8\x88\x80\x80\x80",
                "\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}",
            ),
        ] {
            assert_eq!(decode_utf8(bytes), expected, "{bytes:x?}");
        }
    }
}
