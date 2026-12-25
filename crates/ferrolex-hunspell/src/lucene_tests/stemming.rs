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
// the subclasses of StemmerTestBase in
// lucene/analysis/common/src/test/org/apache/lucene/analysis/hunspell
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Stems of words, from the subclasses of `StemmerTestBase`.

use super::{assert_stems, fixture, load_fixture, load_with};
use crate::loading::ImportOptions;

#[test]
fn alternate_casing() {
    let dictionary = load_fixture("alternate-casing", "alternate-casing");
    assert_stems(
        &dictionary,
        &[
            ("drink", &["drink"]),
            ("DRİNK", &["drink"]),
            ("DRINK", &[]),
            ("drinki", &["drink"]),
            ("DRİNKİ", &["drink"]),
            ("DRİNKI", &[]),
            ("DRINKI", &[]),
            ("DRINKİ", &[]),
            ("idrink", &["drink"]),
            ("İDRİNK", &["drink"]),
            ("IDRİNK", &[]),
            ("IDRINK", &[]),
            ("İDRINK", &[]),
            ("idrinki", &["drink"]),
            ("İDRİNKİ", &["drink"]),
            ("rıver", &["rıver"]),
            ("RIVER", &["rıver"]),
            ("RİVER", &[]),
            ("rıverı", &["rıver"]),
            ("RIVERI", &["rıver"]),
            ("RİVERI", &[]),
            ("RİVERİ", &[]),
            ("RIVERİ", &[]),
            ("ırıver", &["rıver"]),
            ("IRIVER", &["rıver"]),
            ("IRİVER", &[]),
            ("İRİVER", &[]),
            ("İRIVER", &[]),
            ("ırıverı", &["rıver"]),
            ("IRIVERI", &["rıver"]),
            ("Irıverı", &["rıver"]),
        ],
    );
}

#[test]
fn case_insensitive() {
    let options = ImportOptions {
        ignore_case: true,
        ..ImportOptions::default()
    };
    let dictionary = load_with(&fixture("simple.aff"), &fixture("mixedcase.dic"), options);
    assert_stems(
        &dictionary,
        &[
            ("lucene", &["lucene", "lucen"]),
            ("LuCeNe", &["lucene", "lucen"]),
            ("mahoute", &["mahout"]),
            ("MaHoUte", &["mahout"]),
            ("solr", &["olr"]),
            ("abcd", &[]),
            ("ab", &["ab"]),
            ("abc", &["ab"]),
            ("apach", &["apach"]),
            ("apache", &["apach"]),
            ("foo", &["foo", "foo"]),
            ("food", &["foo"]),
            ("foos", &["foo"]),
            ("lucen", &["lucen"]),
            ("lucene", &["lucen", "lucene"]),
            ("mahout", &["mahout"]),
            ("moo", &["moo"]),
            ("mood", &["moo"]),
            ("olr", &["olr"]),
            ("abs", &[]),
            ("abe", &[]),
            ("sab", &[]),
            ("sapach", &[]),
            ("sapache", &[]),
            ("apachee", &[]),
            ("sfoo", &[]),
            ("sfoos", &[]),
            ("fooss", &[]),
            ("lucenee", &[]),
            ("solre", &[]),
        ],
    );
}

#[test]
fn case_sensitive() {
    let dictionary = load_fixture("casesensitive", "casesensitive");
    assert_stems(
        &dictionary,
        &[
            ("drink", &["drink"]),
            ("drinks", &["drink"]),
            ("drinkS", &["drink"]),
            ("gooddrinks", &["drink"]),
            ("Gooddrinks", &["drink", "drink"]),
            ("GOODdrinks", &["drink"]),
            ("gooddrinkS", &["drink"]),
            ("GooddrinkS", &["drink"]),
            ("gooddrink", &["drink"]),
            ("Gooddrink", &["drink", "drink"]),
            ("GOODdrink", &["drink"]),
            ("Drink", &["drink", "Drink"]),
            ("Drinks", &["drink", "Drink"]),
            ("DrinkS", &["Drink"]),
            ("goodDrinks", &["Drink"]),
            ("GoodDrinks", &["Drink"]),
            ("GOODDrinks", &["Drink"]),
            ("goodDrinkS", &["Drink"]),
            ("GoodDrinkS", &["Drink"]),
            ("GOODDrinkS", &["Drink"]),
            ("goodDrink", &["Drink"]),
            ("GoodDrink", &["Drink"]),
            ("GOODDrink", &["Drink"]),
            ("DRINK", &["DRINK", "drink", "Drink"]),
            ("DRINKs", &["DRINK"]),
            ("DRINKS", &["DRINK", "drink", "Drink"]),
            ("goodDRINKs", &["DRINK"]),
            ("GoodDRINKs", &["DRINK"]),
            ("GOODDRINKs", &["DRINK"]),
            ("goodDRINKS", &["DRINK"]),
            ("GoodDRINKS", &["DRINK"]),
            ("GOODDRINKS", &["DRINK", "drink", "drink"]),
            ("goodDRINK", &["DRINK"]),
            ("GoodDRINK", &["DRINK"]),
            ("GOODDRINK", &["DRINK", "drink", "drink"]),
        ],
    );
}

#[test]
fn complex_prefix() {
    let dictionary = load_fixture("complexprefix", "complexprefix");
    assert_stems(
        &dictionary,
        &[
            ("ptwofoo", &["foo"]),
            ("poneptwofoo", &["foo"]),
            ("foosuf", &["foo"]),
            ("ptwofoosuf", &["foo"]),
            ("poneptwofoosuf", &["foo"]),
            ("ponefoo", &[]),
            ("ponefoosuf", &[]),
            ("ptwoponefoo", &[]),
            ("ptwoponefoosuf", &[]),
        ],
    );
}

#[test]
fn compressed() {
    let dictionary = load_fixture("compressed", "compressed");
    assert_stems(
        &dictionary,
        &[
            ("apach", &["apach"]),
            ("apache", &["apach"]),
            ("apachee", &[]),
            ("XYZ", &["XYZ", "Xyz"]),
            ("XYZs", &["XYZ"]),
            ("XYZS", &["Xyz"]),
            ("xyz", &[]),
            ("mixedCase", &["mixedCase"]),
            ("MIXEDCASE", &["Mixedcase"]),
        ],
    );
}

#[test]
fn condition() {
    let dictionary = load_fixture("condition", "condition");
    assert_stems(
        &dictionary,
        &[
            ("hello", &["hello"]),
            ("try", &["try"]),
            ("tried", &["try"]),
            ("work", &["work"]),
            ("worked", &["work"]),
            ("rework", &["work"]),
            ("reworked", &["work"]),
            ("retried", &[]),
            ("workied", &[]),
            ("tryed", &[]),
            ("tryied", &[]),
            ("helloed", &[]),
        ],
    );
}

#[test]
fn condition_2() {
    let dictionary = load_fixture("condition2", "condition2");
    assert_stems(&dictionary, &[("monopolies", &["monopoly"])]);
}

#[test]
fn conv() {
    let dictionary = load_fixture("conv", "conv");
    assert_stems(
        &dictionary,
        &[
            ("drink", &["drInk"]),
            ("drInk", &["drInk"]),
            ("drInkAble", &["drInk"]),
            ("drInkABle", &["drInk"]),
            ("drinkABle", &["drInk"]),
        ],
    );
}

#[test]
fn dependencies() {
    let dictionary = load_fixture("dependencies", "dependencies");
    assert_stems(
        &dictionary,
        &[
            ("drink", &["drink", "drink"]),
            ("drinks", &["drink", "drink"]),
            ("drinkable", &["drink"]),
            ("drinkables", &["drink"]),
            ("undrinkable", &["drink"]),
            ("undrinkables", &["drink"]),
            ("undrink", &[]),
            ("undrinks", &[]),
            ("hydration", &["hydrate"]),
            ("dehydrate", &["hydrate"]),
            ("dehydration", &["hydrate"]),
            ("calorie", &["calorie", "calorie"]),
            ("calories", &["calorie"]),
        ],
    );
}

#[test]
fn double_escape() {
    let dictionary = load_fixture("double-escaped", "double-escaped");
    assert_stems(&dictionary, &[("adubo", &["adubar"])]);
}

#[test]
fn escaped() {
    let dictionary = load_fixture("escaped", "escaped");
    assert_stems(
        &dictionary,
        &[
            ("/", &["/"]),
            ("works", &["work"]),
            ("work", &["work"]),
            ("R2/D2", &["R2/D2", "R2/d2"]),
            ("R2/D2s", &["R2/D2"]),
            ("N/A", &["N/A"]),
            ("N/As", &[]),
            ("/a", &["/a"]),
        ],
    );
}

#[test]
fn flag_long() {
    let dictionary = load_fixture("flaglong", "flaglong");
    assert_stems(
        &dictionary,
        &[
            ("foo", &["foo"]),
            ("foos", &["foo"]),
            ("fooss", &[]),
            ("foobogus", &[]),
        ],
    );
}

#[test]
fn flag_num() {
    let dictionary = load_fixture("flagnum", "flagnum");
    assert_stems(
        &dictionary,
        &[("foo", &["foo"]), ("foos", &["foo"]), ("fooss", &[])],
    );
}

#[test]
fn full_strip() {
    let dictionary = load_fixture("fullstrip", "fullstrip");
    assert_stems(
        &dictionary,
        &[("tasty", &["beer"]), ("as", &["a"]), ("s", &[])],
    );
}

#[test]
fn homonyms() {
    let dictionary = load_fixture("homonyms", "homonyms");
    assert_stems(&dictionary, &[("works", &["work", "work"])]);
}

#[test]
fn ignore() {
    let dictionary = load_fixture("ignore", "ignore");
    assert_stems(
        &dictionary,
        &[
            ("drink", &["drink"]),
            ("drinkable", &["drink"]),
            ("dr'ink-able", &["drink"]),
            ("drank-able", &["drank"]),
            ("'-'-'-", &[]),
        ],
    );
}

#[test]
fn keep_case() {
    let dictionary = load_fixture("keepcase", "keepcase");
    assert_stems(
        &dictionary,
        &[
            ("drink", &["drink"]),
            ("Drink", &["drink"]),
            ("DRINK", &["drink"]),
            ("drinks", &["drink"]),
            ("Drinks", &["drink"]),
            ("DRINKS", &["drink"]),
            ("walk", &["walk"]),
            ("walks", &["walk"]),
            ("Walk", &["walk"]),
            ("Walks", &["walk"]),
            ("WALKS", &["walk"]),
            ("test", &["test"]),
            ("Test", &["test"]),
            ("TEST", &["test"]),
            ("baz.", &["baz."]),
            ("Baz.", &["baz."]),
            ("Quux.", &["Quux."]),
            ("QUUX.", &["Quux."]),
            ("Ways", &["way", "ways"]),
            ("WAYS", &["way", "ways"]),
        ],
    );
}

#[test]
fn morph() {
    let dictionary = load_fixture("morph", "morph");
    assert_stems(
        &dictionary,
        &[
            ("drink", &["drink"]),
            ("drinkable", &["drink"]),
            ("drinkableable", &[]),
        ],
    );
}

#[test]
fn morph_alias() {
    let dictionary = load_fixture("morphalias", "morphalias");
    assert_stems(
        &dictionary,
        &[
            ("feet", &["foot"]),
            ("feetscratcher", &["foot"]),
            ("work", &["workverb", "worknoun"]),
            ("works", &["workverb", "worknoun"]),
            ("notspecial", &["notspecial"]),
            ("simplenoun", &["simplenoun"]),
            ("simplenouns", &["simplenoun"]),
            ("simplenounscratcher", &[]),
        ],
    );
}

#[test]
fn morph_data() {
    let dictionary = load_fixture("morphdata", "morphdata");
    assert_stems(
        &dictionary,
        &[
            ("feet", &["foot"]),
            ("feetscratcher", &["foot"]),
            ("work", &["workverb", "worknoun"]),
            ("works", &["workverb", "worknoun"]),
            ("notspecial", &["notspecial"]),
            ("simplenoun", &["simplenoun"]),
            ("simplenouns", &["simplenoun"]),
            ("simplenounscratcher", &[]),
        ],
    );
}

#[test]
fn need_affix() {
    let dictionary = load_fixture("needaffix", "needaffix");
    assert_stems(
        &dictionary,
        &[
            ("drink", &["drink"]),
            ("drinks", &["drink"]),
            ("walk", &[]),
            ("walks", &["walk"]),
            ("prewalk", &["walk"]),
            ("prewalks", &["walk"]),
            ("test", &[]),
            ("pretest", &[]),
            ("tests", &[]),
            ("pretests", &[]),
        ],
    );
}

#[test]
fn only_in_compound() {
    let dictionary = load_fixture("onlyincompound", "onlyincompound");
    assert_stems(
        &dictionary,
        &[
            ("drink", &["drink"]),
            ("drinks", &["drink"]),
            ("drinked", &[]),
            ("predrink", &[]),
            ("predrinked", &[]),
            ("walk", &[]),
        ],
    );
}

#[test]
fn optional_condition() {
    let dictionary = load_fixture("optional-condition", "condition");
    assert_stems(
        &dictionary,
        &[
            ("hello", &["hello"]),
            ("try", &["try"]),
            ("tried", &["try"]),
            ("work", &["work"]),
            ("worked", &["work"]),
            ("rework", &["work"]),
            ("reworked", &["work"]),
            ("retried", &[]),
            ("workied", &[]),
            ("tryed", &[]),
            ("tryied", &[]),
            ("helloed", &[]),
        ],
    );
}

#[test]
fn spaces() {
    let dictionary = load_fixture("spaces", "spaces");
    assert_stems(
        &dictionary,
        &[
            ("four", &["four"]),
            ("fours", &["four"]),
            ("five", &["five"]),
            ("forty four", &["forty four"]),
            ("forty fours", &["forty four"]),
            ("forty five", &["forty five"]),
            ("fifty", &["50"]),
            ("fiftys", &["50"]),
            ("sixty", &["60"]),
            ("sixty four", &["64"]),
            ("fifty four", &["54"]),
            ("fifty fours", &["54"]),
        ],
    );
}

#[test]
fn stemmer() {
    let dictionary = load_fixture("simple", "simple");
    assert_stems(
        &dictionary,
        &[
            ("lucene", &["lucene", "lucen"]),
            ("mahoute", &["mahout"]),
            ("solr", &["olr"]),
            ("abcd", &[]),
            ("ab", &["ab"]),
            ("abc", &["ab"]),
            ("apach", &["apach"]),
            ("apache", &["apach"]),
            ("foo", &["foo", "foo"]),
            ("food", &["foo"]),
            ("foos", &["foo"]),
            ("lucen", &["lucen"]),
            ("lucene", &["lucen", "lucene"]),
            ("mahout", &["mahout"]),
            ("moo", &["moo"]),
            ("mood", &["moo"]),
            ("olr", &["olr"]),
            ("abs", &[]),
            ("abe", &[]),
            ("sab", &[]),
            ("sapach", &[]),
            ("sapache", &[]),
            ("apachee", &[]),
            ("sfoo", &[]),
            ("sfoos", &[]),
            ("fooss", &[]),
            ("lucenee", &[]),
            ("solre", &[]),
        ],
    );
}

#[test]
fn strange_overgeneration() {
    let dictionary = load_fixture("strange-overgeneration", "strange-overgeneration");
    assert_stems(
        &dictionary,
        &[
            ("btasty", &["beer"]),
            ("tasty", &[]),
            ("yuck", &[]),
            ("foo", &[]),
        ],
    );
}

#[test]
fn two_fold() {
    let dictionary = load_fixture("twofold", "morph");
    assert_stems(
        &dictionary,
        &[
            ("drink", &["drink"]),
            ("drinkable", &["drink"]),
            ("drinkables", &["drink"]),
            ("drinksable", &[]),
            ("drinkableable", &[]),
            ("drinks", &[]),
        ],
    );
}

#[test]
fn two_suffixes() {
    let dictionary = load_fixture("twosuffixes", "twosuffixes");
    assert_stems(
        &dictionary,
        &[
            ("drink", &["drink"]),
            ("drinkable", &["drink"]),
            ("drinks", &["drink"]),
            ("drinkableable", &[]),
            ("drinkss", &[]),
        ],
    );
}

#[test]
fn zero_affix() {
    let dictionary = load_fixture("zeroaffix", "zeroaffix");
    assert_stems(&dictionary, &[("drink", &["drinksierranevada"])]);
}

#[test]
fn zero_affix_2() {
    let dictionary = load_fixture("zeroaffix2", "zeroaffix2");
    assert_stems(&dictionary, &[("b", &["beer"])]);
}

#[test]
fn affixes_64k() {
    use std::fmt::Write as _;

    let mut affix = "SET UTF-8\nFLAG num\nSFX 1 Y 65536\n".to_owned();
    for suffix in 0..65536 {
        writeln!(affix, "SFX 1 0 {suffix:x} .").unwrap();
    }
    affix.push_str("SFX 2 Y 1\nSFX 2 0 s\n");
    let dictionary = load_with(affix.as_bytes(), b"1\ndrink/2\n", ImportOptions::default());
    assert_stems(&dictionary, &[("drinks", &["drink"])]);
}
