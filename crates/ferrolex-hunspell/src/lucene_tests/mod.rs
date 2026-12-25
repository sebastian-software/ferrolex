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
// lucene/analysis/common/src/test/org/apache/lucene/analysis/hunspell/StemmerTestBase.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Lucene's own tests.
//!
//! The fixtures in `fixtures/lucene` were written for Lucene. Tests that need files
//! from Hunspell's test suite are in [`hunspell_suite`] and only run if a copy of
//! that suite is available.

mod dictionary;
mod generation;
mod hunspell;
mod hunspell_suite;
mod spell_checking;
mod stemming;

use std::fs;
use std::path::{Path, PathBuf};

use crate::dictionary::{AffixId, Dictionary};
use crate::loading::{ImportOptions, load};
use crate::stemmer::Stemmer;
use crate::suggester::Suggester;
use crate::to_chars;
use crate::word_form_generator::{AffixedWord, WordFormGenerator};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/lucene")
}

fn read(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn fixture(name: &str) -> Vec<u8> {
    read(&fixtures().join(name))
}

fn load_with(affix: &[u8], words: &[u8], options: ImportOptions) -> Dictionary {
    load(affix, &[words], options).expect("the dictionary is valid")
}

fn load_fixture(affix: &str, words: &str) -> Dictionary {
    load_with(
        &fixture(&format!("{affix}.aff")),
        &fixture(&format!("{words}.dic")),
        ImportOptions::default(),
    )
}

/// Checks the stems of words. The order of the stems does not matter, but their
/// number does.
fn assert_stems(dictionary: &Dictionary, cases: &[(&str, &[&str])]) {
    for (word, expected) in cases {
        let stems = Stemmer::new(dictionary).stem(&to_chars(word));
        let mut actual: Vec<String> = stems.iter().map(|stem| stem.iter().collect()).collect();
        actual.sort();
        let mut expected = expected.to_vec();
        expected.sort_unstable();
        assert_eq!(actual, expected, "stems of {word}");
    }
}

fn suggest(dictionary: &Dictionary, word: &str) -> Vec<String> {
    Suggester::new(dictionary)
        .suggest(&to_chars(word), None)
        .words
}

/// A stem and the flags of the affixes that were added to it.
type Analysis = (String, Vec<String>, Vec<String>);

fn analyses(dictionary: &Dictionary, word: &str) -> Vec<Analysis> {
    let mut result = Vec::new();
    Stemmer::new(dictionary).analyze(&to_chars(word), &mut |root| {
        let affixes = root.affixes;
        let flags = |affixes: [Option<AffixId>; 2]| {
            let affixes = affixes.into_iter().flatten();
            affixes.map(|affix| print_flag(dictionary, affix)).collect()
        };
        result.push((
            root.stem.iter().collect(),
            flags([affixes.outer_prefix, affixes.inner_prefix]),
            flags([affixes.outer_suffix, affixes.inner_suffix]),
        ));
    });
    result
}

fn analysis_of(form: &AffixedWord, dictionary: &Dictionary) -> Analysis {
    let flags = |affixes: &[AffixId]| {
        let affixes = affixes.iter();
        affixes
            .map(|&affix| print_flag(dictionary, affix))
            .collect()
    };
    (
        form.stem.iter().collect(),
        flags(&form.prefixes),
        flags(&form.suffixes),
    )
}

fn print_flag(dictionary: &Dictionary, affix: AffixId) -> String {
    dictionary
        .directives
        .flag_parsing
        .print_flag(dictionary.affix(affix).flag)
}

fn analysis(stem: &str, prefixes: &[&str], suffixes: &[&str]) -> Analysis {
    let owned = |flags: &[&str]| flags.iter().map(ToString::to_string).collect();
    (stem.to_owned(), owned(prefixes), owned(suffixes))
}

fn compress(dictionary: &Dictionary, words: &[&str], forbidden: &[&str]) -> String {
    let suggestion = WordFormGenerator::new(dictionary)
        .compress(words, forbidden)
        .expect("there is a solution");
    let describe = |entries: &[crate::word_form_generator::DictionaryEntry]| {
        let entries: Vec<String> = entries
            .iter()
            .map(|entry| match entry.flags.as_str() {
                "" => entry.stem.clone(),
                flags => format!("{}/{flags}", entry.stem),
            })
            .collect();
        entries.join(", ")
    };
    format!(
        "edit [{}], add [{}], extra [{}]",
        describe(&suggestion.to_edit),
        describe(&suggestion.to_add),
        suggestion.extra_generated.join(", ")
    )
}
