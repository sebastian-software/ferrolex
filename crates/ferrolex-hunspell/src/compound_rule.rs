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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/CompoundRule.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Patterns of the `COMPOUNDRULE` directive.

use crate::dictionary::Dictionary;
use crate::flag_enumerator::FlagSetId;
use crate::flags::{Flag, FlagParsing};
use crate::word_storage::Forms;

/// The flags of one part of a compound.
#[derive(Clone, Copy)]
pub(crate) enum PartFlags<'d> {
    /// Any homonym of a dictionary word.
    Forms(Forms<'d>),
    /// One particular dictionary entry.
    Entry(FlagSetId),
}

impl PartFlags<'_> {
    /// How many flag sets there are.
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Forms(forms) => forms.len(),
            Self::Entry(_) => 1,
        }
    }

    fn has_flag(self, dictionary: &Dictionary, flag: Flag) -> bool {
        match self {
            Self::Forms(forms) => dictionary.any_has_flag(forms, flag),
            Self::Entry(flag_set) => dictionary.has_flag(flag_set, flag),
        }
    }
}

/// How many parts in a row can have a flag.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Repetition {
    One,
    /// Written as `?`.
    AtMostOne,
    /// Written as `*`.
    Any,
}

impl Repetition {
    /// Lucene does not tell the symbols from flags with the same character code.
    fn of_symbol(symbol: Flag) -> Option<Self> {
        match symbol {
            0x2a => Some(Self::Any),
            0x3f => Some(Self::AtMostOne),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct CompoundRule {
    elements: Box<[(Flag, Repetition)]>,
}

impl CompoundRule {
    pub(crate) fn new(rule: &str, flag_parsing: FlagParsing) -> Result<Self, String> {
        let mut flags = Vec::new();
        let mut rest = rule;
        while let Some((before, group)) = rest.split_once('(') {
            flags.extend(flag_parsing.parse_flags(before)?);
            let (flag, after) = group
                .split_once(')')
                .ok_or_else(|| format!("Unmatched parentheses: {rule}"))?;
            flags.extend(flag_parsing.parse_flags(flag)?);
            rest = after;
            if let Some(after) = rest.strip_prefix(['?', '*']) {
                flags.push(Flag::from(rest.as_bytes()[0]));
                rest = after;
            }
        }
        flags.extend(flag_parsing.parse_flags(rest)?);

        let mut elements = Vec::new();
        let mut flags = flags.into_iter().peekable();
        while let Some(flag) = flags.next() {
            let repetition = flags.peek().copied().and_then(Repetition::of_symbol);
            if repetition.is_some() {
                flags.next();
            }
            elements.push((flag, repetition.unwrap_or(Repetition::One)));
        }
        Ok(Self {
            elements: elements.into_boxed_slice(),
        })
    }

    pub(crate) fn len(&self) -> usize {
        self.elements.len()
    }

    pub(crate) fn flags(&self) -> impl Iterator<Item = Flag> {
        self.elements.iter().map(|&(flag, _)| flag)
    }

    /// The flags of the parts that another part can follow.
    pub(crate) fn inner_flags(&self) -> impl Iterator<Item = Flag> {
        self.elements
            .iter()
            .enumerate()
            .filter(|&(index, &(_, repetition))| {
                index + 1 < self.elements.len() || repetition == Repetition::Any
            })
            .map(|(_, &(flag, _))| flag)
    }

    /// Whether the parts can be the beginning of a word that follows the rule.
    pub(crate) fn may_match(&self, dictionary: &Dictionary, parts: &[PartFlags<'_>]) -> bool {
        self.matches(dictionary, parts, false)
    }

    /// Whether the parts follow the rule.
    pub(crate) fn fully_matches(&self, dictionary: &Dictionary, parts: &[PartFlags<'_>]) -> bool {
        self.matches(dictionary, parts, true)
    }

    /// Lucene tries all repetitions one after the other, which can take forever.
    fn matches(&self, dictionary: &Dictionary, parts: &[PartFlags<'_>], fully: bool) -> bool {
        // Most rules have no repetitions.
        let (mut elements, mut parts) = (&*self.elements, parts);
        while let Some((&(flag, Repetition::One), other_elements)) = elements.split_first() {
            let Some((part, other_parts)) = parts.split_first() else {
                return !fully;
            };
            if !part.has_flag(dictionary, flag) {
                return false;
            }
            (elements, parts) = (other_elements, other_parts);
        }

        debug_assert!(parts.len() < u128::BITS as usize);
        let all: u128 = 1 << parts.len();
        // Bit `n` is set if the elements so far can stand for the first `n` parts.
        let mut counts: u128 = 1;
        for &(flag, repetition) in elements {
            if counts == 0 || !fully && counts & all != 0 {
                break;
            }
            let mut next = match repetition {
                Repetition::One => 0,
                Repetition::AtMostOne | Repetition::Any => counts,
            };
            // The numbers of parts after which another part can follow.
            let mut open = counts & (all - 1);
            while open != 0 {
                let index = open.trailing_zeros() as usize;
                open &= open - 1;
                if parts[index].has_flag(dictionary, flag) {
                    let after = 1 << (index + 1);
                    next |= after;
                    if repetition == Repetition::Any {
                        open |= after & (all - 1);
                    }
                }
            }
            counts = next;
        }
        counts & all != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_part_is_only_an_inner_one_if_it_can_be_repeated() {
        for (rule, expected) in [("AB", "A"), ("A*B?C", "AB"), ("AB*", "AB"), ("A", "")] {
            let parsing = FlagParsing::default();
            let rule = CompoundRule::new(rule, parsing).unwrap();
            let expected: Vec<_> = expected.bytes().map(Flag::from).collect();
            assert_eq!(rule.inner_flags().collect::<Vec<_>>(), expected);
        }
    }
}
