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
// lucene/analysis/common/src/test/org/apache/lucene/analysis/hunspell/TestHunspell.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! The API of the spell checker, from `TestHunspell`.

use std::time::Duration;

use super::{analyses, analysis, load_fixture, load_with, suggest};
use crate::hunspell::Hunspell;
use crate::loading::ImportOptions;
use crate::suggester::Suggester;
use crate::timeout::TimeLimit;
use crate::to_chars;

#[test]
fn partial_result_after_the_time_limit() {
    let dictionary = load_fixture("simple", "simple");
    let word = to_chars("apac");
    let complete = Suggester::new(&dictionary).suggest(&word, None);
    assert_eq!(complete.words, ["apach"]);
    assert!(!complete.is_stopped);

    let limit = TimeLimit::after_work(80_000);
    let partial = Suggester::new(&dictionary).suggest_within(&word, &limit);
    assert_eq!(partial.words, ["apach"]);
    assert!(partial.is_stopped);
}

#[test]
fn suggestion_time_limit() {
    let dictionary = load_fixture("timelimit", "simple");
    let word = to_chars("qazwsxedcrfvtgbyhnujm");
    assert_eq!(Hunspell::new(&dictionary).spell(&word), Ok(false));

    let suggester = Suggester::new(&dictionary);
    let output = suggester.suggest(&word, Some(Duration::from_millis(10)));
    assert_eq!(output.words, [""; 0]);
    assert!(output.is_stopped);

    let output = suggester.suggest(&word[..5], None);
    assert_eq!(output.words, [""; 0]);
    assert!(!output.is_stopped);
}

#[test]
fn analysis_with_long_flags() {
    let dictionary = load_fixture("flaglong", "flaglong");
    assert_eq!(
        analyses(&dictionary, "foos")[0],
        analysis("foo", &[], &["Y1"])
    );
}

#[test]
fn analysis_with_numeric_flags() {
    let dictionary = load_fixture("flagnum", "flagnum");
    assert_eq!(
        analyses(&dictionary, "foos")[0],
        analysis("foo", &[], &["65000"])
    );
}

#[test]
fn analysis_with_morphological_data() {
    let dictionary = load_fixture("morphdata", "morphdata");
    let mut words = analyses(&dictionary, "works");
    words.sort();
    assert_eq!(
        words,
        [analysis("work", &[], &["A"]), analysis("work", &[], &["B"])]
    );
    let mut stems = crate::stemmer::Stemmer::new(&dictionary).stem(&to_chars("works"));
    stems.sort();
    assert_eq!(stems, [to_chars("worknoun"), to_chars("workverb")]);
}

/// Adding words to a dictionary must not change the suggestions much.
#[test]
fn suggestion_order_is_stable_when_the_dictionary_grows() {
    let original = "some_word";
    let words: Vec<String> = ('\0'..='\u{fffe}')
        .filter(|&c| crate::chars::is_letter(c))
        .map(|c| format!("{original}{c}"))
        .collect();
    let load = |words: &[String]| {
        let words = format!("1\n{}", words.join("\n"));
        load_with(b"", words.as_bytes(), ImportOptions::default())
    };
    let small = load(&words[..words.len() / 4]);
    let larger = load(&words);
    assert_eq!(Hunspell::new(&small).spell(&to_chars(original)), Ok(false));
    let suggestions = suggest(&small, original);
    assert_eq!(suggestions.len(), 4);
    assert_eq!(suggest(&larger, original), suggestions);
}
