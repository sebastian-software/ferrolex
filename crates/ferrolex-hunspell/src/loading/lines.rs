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

//! The lines of an affix file and what they consist of.

use super::Loaded;
use crate::chars::{is_regex_space, parse_int, split_by_space};
use crate::decoding::Charset;
use crate::error::{ImportError, SourceFile};
use crate::flags::{Flag, FlagParsing};

/// The lines of a file.
pub(super) struct Lines<'t> {
    pub(super) rest: &'t str,
    pub(super) number: usize,
}

impl<'t> Lines<'t> {
    pub(super) fn new(text: &'t str) -> Self {
        Self {
            rest: text,
            number: 0,
        }
    }

    /// The next line. Lines end with `\n`, `\r`, or `\r\n`.
    pub(super) fn next(&mut self) -> Option<&'t str> {
        if self.rest.is_empty() {
            return None;
        }
        self.number += 1;
        let mut bytes = self.rest.bytes();
        let Some(end) = bytes.position(|byte| matches!(byte, b'\n' | b'\r')) else {
            return Some(std::mem::take(&mut self.rest));
        };
        let (line, rest) = self.rest.split_at(end);
        self.rest = rest.strip_prefix("\r\n").unwrap_or(&rest[1..]);
        Some(line)
    }

    /// The next line, which belongs to the current directive.
    pub(super) fn require(&mut self) -> Loaded<&'t str> {
        self.next()
            .ok_or_else(|| self.error("Premature end of file"))
    }

    pub(super) fn error(&self, message: impl Into<String>) -> ImportError {
        ImportError::new(SourceFile::Affix, Some(self.number), message)
    }

    pub(super) fn check<T>(&self, result: Result<T, String>) -> Loaded<T> {
        result.map_err(|message| self.error(message))
    }

    pub(super) fn split_by_space<'l>(
        &self,
        line: &'l str,
        min_parts: usize,
        max_parts: usize,
    ) -> Loaded<Vec<&'l str>> {
        let parts = split_by_space(line);
        if parts.len() < min_parts || parts.get(max_parts).is_some_and(|p| !p.starts_with('#')) {
            return Err(self.error(format!("Invalid syntax: {line}")));
        }
        Ok(parts)
    }

    pub(super) fn number(&self, text: &str) -> Loaded<i32> {
        parse_int(text).ok_or_else(|| self.error(format!("Number expected; got {text:?}")))
    }

    pub(super) fn count(&self, line: &str) -> Loaded<i32> {
        self.number(self.first_argument(line)?)
    }

    pub(super) fn single_argument<'l>(&self, line: &'l str) -> Loaded<&'l str> {
        Ok(self.split_by_space(line, 2, 2)?[1])
    }

    pub(super) fn first_argument<'l>(&self, line: &'l str) -> Loaded<&'l str> {
        Ok(self.split_by_space(line, 2, usize::MAX)?[1])
    }

    /// The flag of a directive. Like in Lucene, the flag 0 means that there is none.
    pub(super) fn flag(&self, line: &str, flag_parsing: FlagParsing) -> Loaded<Option<Flag>> {
        let flag = self.check(flag_parsing.parse_flag(self.single_argument(line)?))?;
        Ok(Some(flag).filter(|&flag| flag != 0))
    }

    pub(super) fn charset(&self, line: &str) -> Loaded<Charset> {
        let name = self.single_argument(line)?;
        Charset::named(name).ok_or_else(|| self.error(format!("Unsupported charset: {name}")))
    }

    pub(super) fn flag_parsing(&self, line: &str, charset: Charset) -> Loaded<FlagParsing> {
        let [_, kind] = split_by_space(line)[..] else {
            return Err(self.error(format!("Illegal FLAG specification: {line}")));
        };
        match kind {
            "num" => Ok(FlagParsing::Num),
            "UTF-8" if charset.reported_name() == "ISO-8859-1" => Ok(FlagParsing::DefaultAsUtf8),
            "UTF-8" => Ok(FlagParsing::Simple),
            "long" => Ok(FlagParsing::Long),
            _ => Err(self.error(format!("Unknown flag type: {kind}"))),
        }
    }
}

pub(super) fn first_word(line: &str) -> &str {
    line.split(is_regex_space).next().unwrap_or(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_end_like_in_java() {
        let mut lines = Lines::new("a\r\nb\rc\n\nd");
        let mut all = Vec::new();
        while let Some(line) = lines.next() {
            all.push(line);
        }
        assert_eq!(all, ["a", "b", "c", "", "d"]);
        assert_eq!(lines.number, 5);
        assert_eq!(Lines::new("").next(), None);
    }
}
