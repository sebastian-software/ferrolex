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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/FragmentChecker.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Quick rejection of impossible words.

/// An oracle for quickly checking that a specific part of a word can never be a
/// valid word. This allows speeding up the "modification" part of the suggester by
/// avoiding expensive checks on impossible words. Implementations may use
/// character case, n-grams, or whatever they like.
pub(crate) trait FragmentChecker {
    /// Checks if the given word range intersects any fragment which is impossible in
    /// the current language. For example, if the word is "aaax", and there are no
    /// "aaa" combinations in words accepted by the spell checker (but "aax" is
    /// valid), then `true` can be returned for all ranges in `0..3`, but not for
    /// `3..4`.
    ///
    /// The implementation must be monotonic: if some range is considered impossible,
    /// larger ranges encompassing it should also produce `true`.
    fn has_impossible_fragment_around(&self, word: &[char], start: usize, end: usize) -> bool;
}

/// Considers everything possible.
pub(crate) struct EverythingPossible;

impl FragmentChecker for EverythingPossible {
    fn has_impossible_fragment_around(&self, _word: &[char], _start: usize, _end: usize) -> bool {
        false
    }
}
