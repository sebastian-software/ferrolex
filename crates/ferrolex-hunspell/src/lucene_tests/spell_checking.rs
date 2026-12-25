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
// lucene/analysis/common/src/test/org/apache/lucene/analysis/hunspell/TestSpellChecking.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Dictionaries with lists of correct words, misspelled words, and suggestions, from
//! `TestSpellChecking`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use super::{analyses, analysis_of, fixtures, read};
use crate::chars::is_whitespace;
use crate::decoding::Charset;
use crate::dictionary::Dictionary;
use crate::flags::FLAG_UNSET;
use crate::hunspell::Hunspell;
use crate::loading::{ImportOptions, load};
use crate::ngram_fragment_checker::NGramFragmentChecker;
use crate::suggester::Suggester;
use crate::to_chars;
use crate::word_form_generator::WordFormGenerator;

#[test]
fn own_dictionaries() {
    for name in [
        "empty",
        "germanManualCase",
        "keepcase",
        "keyDefault",
        "longStrip",
        "maxNGramSugsDefault",
        "ngram",
    ] {
        let expectations = Expectations::read(&fixtures().join(name)).unwrap();
        assert_eq!(expectations.recognition_problems(), [""; 0], "{name}");
        assert_eq!(expectations.suggestion_problems(), [""; 0], "{name}");
        assert_eq!(expectations.generation_problems(), [""; 0], "{name}");
    }
}

/// A dictionary with the words it is tested with.
pub(super) struct Expectations {
    pub(super) dictionary: Dictionary,
    /// The words in the dictionary file, unless one of them is special.
    entries: Option<Vec<String>>,
    good: Vec<String>,
    wrong: Vec<String>,
    /// One line for each misspelled word that has suggestions.
    suggestions: Option<Vec<String>>,
}

impl Expectations {
    /// Reads `<base>.aff`, `<base>.dic`, and the optional lists.
    pub(super) fn read(base: &Path) -> Result<Self, String> {
        let path = |extension: &str| {
            let name = base.file_name().unwrap().to_string_lossy();
            base.with_file_name(format!("{name}.{extension}"))
        };
        let (affix, words) = (read(&path("aff")), read(&path("dic")));
        let list = |extension: &str| -> Option<Vec<String>> {
            let text = fs::read(path(extension)).ok()?;
            let text = String::from_utf8_lossy(&text).into_owned();
            Some(text.lines().map(ToOwned::to_owned).collect())
        };
        Ok(Self {
            dictionary: load(&affix, &[&words], ImportOptions::default())
                .map_err(|error| error.to_string())?,
            entries: dictionary_words(&affix, &words),
            good: list("good").unwrap_or_default(),
            wrong: list("wrong").unwrap_or_default(),
            suggestions: list("sug"),
        })
    }

    /// Compares which words are accepted.
    pub(super) fn recognition_problems(&self) -> Vec<String> {
        let speller = Hunspell::new(&self.dictionary);
        let is_accepted = |word: &str| speller.spell(&to_chars(word.trim())) == Ok(true);
        let rejected = self.good.iter().filter(|word| !is_accepted(word));
        let accepted = self.wrong.iter().filter(|word| is_accepted(word));
        rejected
            .map(|word| format!("rejects {word}"))
            .chain(accepted.map(|word| format!("accepts {word}")))
            .collect()
    }

    /// Compares the suggestions of all kinds of suggesters.
    pub(super) fn suggestion_problems(&self) -> Vec<String> {
        let Some(expected) = &self.suggestions else {
            return Vec::new();
        };
        let dictionary = &self.dictionary;
        let cache = OnceLock::new();
        let has_compounds = dictionary.compound_rules.is_some()
            || dictionary.compound_begin != FLAG_UNSET
            || dictionary.compound_flag != FLAG_UNSET;
        let ngram_lengths = if has_compounds { 2..2 } else { 2..5 };
        let checkers: Vec<NGramFragmentChecker> = ngram_lengths
            .map(|n| NGramFragmentChecker::from_all_simple_words(n, dictionary).unwrap())
            .collect();
        let mut suggesters = vec![
            ("default", Suggester::new(dictionary)),
            (
                "caching",
                Suggester::new(dictionary).with_entry_cache(&cache),
            ),
        ];
        for checker in &checkers {
            let suggester = Suggester::new(dictionary).with_fragment_checker(checker);
            suggesters.push(("n-gram", suggester));
        }

        let mut problems = Vec::new();
        for (name, suggester) in suggesters {
            let suggest = |word: &String| suggester.suggest(&to_chars(word), None).words;
            let lines = self.wrong.iter().map(|word| suggest(word).join(", "));
            let actual: Vec<String> = lines.filter(|line| !line.is_empty()).collect();
            if actual.join("\n").trim() != expected.join("\n").trim() {
                problems.push(format!("{name}: expected {expected:?}, got {actual:?}"));
            }
        }
        problems
    }

    /// Checks the word forms generated from all entries.
    pub(super) fn generation_problems(&self) -> Vec<String> {
        let Some(entries) = &self.entries else {
            return Vec::new();
        };
        let mut problems = Vec::new();
        let mut generated = BTreeSet::new();
        for entry in entries {
            for form in self.expand(entry, &mut problems).into_keys() {
                generated.insert(form.to_lowercase());
            }
        }
        let dictionary = &self.dictionary;
        if dictionary.iconv.is_some() || dictionary.ignore.is_some() || dictionary.ignore_case {
            return problems;
        }
        let suggested = self.suggestions.iter().flatten();
        let suggested = suggested.flat_map(|line| line.split(", "));
        let suggested = suggested.filter(|word| !word.contains(' '));
        for word in self.good.iter().map(String::as_str).chain(suggested) {
            let word = word.trim();
            if !generated.contains(word)
                && word == word.to_lowercase()
                && !analyses(dictionary, word).is_empty()
            {
                problems.push(format!("does not generate {word}"));
            }
        }
        problems
    }

    /// All forms of a word with the affixes that lead to them. They have to be
    /// correct and compressible to the word again.
    pub(super) fn expand(
        &self,
        stem: &str,
        problems: &mut Vec<String>,
    ) -> BTreeMap<String, super::Analysis> {
        let dictionary = &self.dictionary;
        let speller = Hunspell::new(dictionary);
        let generator = WordFormGenerator::new(dictionary);
        let forms: Vec<(String, super::Analysis)> = generator
            .all_word_forms(&to_chars(stem))
            .iter()
            .map(|form| {
                let word = form.word.iter().collect();
                (word, analysis_of(form, dictionary))
            })
            .collect();
        for (form, _) in &forms {
            if speller.spell(&to_chars(form)) != Ok(true) || analyses(dictionary, form).is_empty() {
                problems.push(format!("generates the wrong form {form} of {stem}"));
            }
        }
        if forms.iter().any(|(form, _)| form == stem) {
            let words: Vec<&str> = forms.iter().map(|(form, _)| form.as_str()).collect();
            if let Some(suggestion) = generator.compress(&words, &[])
                && !suggestion.to_edit.iter().any(|entry| entry.stem == stem)
            {
                problems.push(format!("compresses forms of {stem} to another word"));
            }
        }
        forms.into_iter().collect()
    }
}

/// The words of a dictionary file, or `None` if one of them is empty or escaped.
fn dictionary_words(affix: &[u8], words: &[u8]) -> Option<Vec<String>> {
    let affix = String::from_utf8_lossy(affix);
    let encoding = affix.lines().find_map(|line| {
        let mut parts = line.trim_start_matches('\u{feff}').split_whitespace();
        (parts.next() == Some("SET")).then(|| parts.next().unwrap_or_default().to_owned())
    });
    let charset = encoding.map_or(Some(Charset::iso_8859_1()), |name| Charset::named(&name))?;
    let text = charset.decode(words).ok()?;
    let mut entries = Vec::new();
    for line in text.lines().skip(1) {
        let end = line.find(|c| is_whitespace(c) || c == '/');
        let word = line[..end.unwrap_or(line.len())].trim();
        if word.is_empty() || word.contains('\\') {
            return None;
        }
        entries.push(word.to_owned());
    }
    Some(entries)
}
