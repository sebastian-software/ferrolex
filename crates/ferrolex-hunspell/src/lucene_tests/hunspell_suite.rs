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
// lucene/analysis/common/src/test/org/apache/lucene/analysis/hunspell/TestHunspellRepositoryTestCases.java and
// lucene/analysis/common/src/test/org/apache/lucene/analysis/hunspell/TestHunspell.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Hunspell's test suite.
//!
//! The files are not part of this repository. `scripts/fetch-hunspell-suite.sh`
//! downloads them. The tests are ignored by default, because they need the path of the
//! directory with the files in `FERROLEX_HUNSPELL_SUITE`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use super::spell_checking::Expectations;
use super::{Analysis, analyses, analysis, assert_stems, compress, read};
use crate::dictionary::Dictionary;
use crate::loading::{ImportOptions, load};
use crate::parallel::in_parallel;
use crate::suggester::Suggester;
use crate::to_chars;
use crate::word_form_generator::WordFormGenerator;

fn suite() -> PathBuf {
    std::env::var_os("FERROLEX_HUNSPELL_SUITE")
        .map(PathBuf::from)
        .expect("FERROLEX_HUNSPELL_SUITE is the directory with the test files of Hunspell")
}

fn load_from(suite: &Path, name: &str) -> Dictionary {
    let affix = read(&suite.join(format!("{name}.aff")));
    let words = read(&suite.join(format!("{name}.dic")));
    load(&affix, &[&words], ImportOptions::default()).expect("the dictionary is valid")
}

/// The sets with words that take Lucene, and therefore ferrolex, too long.
const TOO_SLOW: [&str; 2] = ["checkcompoundpattern4", "timelimit"];

/// The sets with words that Lucene judges differently than Hunspell or that it cannot
/// load.
const DIFFERENT_WORDS: [&str; 14] = [
    "checkcompoundpattern5",
    "checkcompoundpattern6",
    "checkcompoundpattern7",
    "gh1044",
    "gh106",
    "gh1060",
    "gh1076",
    "gh353",
    "hu",
    "limit-multiple-compounding",
    "morph",
    "nepali",
    "ofz51432",
    "trace_circumfix",
];

/// The sets with suggestions that differ from those of Hunspell.
const DIFFERENT_SUGGESTIONS: [&str; 4] = ["gh1002", "opentaal_keepcase", "phone", "utf8_nonbmp"];

/// The sets with generated word forms that are not consistent.
const DIFFERENT_FORMS: [&str; 1] = ["onlyincompound3"];

#[test]
#[ignore = "needs the test suite of Hunspell, see docs/compatibility-testing.md"]
fn whole_suite() {
    let suite = suite();
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(&suite).unwrap() {
        let path = entry.unwrap().path();
        let is_affix_file = path.extension().is_some_and(|extension| extension == "aff");
        if is_affix_file && path.with_extension("dic").exists() {
            names.insert(path.file_stem().unwrap().to_string_lossy().into_owned());
        }
    }
    assert!(names.len() > 150, "the suite is incomplete");

    names.retain(|name| !TOO_SLOW.contains(&name.as_str()));
    let names = Vec::from_iter(names);
    let problems = in_parallel(&names, |name| match Expectations::read(&suite.join(name)) {
        Ok(expectations) => [
            expectations.recognition_problems(),
            expectations.suggestion_problems(),
            expectations.generation_problems(),
        ],
        Err(error) => [vec![error], Vec::new(), Vec::new()],
    });
    for (index, expected) in [
        &DIFFERENT_WORDS[..],
        &DIFFERENT_SUGGESTIONS,
        &DIFFERENT_FORMS,
    ]
    .into_iter()
    .enumerate()
    {
        let problems = problems.iter().map(|problems| problems[index].clone());
        assert_only(expected, names.iter().cloned().zip(problems).collect());
    }
}

/// Checks that exactly the expected sets have problems.
fn assert_only(expected: &[&str], mut problems: BTreeMap<String, Vec<String>>) {
    problems.retain(|_, problems| !problems.is_empty());
    let names: Vec<&String> = problems.keys().collect();
    assert_eq!(names, expected, "{problems:#?}");
}

#[test]
#[ignore = "needs the test suite of Hunspell, see docs/compatibility-testing.md"]
fn proceeding_past_replacements() {
    let suite = suite();
    let dictionary = load_from(&suite, "rep");
    let word = to_chars("autos");
    let suggester = Suggester::new(&dictionary);
    assert_eq!(suggester.suggest(&word, None).words, ["auto's"]);
    let suggester = suggester.proceeding_past_rep();
    assert_eq!(suggester.suggest(&word, None).words, ["auto's", "auto"]);
}

#[test]
#[ignore = "needs the test suite of Hunspell, see docs/compatibility-testing.md"]
fn analysis_of_words() {
    let suite = suite();
    let base = load_from(&suite, "base");
    assert_eq!(analyses(&base, "nonexistent"), []);
    assert_eq!(
        analyses(&base, "recreated")[0],
        analysis("create", &["A"], &["D"])
    );
    let need_affix = load_from(&suite, "needaffix5");
    assert_eq!(
        analyses(&need_affix, "pseudoprefoopseudosufbar")[0],
        analysis("foo", &["C"], &["B", "A"])
    );
}

#[test]
#[ignore = "needs the test suite of Hunspell, see docs/compatibility-testing.md"]
fn expansion_of_roots() {
    let suite = suite();
    let base = Expectations::read(&suite.join("base")).unwrap();
    let mut problems = Vec::new();
    let forms: BTreeMap<String, Analysis> = base.expand("create", &mut problems);
    assert_eq!(problems, [""; 0]);
    let mut expected = BTreeSet::from(["creative".to_owned()]);
    for form in [
        "create",
        "created",
        "creates",
        "creating",
        "creation",
        "creations",
    ] {
        expected.extend(["", "pro", "re"].map(|prefix| format!("{prefix}{form}")));
    }
    assert_eq!(forms.keys().cloned().collect::<BTreeSet<_>>(), expected);
    assert_eq!(forms["created"], analysis("create", &[], &["D"]));
    assert_eq!(forms["recreated"], analysis("create", &["A"], &["D"]));

    let generator = WordFormGenerator::new(&base.dictionary);
    let generate = |stem: &str, flag: char| -> Vec<String> {
        let forms = generator.word_forms(&to_chars(stem), &[u16::try_from(flag).unwrap()]);
        let forms = forms.iter().map(|form| form.word.iter().collect());
        forms.collect()
    };
    assert_eq!(generate("create", 'U'), ["create", "uncreate"]);
    assert_eq!(generate("form", 'S'), ["form", "forms"]);
}

#[test]
#[ignore = "needs the test suite of Hunspell, see docs/compatibility-testing.md"]
fn compression_of_word_forms() {
    let suite = suite();
    let base = load_from(&suite, "base");
    for (words, expected) in [
        (
            &["create", "created", "creates", "creating", "creation"][..],
            "edit [create/DGNS], add [], extra []",
        ),
        (
            &["creates", "created"],
            "edit [create/DS], add [], extra []",
        ),
        (
            &["creation", "creations"],
            "edit [], add [creation/S], extra []",
        ),
        (&["abc", "def"], "edit [], add [abc, def], extra []"),
        (&["form", "forms"], "edit [], add [form/S], extra []"),
    ] {
        assert_eq!(compress(&base, words, &[]), expected);
    }
}

#[test]
#[ignore = "needs the test suite of Hunspell, see docs/compatibility-testing.md"]
fn all_caps() {
    let suite = suite();
    let dictionary = load_from(&suite, "allcaps");
    assert_stems(
        &dictionary,
        &[
            ("OpenOffice.org", &["OpenOffice.org"]),
            ("UNICEF's", &["UNICEF"]),
            ("L'Afrique", &["Afrique"]),
            ("L'AFRIQUE", &["Afrique"]),
            ("OPENOFFICE.ORG", &["Openoffice.org"]),
            ("UNICEF'S", &["Unicef"]),
            ("Openoffice.org", &["Openoffice.org"]),
            ("Unicef", &["Unicef"]),
            ("Unicef's", &["Unicef"]),
        ],
    );
}

#[test]
#[ignore = "needs the test suite of Hunspell, see docs/compatibility-testing.md"]
fn base_utf() {
    let suite = suite();
    let dictionary = load_from(&suite, "base_utf");
    assert_stems(
        &dictionary,
        &[
            ("imply", &["imply"]),
            ("Imply", &["imply"]),
            ("IMPLY", &["imply"]),
            ("İZMİR", &["İzmir"]),
            ("İmply", &[]),
            ("İMPLY", &[]),
        ],
    );
}

#[test]
#[ignore = "needs the test suite of Hunspell, see docs/compatibility-testing.md"]
fn check_sharps() {
    let suite = suite();
    let dictionary = load_from(&suite, "checksharps");
    assert_stems(
        &dictionary,
        &[
            ("Müßig", &["müßig"]),
            ("MÜSSIG", &["müßig"]),
            ("Müssig", &[]),
            ("PROZESSIONSSTRASSE", &["Prozessionsstraße"]),
        ],
    );
}

#[test]
#[ignore = "needs the test suite of Hunspell, see docs/compatibility-testing.md"]
fn circumfix() {
    let suite = suite();
    let dictionary = load_from(&suite, "circumfix");
    assert_stems(
        &dictionary,
        &[
            ("nagy", &["nagy"]),
            ("nagyobb", &["nagy"]),
            ("legnagyobb", &["nagy"]),
            ("legeslegnagyobb", &["nagy"]),
            ("nagyobbobb", &[]),
            ("legnagy", &[]),
            ("legeslegnagy", &[]),
        ],
    );
}

#[test]
#[ignore = "needs the test suite of Hunspell, see docs/compatibility-testing.md"]
fn dutch_ij() {
    let suite = suite();
    let dictionary = load_from(&suite, "IJ");
    assert_stems(&dictionary, &[("ijs", &["ijs"]), ("IJs", &["ijs"])]);
}
