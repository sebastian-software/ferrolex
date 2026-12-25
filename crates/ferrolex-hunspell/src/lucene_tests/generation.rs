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

//! Entries for given word forms, from `TestHunspell`.

use super::{compress, load_fixture};

#[test]
fn compressing_is_minimal() {
    let dictionary = load_fixture("compress", "compress");
    for (words, forbidden, expected) in [
        (
            &["form", "formx"][..],
            &[][..],
            "edit [], add [form/X], extra [forms]",
        ),
        (
            &["formings", "forming", "form", "forms"],
            &[],
            "edit [], add [form/GS], extra []",
        ),
        (
            &["f", "fd", "fe", "ff"],
            &[],
            "edit [], add [f/def], extra []",
        ),
        (
            &["f", "fa", "fb", "fc"],
            &["fyy", "fxx"],
            "edit [], add [f/abc], extra []",
        ),
    ] {
        assert_eq!(compress(&dictionary, words, forbidden), expected);
    }
}

#[test]
fn compressing_is_fast_on_large_unrelated_word_sets() {
    let dictionary = load_fixture("compress", "compress");
    let letters = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"];
    assert_eq!(
        compress(&dictionary, &letters, &[]),
        "edit [], add [a, b, c, d, e, f, g, h, i, j, k, l], extra []"
    );
}

#[test]
fn compressing_with_prohibition() {
    let dictionary = load_fixture("compress", "compress");
    assert_eq!(
        compress(&dictionary, &["form", "forms"], &["formx"]),
        "edit [], add [form/S], extra []"
    );
    assert_eq!(
        compress(&dictionary, &["form", "formx"], &["forms"]),
        "edit [], add [form, formx], extra []"
    );
}
