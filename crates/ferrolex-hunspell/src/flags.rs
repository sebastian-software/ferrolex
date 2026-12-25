// Licensed to the Apache Software Foundation (ASF) under one or more
// contributor license agreements. See the NOTICE file distributed with
// this work for additional information regarding copyright ownership.
// The ASF licenses this file to You under the Apache License, Version 2.0
// (the "License"); you may not use this file except in compliance with
// the License. You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.
//
// Modified by Sebastian Software GmbH: translated from Java to Rust from
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/Dictionary.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Parsing and printing of the flags in affix and dictionary files.

use crate::decoding::decode_utf8;

/// A flag: one UTF-16 code unit, two ASCII characters, or a number.
pub(crate) type Flag = u16;

/// The value of a directive that was never given.
pub(crate) const FLAG_UNSET: Flag = 0;

/// Flags from here on are reserved for the engine itself.
pub(crate) const DEFAULT_FLAGS: Flag = 65510;

/// Marks the capitalized variants the loader adds for mixed-case words. Hunspell
/// calls it `ONLYUPCASEFLAG`.
pub(crate) const HIDDEN_FLAG: Flag = 65511;

/// The flags in the continuation class of an affix that are checked whenever the affix
/// is removed from a word.
#[derive(Clone, Copy, Debug)]
pub(crate) enum SpecialFlag {
    Circumfix,
    CompoundForbid,
    CompoundPermit,
    NeedAffix,
    OnlyInCompound,
}

impl SpecialFlag {
    const ALL: [Self; 5] = [
        Self::Circumfix,
        Self::CompoundForbid,
        Self::CompoundPermit,
        Self::NeedAffix,
        Self::OnlyInCompound,
    ];
}

/// A set of [`SpecialFlag`]s.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SpecialFlags(u8);

impl SpecialFlags {
    /// The special flags for which the function returns `true`.
    pub(crate) fn matching(is_contained: impl Fn(SpecialFlag) -> bool) -> Self {
        Self(
            SpecialFlag::ALL
                .into_iter()
                .filter(|&flag| is_contained(flag))
                .fold(0, |set, flag| set | 1 << flag as u8),
        )
    }

    pub(crate) fn contains(self, flag: SpecialFlag) -> bool {
        self.0 & 1 << flag as u8 != 0
    }

    pub(crate) fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// How the `FLAG` directive says flags are written.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum FlagParsing {
    /// Every UTF-16 code unit is a flag.
    #[default]
    Simple,
    /// Flags are UTF-8 even though the rest of the file is in the default 8-bit
    /// charset.
    DefaultAsUtf8,
    /// Decimal numbers separated by commas.
    Num,
    /// Two ASCII characters per flag.
    Long,
}

impl FlagParsing {
    pub(crate) fn parse_flag(self, raw: &str) -> Result<Flag, String> {
        self.parse_flags(raw)?
            .first()
            .copied()
            .ok_or_else(|| format!("expected a flag, got: {raw:?}"))
    }

    pub(crate) fn parse_flags(self, raw: &str) -> Result<Vec<Flag>, String> {
        match self {
            Self::Simple => Ok(raw.encode_utf16().collect()),
            Self::DefaultAsUtf8 => {
                let bytes: Vec<u8> = raw
                    .chars()
                    .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
                    .collect();
                Ok(decode_utf8(&bytes).encode_utf16().collect())
            }
            Self::Num => parse_num_flags(raw),
            Self::Long => {
                let units: Vec<u16> = raw.encode_utf16().collect();
                let (pairs, _) = units.as_chunks::<2>();
                pairs
                    .iter()
                    .map(|&[first, second]| {
                        let bytes = [u8::try_from(first).ok()?, u8::try_from(second).ok()?];
                        Some(u16::from_be_bytes(bytes))
                    })
                    .collect::<Option<_>>()
                    .ok_or_else(|| {
                        format!("Invalid flags (LONG flags must be double ASCII): {raw}")
                    })
            }
        }
    }

    /// The representation of a flag in the files.
    pub(crate) fn print_flag(self, flag: Flag) -> String {
        match self {
            Self::Simple | Self::DefaultAsUtf8 => String::from_utf16_lossy(&[flag]),
            Self::Num => flag.to_string(),
            Self::Long => flag.to_be_bytes().map(char::from).iter().collect(),
        }
    }

    /// A sorted concatenation of the printed flags.
    #[cfg(test)]
    pub(crate) fn print_flags(self, flags: &[Flag]) -> String {
        let mut printed: Vec<String> = flags
            .iter()
            .filter(|&&flag| flag < DEFAULT_FLAGS)
            .map(|&flag| self.print_flag(flag))
            .collect();
        printed.sort();
        printed.join(if self == Self::Num { "," } else { "" })
    }
}

fn parse_num_flags(raw: &str) -> Result<Vec<Flag>, String> {
    let mut flags = Vec::new();
    for group in raw.split(',') {
        let mut digits = group.bytes().filter(u8::is_ascii_digit).peekable();
        if digits.peek().is_none() {
            // Empty flags occur in Danish, for example.
            continue;
        }
        let number = digits
            .try_fold(0_i32, |number, digit| {
                number.checked_mul(10)?.checked_add(i32::from(digit - b'0'))
            })
            .ok_or_else(|| {
                let digits: String = group.chars().filter(char::is_ascii_digit).collect();
                format!("Invalid number: {digits}")
            })?;
        let flag = Flag::try_from(number)
            .ok()
            .filter(|&flag| flag < DEFAULT_FLAGS)
            .ok_or_else(|| {
                format!("Num flags should be between 0 and {DEFAULT_FLAGS}, found {number}")
            })?;
        flags.push(flag);
    }
    Ok(flags)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_format() {
        assert_eq!(FlagParsing::Simple.parse_flags("Aé").unwrap(), [65, 233]);
        assert_eq!(FlagParsing::Long.parse_flags("Zo9").unwrap(), [0x5a6f]);
        assert_eq!(
            FlagParsing::Num.parse_flags("0,,1x2 ,3").unwrap(),
            [0, 12, 3]
        );
        assert_eq!(FlagParsing::DefaultAsUtf8.parse_flags("Ã©").unwrap(), [233]);
        assert!(FlagParsing::Num.parse_flags("65510").is_err());
        assert!(FlagParsing::Num.parse_flags("99999999999").is_err());
        assert!(FlagParsing::Long.parse_flags("Zł").is_err());
        assert!(FlagParsing::Simple.parse_flag("").is_err());
    }

    #[test]
    fn prints_sorted_flags_without_internal_ones() {
        let flags = FlagParsing::Num.print_flags(&[10, 9, HIDDEN_FLAG]);
        assert_eq!(flags, "10,9");
        assert_eq!(FlagParsing::Long.print_flags(&[0x5a6f, 0x4142]), "ABZo");
    }
}
