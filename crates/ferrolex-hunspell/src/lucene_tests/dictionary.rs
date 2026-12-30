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
// lucene/analysis/common/src/test/org/apache/lucene/analysis/hunspell/TestDictionary.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Loading of dictionaries, from `TestDictionary`.

use std::collections::BTreeSet;

use super::{fixture, load_fixture, load_with};
use crate::affix_condition::AffixKind;
use crate::affix_trie::AffixNode;
use crate::dictionary::{AffixId, Dictionary};
use crate::error::{ImportError, SourceFile};
use crate::flags::FlagParsing;
use crate::generating_suggester::longer_worse_penalty;
use crate::loading::{ImportOptions, load};
use crate::suggestible_entry_cache::SuggestibleEntryCache;
use crate::to_chars;
use crate::{Rejection, import};

/// The affixes with the given text. Suffixes are read backwards.
fn affixes<'d>(dictionary: &'d Dictionary, kind: AffixKind, text: &str) -> &'d [AffixId] {
    let trie = dictionary.affix_trie(kind);
    let node = text
        .chars()
        .try_fold(AffixNode::ROOT, |node, c| trie.next(node, c));
    node.map_or(&[], |node| trie.affixes(node))
}

/// The flags of all homonyms of a word.
fn flags(dictionary: &Dictionary, word: &str) -> Option<Vec<Vec<u16>>> {
    let forms = dictionary.lookup_word(&to_chars(word))?;
    let flags = forms.iter();
    Some(
        flags
            .map(|form| dictionary.flag_lookup.flags(form.flag_set).to_vec())
            .collect(),
    )
}

#[test]
fn simple_dictionary() {
    let dictionary = load_fixture("simple", "simple");
    assert_eq!(affixes(&dictionary, AffixKind::Suffix, "e").len(), 3);
    assert_eq!(affixes(&dictionary, AffixKind::Prefix, "s").len(), 1);
    assert_eq!(flags(&dictionary, "olr"), Some(vec![vec![u16::from(b'B')]]));
    let expected = Some(vec![vec![u16::from(b'A')]]);
    assert_eq!(flags(&dictionary, "lucen"), expected);
    assert!(flags(&dictionary, "ab").is_some());
    assert!(flags(&dictionary, "db").is_some());
    assert!(flags(&dictionary, "b").is_none());
}

fn suggestible_words(dictionary: &Dictionary, min: usize, max: usize) -> BTreeSet<String> {
    let mut words = BTreeSet::new();
    let Ok(()) = dictionary.words.process_words(min, max, true, |entry| {
        words.insert(entry.root.iter().collect());
        Ok::<_, std::convert::Infallible>(())
    });
    let mut cached = BTreeSet::new();
    let scorer = crate::trigram_scorer::TrigramScorer::new(&['a', 'b', 'c']);
    let cache = SuggestibleEntryCache::new(dictionary);
    let search = cache.search(&scorer, min, max, false);
    let Ok(()) = search.process_words(i32::MIN, |entry| {
        let set = crate::char_set::CharSet::of(entry.root.iter().map(|&c| dictionary.case_fold(c)));
        let penalty = longer_worse_penalty(scorer.word.len(), entry.root.len());
        assert_eq!(entry.limit, scorer.limit(set) - penalty);
        cached.insert(entry.root.iter().collect());
        Ok::<_, std::convert::Infallible>(i32::MIN)
    });
    assert_eq!(words, cached);
    words
}

#[test]
fn process_all_words() {
    let dictionary = load_fixture("simple", "simple");
    let text = String::from_utf8(fixture("simple.dic")).unwrap();
    let all: BTreeSet<&str> = text
        .lines()
        .skip(1)
        .map(|line| line.split('/').next().unwrap())
        .collect();
    let max_length = all.iter().map(|word| word.chars().count()).max().unwrap();
    for min in 1..=max_length + 1 {
        for max in min..=max_length + 1 {
            let expected: BTreeSet<String> = all
                .iter()
                .filter(|word| (min..=max).contains(&word.chars().count()))
                .map(ToString::to_string)
                .collect();
            assert_eq!(
                suggestible_words(&dictionary, min, max),
                expected,
                "{min} to {max}"
            );
        }
    }
}

#[test]
fn process_suggestible_words() {
    let dictionary = load_fixture("suggestible", "suggestible");
    let words = suggestible_words(&dictionary, 1, 100);
    assert_eq!(
        words,
        BTreeSet::from(["normal", "ambiguous"].map(ToOwned::to_owned))
    );
}

#[test]
fn compressed_dictionaries() {
    for affix in [
        "compressed",
        "compressed-before-set",
        "compressed-empty-alias",
    ] {
        let dictionary = load_fixture(affix, "compressed");
        assert_eq!(affixes(&dictionary, AffixKind::Suffix, "e").len(), 3);
        assert_eq!(affixes(&dictionary, AffixKind::Prefix, "s").len(), 1);
        let flags = flags(&dictionary, "olr").unwrap();
        assert_eq!(flags[0].len(), 1);
    }
}

fn load_error(affix: &str) -> ImportError {
    let affix = fixture(affix);
    load(&affix, &[&fixture("simple.dic")], ImportOptions::default())
        .expect_err("the affix file is broken")
}

#[test]
fn invalid_data() {
    let error = load_error("broken.aff");
    assert!(error.message().starts_with("Invalid syntax"));
    assert_eq!((error.file(), error.line()), (SourceFile::Affix, Some(24)));
    for name in [
        "broken_missingAffRule.aff",
        "broken_extraAffRule.aff",
        "broken_extraAffRule_last.aff",
        "broken_extraAffRule_beforeAnother.aff",
        "broken_mismatchedAffix.aff",
    ] {
        load_error(name);
    }
}

#[test]
fn flags_before_the_flag_directive() {
    let dictionary = load_with(
        b"KEEPCASE 42\nFLAG num",
        b"1\nfoo/42",
        ImportOptions::default(),
    );
    assert_eq!(dictionary.directives.keep_case, Some(42));
}

fn load_tolerantly(affix: &str, words: &str) -> Dictionary {
    let (affix, words) = (fixture(affix), fixture(words));
    load(&affix, &[&words], ImportOptions::default()).unwrap_err();
    load_with(&affix, &words, ImportOptions::tolerant())
}

#[test]
fn forgivable_errors() {
    let dictionary = load_tolerantly("forgivable-errors.aff", "forgivable-errors.dic");
    assert_eq!(dictionary.directives.rep_table.len(), 1);
    assert_eq!(dictionary.directives.compound_max, 2);

    // These are fine even without tolerance.
    load_fixture("forgivable-errors-long", "single-word");
    load_fixture("forgivable-errors-num", "single-word");
}

#[test]
fn common_forgivable_errors() {
    let dictionary = load_tolerantly("common-errors.aff", "common-errors.dic");
    for suffix in ["gni", "de"] {
        assert_ne!(affixes(&dictionary, AffixKind::Suffix, suffix), []);
    }
}

#[test]
fn input_conversion_with_a_common_first_letter() {
    let dictionary = load_with(
        "SET UTF-8\nICONV 1\nICONV а́ а\n".as_bytes(),
        "1\nмама".as_bytes(),
        ImportOptions::default(),
    );
    assert!(!dictionary.needs_input_cleaning(&to_chars("мама")));
    let accented = to_chars("ма́ма");
    assert!(dictionary.needs_input_cleaning(&accented));
    assert_eq!(dictionary.clean_input(&accented), Some(to_chars("мама")));
}

#[test]
fn encoding_with_crazy_whitespace_and_byte_order_marks() {
    let words = "1\nпривет".as_bytes();
    for affix in [
        "SET\tUTF-8\n",
        "SET\t UTF-8\n",
        "\u{feff}SET\tUTF-8\n",
        "\u{feff}SET\tUTF-8\r\n",
    ] {
        let dictionary = import(affix.as_bytes(), words).unwrap();
        assert!(dictionary.contains("привет"), "{affix:?}");
    }
    let dictionary = import(b"", words).unwrap();
    assert!(!dictionary.contains("привет"));
}

#[test]
fn flag_directive_with_crazy_whitespace() {
    for directive in ["FLAG\tUTF-8", "FLAG    UTF-8"] {
        let affix = format!("SET UTF-8\n{directive}\nFORBIDDENWORD ж\n");
        let dictionary = import(affix.as_bytes(), "1\nfoo/ж".as_bytes()).unwrap();
        let explanation = dictionary.explain("foo");
        let forbidden = Rejection::Forbidden {
            stem: "foo".to_owned(),
        };
        assert_eq!(explanation, crate::Explanation::Rejected(forbidden));
    }
}

#[test]
fn utf_8_flags_in_a_file_with_the_default_encoding() {
    let text = "привет";
    let as_latin_1: String = text.bytes().map(char::from).collect();
    let flags = FlagParsing::DefaultAsUtf8.parse_flags(&as_latin_1).unwrap();
    assert_eq!(flags, text.encode_utf16().collect::<Vec<_>>());
}

#[test]
fn custom_morphological_data() {
    let dictionary = load_fixture("morphdata", "morphdata");
    let morph_data = |word: &str| -> Vec<&str> {
        let forms = dictionary.lookup_word(&to_chars(word)).unwrap();
        let mut data: Vec<&str> = forms
            .iter()
            .map(|form| dictionary.morph_data[form.morph_data_id as usize].as_str())
            .collect();
        data.sort_unstable();
        data
    };
    assert!(dictionary.lookup_word(&to_chars("nonexistent")).is_none());
    assert_eq!(morph_data("simplenoun"), ["fr:42"]);
    assert_eq!(
        flags(&dictionary, "simplenoun"),
        Some(vec![vec![u16::from(b'A')]])
    );
    assert_eq!(
        morph_data("lay"),
        ["is:past_2 po:verb st:lie", "is:present po:verb", "po:noun"]
    );
    assert_eq!(morph_data("sing"), ["al:sang al:sung"]);
    assert_eq!(
        morph_data("unsupported1"),
        ["al:abaléar po:verbo ts:transitiva"]
    );
    assert_eq!(morph_data("unsupported2"), [""]);
}
