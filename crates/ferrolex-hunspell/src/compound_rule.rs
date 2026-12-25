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
use crate::flags::{Flag, FlagParsing};
use crate::word_storage::Forms;

const STAR: Flag = b'*' as Flag;
const QUESTION_MARK: Flag = b'?' as Flag;

/// The flags of one part of a compound.
#[derive(Clone, Copy)]
pub(crate) enum PartFlags<'d> {
    /// Any homonym of a dictionary word.
    Forms(Forms<'d>),
    /// One particular dictionary entry.
    Entry(u32),
}

impl PartFlags<'_> {
    fn has_flag(self, dictionary: &Dictionary, flag: Flag) -> bool {
        match self {
            Self::Forms(forms) => dictionary.any_has_flag(forms, flag),
            Self::Entry(entry_id) => dictionary.has_flag(entry_id, flag),
        }
    }
}

#[derive(Debug)]
pub(crate) struct CompoundRule {
    /// Flags, each optionally followed by `*` or `?`.
    data: Box<[Flag]>,
}

impl CompoundRule {
    pub(crate) fn new(rule: &str, flag_parsing: FlagParsing) -> Result<Self, String> {
        let mut data = Vec::new();
        let mut rest = rule;
        while let Some((before, group)) = rest.split_once('(') {
            data.extend(flag_parsing.parse_flags(before)?);
            let (flag, after) = group
                .split_once(')')
                .ok_or_else(|| format!("Unmatched parentheses: {rule}"))?;
            data.extend(flag_parsing.parse_flags(flag)?);
            rest = after;
            for (symbol, encoded) in [('?', QUESTION_MARK), ('*', STAR)] {
                if let Some(after) = rest.strip_prefix(symbol) {
                    data.push(encoded);
                    rest = after;
                    break;
                }
            }
        }
        data.extend(flag_parsing.parse_flags(rest)?);
        Ok(Self {
            data: data.into_boxed_slice(),
        })
    }

    /// Whether the parts can be the beginning of a word that follows the rule.
    pub(crate) fn may_match(&self, dictionary: &Dictionary, parts: &[PartFlags<'_>]) -> bool {
        matches(dictionary, &self.data, parts, false)
    }

    /// Whether the parts follow the rule.
    pub(crate) fn fully_matches(&self, dictionary: &Dictionary, parts: &[PartFlags<'_>]) -> bool {
        matches(dictionary, &self.data, parts, true)
    }
}

fn matches(
    dictionary: &Dictionary,
    pattern: &[Flag],
    parts: &[PartFlags<'_>],
    fully: bool,
) -> bool {
    let Some((&flag, rest)) = pattern.split_first() else {
        return parts.is_empty();
    };
    if parts.is_empty() && !fully {
        return true;
    }
    let first_matches = |parts: &[PartFlags<'_>]| {
        parts
            .first()
            .is_some_and(|part| part.has_flag(dictionary, flag))
    };
    match rest.split_first() {
        Some((&STAR, rest)) => {
            let mut count = 0;
            while first_matches(&parts[count..]) {
                count += 1;
            }
            (0..=count)
                .rev()
                .any(|count| matches(dictionary, rest, &parts[count..], fully))
        }
        Some((&QUESTION_MARK, rest)) => {
            first_matches(parts) && matches(dictionary, rest, &parts[1..], fully)
                || matches(dictionary, rest, parts, fully)
        }
        _ => first_matches(parts) && matches(dictionary, rest, &parts[1..], fully),
    }
}
