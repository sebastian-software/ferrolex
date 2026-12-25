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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/AffixCondition.java and
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/AffixKind.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Conditions of affix rules.

use crate::pattern::{CharClass, MAX_TEXT_LENGTH, Pattern, PatternError, parse_java, parse_lucene};
use crate::timeout::{Checked, Stopped, TimeLimit, spend};

/// Whether an affix stands before or after the stem.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum AffixKind {
    /// A text that is added at the start of a word.
    Prefix,
    /// A text that is added at the end of a word.
    Suffix,
}

/// Checks the "condition" part of an affix definition, as in
/// `PFX flag stripping prefix [condition [morphological_fields...]]`.
#[derive(Debug)]
pub(crate) enum AffixCondition {
    AlwaysTrue,
    AlwaysFalse,
    /// The stem starts or ends with this text.
    Substring {
        kind: AffixKind,
        text: Box<[char]>,
    },
    /// The outer characters of the stem belong to these classes.
    Sequence {
        kind: AffixKind,
        classes: Box<[CharClass]>,
    },
    /// The given number of outer characters matches a pattern.
    Pattern {
        kind: AffixKind,
        pattern: Pattern,
        length: usize,
    },
}

/// How much work the check of the strip text can be, see [`TimeLimit::spend`]. The
/// conditions in real dictionaries need less than 100.
const MAX_STRIP_WORK: usize = 100_000;

/// The key of conditions that need no check.
pub(crate) const ALWAYS_TRUE_KEY: &str = ".*";

impl AffixCondition {
    /// Whether the given word matches this condition as a stem with both "strip"
    /// and "affix" removed.
    pub(crate) fn accepts_stem(
        &self,
        stem: &[char],
        time_limit: Option<&TimeLimit>,
    ) -> Checked<bool> {
        Ok(match self {
            Self::AlwaysTrue => true,
            Self::AlwaysFalse => false,
            Self::Substring { kind, text } => match kind {
                AffixKind::Prefix => stem.starts_with(text),
                AffixKind::Suffix => stem.ends_with(text),
            },
            Self::Sequence { kind, classes } => {
                let Some(part) = outer_part(stem, *kind, classes.len()) else {
                    return Ok(false);
                };
                for (&c, class) in part.iter().zip(classes) {
                    spend(time_limit, class.size())?;
                    if !class.contains(c) {
                        return Ok(false);
                    }
                }
                true
            }
            Self::Pattern {
                kind,
                pattern,
                length,
            } => match outer_part(stem, *kind, *length) {
                Some(part) => pattern.matches(part, time_limit)?,
                None => false,
            },
        })
    }

    /// A key to deduplicate the same triples of condition, strip, and kind. For
    /// trivial conditions that need no check it is [`ALWAYS_TRUE_KEY`].
    pub(crate) fn unique_key(kind: AffixKind, strip: &str, condition: &str) -> String {
        let is_trivial = condition == "."
            || match kind {
                AffixKind::Prefix => strip.starts_with(condition),
                AffixKind::Suffix => strip.ends_with(condition) && !is_regexp(condition),
            };
        if is_trivial {
            ALWAYS_TRUE_KEY.to_owned()
        } else {
            format!("{condition} {kind:?} {strip}")
        }
    }

    /// Analyzes a condition and returns an object able to check it efficiently.
    pub(crate) fn compile(
        kind: AffixKind,
        strip: &str,
        condition: &str,
    ) -> Result<Self, PatternError> {
        if !is_regexp(condition) {
            let rest = match kind {
                AffixKind::Suffix => condition.strip_suffix(strip),
                AffixKind::Prefix => condition.strip_prefix(strip),
            };
            return Ok(rest.map_or(Self::AlwaysFalse, |rest| Self::Substring {
                kind,
                text: rest.chars().collect(),
            }));
        }
        let mut condition = condition.to_owned();
        if let Some(last_bracket) = condition.rfind('[')
            && !condition[last_bracket..].contains(']')
        {
            // An unclosed [ is tolerated by Hunspell and occurs in some
            // dictionaries.
            condition.push(']');
        }
        match Self::compile_pattern(kind, strip, &condition) {
            Err(CompileError::StripNeverMatches) => Ok(Self::AlwaysFalse),
            Err(CompileError::Pattern(error)) => Err(error),
            Ok(condition) => Ok(condition),
        }
    }

    fn compile_pattern(
        kind: AffixKind,
        strip: &str,
        condition: &str,
    ) -> Result<Self, CompileError> {
        let ends = char_pattern_ends(condition)?;
        let strip: Vec<char> = strip.chars().collect();
        if ends.len() <= strip.len() {
            let pattern = match kind {
                AffixKind::Prefix => format!(".*{condition}"),
                AffixKind::Suffix => format!("{condition}.*"),
            };
            check_strip(&pattern, &strip)?;
            return Ok(Self::AlwaysTrue);
        }
        let stem_length = ends.len() - strip.len();
        let split_after = match kind {
            AffixKind::Prefix => strip.len(),
            AffixKind::Suffix => stem_length,
        };
        let split = split_after.checked_sub(1).map_or(0, |last| ends[last]);
        let (before, after) = condition.split_at(split);
        let (strip_part, stem_part) = match kind {
            AffixKind::Prefix => (before, after),
            AffixKind::Suffix => (after, before),
        };
        check_strip(strip_part, &strip)?;
        let pattern = parse_lucene(&escape_dash(stem_part)).map_err(CompileError::Pattern)?;
        Ok(match pattern.as_sequence() {
            Some(classes) if classes.len() == stem_length => Self::Sequence {
                kind,
                classes: classes.into_boxed_slice(),
            },
            // A sequence of a different length never matches.
            Some(_) => Self::AlwaysFalse,
            None if stem_length > MAX_TEXT_LENGTH => return Err(CompileError::too_long()),
            None => Self::Pattern {
                kind,
                pattern,
                length: stem_length,
            },
        })
    }
}

enum CompileError {
    StripNeverMatches,
    Pattern(PatternError),
}

impl CompileError {
    fn too_long() -> Self {
        Self::Pattern(PatternError("too long".to_owned()))
    }
}

/// Checks the part of the condition that covers the strip text. An invalid pattern
/// matches nothing.
fn check_strip(pattern: &str, strip: &[char]) -> Result<(), CompileError> {
    if strip.len() > MAX_TEXT_LENGTH {
        return Err(CompileError::too_long());
    }
    let Ok(pattern) = parse_java(pattern) else {
        return Err(CompileError::StripNeverMatches);
    };
    let limit = TimeLimit::after_work(MAX_STRIP_WORK);
    match pattern.matches(strip, Some(&limit)) {
        Ok(true) => Ok(()),
        Ok(false) => Err(CompileError::StripNeverMatches),
        Err(Stopped) => Err(CompileError::Pattern(PatternError(
            "too complex".to_owned(),
        ))),
    }
}

/// The `length` characters of the stem that touched the affix.
fn outer_part(stem: &[char], kind: AffixKind, length: usize) -> Option<&[char]> {
    match kind {
        AffixKind::Prefix => stem.get(..length),
        AffixKind::Suffix => stem.get(stem.len().checked_sub(length)?..),
    }
}

/// The end of every character or bracket expression in the condition.
fn char_pattern_ends(condition: &str) -> Result<Vec<usize>, CompileError> {
    let mut ends = Vec::new();
    let mut position = 0;
    while let Some(c) = condition[position..].chars().next() {
        position += c.len_utf8();
        if c == '[' {
            let closing = condition[position..].find(']').ok_or_else(|| {
                CompileError::Pattern(PatternError("malformed condition".to_owned()))
            })?;
            position += closing + 1;
        }
        ends.push(position);
    }
    Ok(ends)
}

fn is_regexp(condition: &str) -> bool {
    condition.contains(['[', '.', '-'])
}

/// "dash hasn't got special meaning" (we must escape it).
fn escape_dash(pattern: &str) -> String {
    // Some dictionaries already escape the dash (e.g. pt_PT), so an escaped
    // character has to stay as it is.
    let mut escaped = String::with_capacity(pattern.len());
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        match c {
            '-' => escaped.push_str("\\-"),
            '\\' => {
                escaped.push('\\');
                escaped.extend(chars.next());
            }
            c => escaped.push(c),
        }
    }
    escaped
}
