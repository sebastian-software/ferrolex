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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/WordFormGenerator.java and
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/EntrySuggestion.java and
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/AffixedWord.java and
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/DictEntry.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Generation of word forms from dictionary entries, and the other way around.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::ControlFlow;
use std::rc::Rc;

use crate::affix_condition::AffixKind;
use crate::dictionary::{AffixId, Dictionary};
use crate::flags::{DEFAULT_FLAGS, Flag};
use crate::priority_queue::PriorityQueue;
use crate::stemmer::{SearchEnd, Stemmer};

/// Lucene uses this flag for directives that the affix file does not have.
const UNSET: Flag = 0;

/// A word form with the affixes that were added to a dictionary entry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct AffixedWord {
    pub(crate) word: Vec<char>,
    /// The dictionary entry.
    pub(crate) stem: Rc<[char]>,
    /// The ids of the prefixes, the outermost first.
    pub(crate) prefixes: Vec<AffixId>,
    /// The ids of the suffixes, the outermost first.
    pub(crate) suffixes: Vec<AffixId>,
}

/// A dictionary entry with its flags in the format of the dictionary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct DictionaryEntry {
    pub(crate) stem: String,
    pub(crate) flags: String,
}

/// Dictionary entries to add or edit to generate a given list of words, created by
/// [`WordFormGenerator::compress`].
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct EntrySuggestion {
    /// The existing dictionary entries whose flags would need changing.
    pub(crate) to_edit: Vec<DictionaryEntry>,
    pub(crate) to_add: Vec<DictionaryEntry>,
    /// Additional words that the entries generate and that were not requested.
    pub(crate) extra_generated: Vec<String>,
}

/// Generates possible word forms by adding affixes to stems, and suggests stems and
/// flags to generate a given set of words.
pub(crate) struct WordFormGenerator<'d> {
    dictionary: &'d Dictionary,
    affixes: BTreeMap<Flag, Vec<AffixEntry>>,
    stemmer: Stemmer<'d>,
    /// Whether word forms that the spell checker does not accept are left out.
    is_strict: bool,
}

struct AffixEntry {
    id: AffixId,
    kind: AffixKind,
    text: Vec<char>,
}

impl<'d> WordFormGenerator<'d> {
    pub(crate) fn new(dictionary: &'d Dictionary) -> Self {
        let mut affixes: BTreeMap<Flag, Vec<AffixEntry>> = BTreeMap::new();
        for kind in [AffixKind::Prefix, AffixKind::Suffix] {
            dictionary.affix_trie(kind).for_each(|text, ids| {
                for &id in ids {
                    let mut text = text.to_vec();
                    if kind == AffixKind::Suffix {
                        text.reverse();
                    }
                    affixes
                        .entry(dictionary.affix(id).flag)
                        .or_default()
                        .push(AffixEntry { id, kind, text });
                }
            });
        }
        Self {
            dictionary,
            affixes,
            stemmer: Stemmer::new(dictionary),
            is_strict: true,
        }
    }

    /// Generates a few forms too many, but avoids very expensive checks.
    pub(crate) fn without_checks(self) -> Self {
        Self {
            is_strict: false,
            ..self
        }
    }

    /// Generates all word forms for all dictionary entries with the given root word.
    /// This is equivalent to "unmunch" from the "hunspell-tools" package.
    pub(crate) fn all_word_forms(&self, root: &[char]) -> Vec<AffixedWord> {
        self.dictionary
            .lookup_word(root)
            .into_iter()
            .flat_map(crate::word_storage::Forms::iter)
            .flat_map(|form| {
                let flags = presentable_flags(self.dictionary.flag_lookup.flags(form.flag_set));
                self.word_forms(root, &flags)
            })
            .collect()
    }

    /// Generates all word forms for the given root pretending it has the given flags.
    pub(crate) fn word_forms(&self, stem: &[char], flags: &[Flag]) -> Vec<AffixedWord> {
        if !self.should_consider_at_all(flags) {
            return Vec::new();
        }
        // An entry can repeat a flag.
        let flags: BTreeSet<Flag> = flags.iter().copied().collect();
        let flags: Vec<Flag> = flags.into_iter().collect();
        let bare = AffixedWord {
            word: stem.to_vec(),
            stem: stem.into(),
            prefixes: Vec::new(),
            suffixes: Vec::new(),
        };
        let mut result = Vec::new();
        let need_affix = self.dictionary.directives.need_affix;
        if need_affix.is_none_or(|flag| !flags.contains(&flag)) {
            result.push(bare.clone());
        }
        self.expand(&bare, &flags, &mut result);
        result
    }

    /// Checks that the word form is accepted by the spell checker and analyzed to be
    /// a form of the original dictionary entry.
    fn can_stem_to_original(&self, derived: &AffixedWord) -> bool {
        if self.is_forbidden_word(&derived.word) {
            return false;
        }
        let mut found_stem = false;
        let mut found_forbidden = false;
        let _ = self
            .stemmer
            .find_candidates(&derived.word, &mut |candidate| {
                let word = candidate.word();
                if self.is_forbidden_word(&word) {
                    found_forbidden = true;
                    return ControlFlow::Break(SearchEnd::Settled);
                }
                found_stem |= *word == *derived.stem;
                if found_stem {
                    ControlFlow::Break(SearchEnd::Settled)
                } else {
                    ControlFlow::Continue(())
                }
            });
        found_stem && !found_forbidden
    }

    fn is_forbidden_word(&self, word: &[char]) -> bool {
        let dictionary = self.dictionary;
        dictionary.directives.forbidden_word.is_some()
            && dictionary.lookup_word(word).is_some_and(|forms| {
                dictionary.any_has_flag(forms, dictionary.directives.forbidden_word)
            })
    }

    fn expand(&self, stem: &AffixedWord, flags: &[Flag], result: &mut Vec<AffixedWord>) {
        for &flag in flags {
            let Some(entries) = self.affixes.get(&flag) else {
                continue;
            };
            if !self.is_compatible_with_previous_affixes(stem, entries[0].kind, flag) {
                continue;
            }
            for entry in entries {
                let Some(derived) = self.apply(entry, stem) else {
                    continue;
                };
                let affix = self.dictionary.affix(entry.id);
                let append = self.dictionary.flag_lookup.flags(affix.append);
                if !self.should_consider_at_all(append) {
                    continue;
                }
                if !self.is_strict || self.can_stem_to_original(&derived) {
                    result.push(derived.clone());
                }
                if affix.is_cross_product {
                    self.expand(&derived, &self.update_flags(flags, flag, append), result);
                }
            }
        }
    }

    fn apply(&self, entry: &AffixEntry, stem: &AffixedWord) -> Option<AffixedWord> {
        let affix = self.dictionary.affix(entry.id);
        let strip = self.dictionary.strip(affix);
        let stripped = match entry.kind {
            AffixKind::Prefix => stem.word.strip_prefix(strip),
            AffixKind::Suffix => stem.word.strip_suffix(strip),
        }?;
        if self
            .dictionary
            .condition(affix)
            .is_some_and(|condition| condition.accepts_stem(stripped, None) == Ok(false))
        {
            return None;
        }
        let mut derived = stem.clone();
        match entry.kind {
            AffixKind::Prefix => {
                derived.word = [&entry.text, stripped].concat();
                derived.prefixes.insert(0, entry.id);
            }
            AffixKind::Suffix => {
                derived.word = [stripped, &entry.text].concat();
                derived.suffixes.insert(0, entry.id);
            }
        }
        Some(derived)
    }

    /// Lucene confuses the flag 0 in the files with [`UNSET`].
    fn should_consider_at_all(&self, flags: &[Flag]) -> bool {
        let directives = &self.dictionary.directives;
        ![
            directives.compound_begin,
            directives.compound_middle,
            directives.compound_end,
            directives.forbidden_word,
            directives.only_in_compound,
        ]
        .iter()
        .any(|flag| flags.contains(&flag.unwrap_or(UNSET)))
    }

    fn update_flags(&self, flags: &[Flag], to_remove: Flag, to_append: &[Flag]) -> Vec<Flag> {
        let need_affix = self.dictionary.directives.need_affix.unwrap_or(UNSET);
        let updated: BTreeSet<Flag> = flags
            .iter()
            .filter(|&&flag| flag != to_remove)
            // Lucene leaves a gap in the new array, which looks like the flag 0.
            .map(|&flag| if flag == need_affix { UNSET } else { flag })
            .chain(to_append.iter().copied())
            .collect();
        updated.into_iter().collect()
    }

    fn is_compatible_with_previous_affixes(
        &self,
        stem: &AffixedWord,
        kind: AffixKind,
        flag: Flag,
    ) -> bool {
        let same_affixes = match kind {
            AffixKind::Prefix => &stem.prefixes,
            AffixKind::Suffix => &stem.suffixes,
        };
        let is_allowed = match (kind, same_affixes.len()) {
            (_, 2) => false,
            (AffixKind::Prefix, 1) => self.dictionary.directives.complex_prefixes,
            (AffixKind::Prefix, _) => true,
            (AffixKind::Suffix, _) => stem.prefixes.is_empty(),
        };
        is_allowed
            && (same_affixes.len() != 1
                || self
                    .dictionary
                    .is_flag_appended_by_affix(Some(same_affixes[0]), flag))
    }

    /// Traverses the whole dictionary and derives all word forms for each of the
    /// entries. Only "simple" words are returned, no compounding flags are processed.
    /// Upper- and title-case variations are not returned, even if the spell checker
    /// accepts them.
    pub(crate) fn generate_all_simple_words(&self, mut consumer: impl FnMut(&AffixedWord)) {
        let form_step = self.dictionary.form_step();
        let Ok(()) = self
            .dictionary
            .words
            .process_words(1, usize::MAX, false, |entry| {
                // With morphological data, Lucene looks at every second homonym only.
                for form in entry.forms.iter().step_by(form_step) {
                    let flags = self.dictionary.flag_lookup.flags(form.flag_set);
                    self.word_forms(entry.root, flags)
                        .iter()
                        .for_each(&mut consumer);
                }
                Ok::<_, std::convert::Infallible>(())
            });
    }

    /// Given a list of words, tries to produce a smaller set of dictionary entries
    /// (with some flags) that would generate these words. This is equivalent to
    /// "munch" from the "hunspell-tools" package. The algorithm tries to minimize the
    /// number of the dictionary entries to add or change, the number of flags
    /// involved, and the number of non-requested additionally generated words.
    ///
    /// The `forbidden` words are not generated and must not be among the requested
    /// ones. The result is `None` if the algorithm could not generate anything.
    pub(crate) fn compress(&self, words: &[&str], forbidden: &[&str]) -> Option<EntrySuggestion> {
        debug_assert!(!words.iter().any(|word| forbidden.contains(word)));
        if words.is_empty() {
            return None;
        }
        WordCompressor::new(self, words, forbidden).compress()
    }
}

/// Flags without those from the range that is reserved for the engine.
fn presentable_flags(flags: &[Flag]) -> Vec<Flag> {
    flags
        .iter()
        .copied()
        .filter(|&flag| flag < DEFAULT_FLAGS)
        .collect()
}

/// Flags that were removed from one word together.
type FlagSet = BTreeSet<Flag>;

type Stem = Rc<[char]>;

type StemWithFlags = (Stem, BTreeSet<FlagSet>);

/// The stems of a possible solution with their flags, in insertion order.
type StemsToFlags = Vec<StemWithFlags>;

struct State {
    stems: StemsToFlags,
    under_generated: usize,
    over_generated: usize,
    /// The maximum number of requested forms possibly generated by adding only flags
    /// to this state.
    potential_coverage: usize,
}

struct WordCompressor<'g, 'd> {
    generator: &'g WordFormGenerator<'d>,
    forbidden: HashSet<Vec<char>>,
    words: HashSet<Vec<char>>,
    existing_stems: HashSet<Stem>,
    possible_flags: HashMap<Stem, Vec<FlagSet>>,
    /// The words that can be derived from each stem, in insertion order.
    stems_to_forms: Vec<(Stem, Vec<usize>)>,
    expansion_cache: RefCell<HashMap<StemWithFlags, Rc<[Vec<char>]>>>,
}

impl<'g, 'd> WordCompressor<'g, 'd> {
    fn new(generator: &'g WordFormGenerator<'d>, words: &[&str], forbidden: &[&str]) -> Self {
        let to_chars = |words: &[&str]| -> Vec<Vec<char>> {
            words.iter().map(|word| word.chars().collect()).collect()
        };
        let words = to_chars(words);
        let mut compressor = Self {
            generator,
            forbidden: to_chars(forbidden).into_iter().collect(),
            words: words.iter().cloned().collect(),
            existing_stems: HashSet::new(),
            possible_flags: HashMap::new(),
            stems_to_forms: Vec::new(),
            expansion_cache: RefCell::default(),
        };
        for word in &words {
            let index = words
                .iter()
                .position(|other| other == word)
                .expect("the word is in the list");
            compressor.register_stem(&word[..].into(), index);
            compressor
                .possible_flags
                .entry(word[..].into())
                .or_default();
            let mut candidates: Vec<(Stem, FlagSet)> = Vec::new();
            let _ = generator.stemmer.find_candidates(word, &mut |candidate| {
                let affixes = candidate.affixes;
                let flags = [
                    affixes.outer_prefix,
                    affixes.inner_prefix,
                    affixes.outer_suffix,
                    affixes.inner_suffix,
                ]
                .into_iter()
                .flatten()
                .map(|affix| generator.dictionary.affix(affix).flag)
                .collect();
                candidates.push((candidate.word().into(), flags));
                ControlFlow::Continue(())
            });
            for (stem, flags) in candidates {
                let is_allowed = compressor.forbidden.is_empty()
                    || !compressor
                        .generated_by(&stem, &BTreeSet::from([flags.clone()]))
                        .iter()
                        .any(|word| compressor.forbidden.contains(word));
                if is_allowed {
                    compressor.register_stem(&stem, index);
                    let possible_flags = compressor.possible_flags.entry(stem).or_default();
                    if !possible_flags.contains(&flags) {
                        possible_flags.push(flags);
                    }
                }
            }
        }
        compressor.existing_stems = compressor
            .stems_to_forms
            .iter()
            .filter(|(stem, _)| generator.dictionary.lookup_word(stem).is_some())
            .map(|(stem, _)| Rc::clone(stem))
            .collect();
        compressor
    }

    fn register_stem(&mut self, stem: &Stem, word: usize) {
        match self.stems_to_forms.iter_mut().find(|(s, _)| s == stem) {
            Some((_, words)) if words.contains(&word) => {}
            Some((_, words)) => words.push(word),
            None => self.stems_to_forms.push((Rc::clone(stem), vec![word])),
        }
    }

    fn compress(&self) -> Option<EntrySuggestion> {
        let mut sorted_stems: Vec<&(Stem, Vec<usize>)> = self.stems_to_forms.iter().collect();
        sorted_stems.sort_by_key(|(stem, words)| {
            std::cmp::Reverse((self.existing_stems.contains(stem), words.len()))
        });
        let fitness = |state: &State| {
            (
                std::cmp::Reverse(state.potential_coverage),
                state.stems.len(),
                state.under_generated,
                state.over_generated,
            )
        };
        let mut queue = PriorityQueue::new(|a: &State, b: &State| fitness(a) < fitness(b));
        let mut visited: HashSet<BTreeMap<Stem, BTreeSet<FlagSet>>> = HashSet::new();
        queue.push(State {
            stems: Vec::new(),
            under_generated: self.words.len(),
            over_generated: 0,
            potential_coverage: 0,
        });
        while let Some(state) = queue.pop() {
            if state.under_generated == 0 {
                return Some(self.to_suggestion(&state));
            }
            for (stem, _) in &sorted_stems {
                if state.stems.iter().any(|(s, _)| s == stem) {
                    continue;
                }
                let mut stems = state.stems.clone();
                stems.push((Rc::clone(stem), BTreeSet::new()));
                if visited.insert(stems.iter().cloned().collect())
                    && let Some(next) = self.new_state(stems)
                    && (state.under_generated > next.under_generated
                        || next.potential_coverage > state.potential_coverage)
                {
                    queue.push(next);
                }
            }
            if state.potential_coverage < self.words.len() {
                // Do not add flags until the suggested entries can potentially cover
                // all requested forms.
                continue;
            }
            for (index, (stem, flag_sets)) in state.stems.iter().enumerate() {
                for flags in self.possible_flags.get(stem).into_iter().flatten() {
                    if flag_sets.contains(flags) {
                        continue;
                    }
                    let mut stems = state.stems.clone();
                    stems[index].1.insert(flags.clone());
                    if visited.insert(stems.iter().cloned().collect())
                        && let Some(next) = self.new_state(stems)
                        && state.under_generated > next.under_generated
                    {
                        queue.push(next);
                    }
                }
            }
        }
        None
    }

    fn to_suggestion(&self, state: &State) -> EntrySuggestion {
        let mut result = EntrySuggestion::default();
        for (stem, flag_sets) in &state.stems {
            let flags: Vec<Flag> = flatten(flag_sets);
            self.add_entry(&mut result, stem, &flags);
        }
        let extra: BTreeSet<Vec<char>> = self.all_generated(&state.stems).collect();
        for word in extra {
            if self.words.contains(&word) || self.existing_stems.contains(&word[..]) {
                continue;
            }
            let forbidden_word = self.generator.dictionary.directives.forbidden_word;
            if self.forbidden.contains(&word)
                && let Some(forbidden_word) = forbidden_word
            {
                self.add_entry(&mut result, &word, &[forbidden_word]);
            } else {
                result.extra_generated.push(word.into_iter().collect());
            }
        }
        result
    }

    fn add_entry(&self, result: &mut EntrySuggestion, stem: &[char], flags: &[Flag]) {
        let list = if self.existing_stems.contains(stem) {
            &mut result.to_edit
        } else {
            &mut result.to_add
        };
        list.push(DictionaryEntry {
            stem: stem.iter().collect(),
            flags: self
                .generator
                .dictionary
                .directives
                .flag_parsing
                .print_flags(flags),
        });
    }

    fn new_state(&self, stems: StemsToFlags) -> Option<State> {
        let generated: HashSet<Vec<char>> = self.all_generated(&stems).collect();
        if generated.iter().any(|word| self.forbidden.contains(word)) {
            return None;
        }
        let covered: HashSet<usize> = stems
            .iter()
            .flat_map(|(stem, _)| self.stems_to_forms.iter().filter(move |(s, _)| s == stem))
            .flat_map(|(_, words)| words.iter().copied())
            .collect();
        Some(State {
            stems,
            under_generated: self.words.difference(&generated).count(),
            over_generated: generated.difference(&self.words).count(),
            potential_coverage: covered.len(),
        })
    }

    fn all_generated<'a>(
        &'a self,
        stems: &'a StemsToFlags,
    ) -> impl Iterator<Item = Vec<char>> + 'a {
        stems
            .iter()
            .flat_map(|(stem, flags)| self.generated_by(stem, flags).to_vec())
    }

    fn generated_by(&self, stem: &Stem, flags: &BTreeSet<FlagSet>) -> Rc<[Vec<char>]> {
        let key = (Rc::clone(stem), flags.clone());
        if let Some(words) = self.expansion_cache.borrow().get(&key) {
            return Rc::clone(words);
        }
        let words: Rc<[Vec<char>]> = self
            .generator
            .word_forms(stem, &presentable_flags(&flatten(flags)))
            .into_iter()
            .map(|form| form.word)
            .collect();
        self.expansion_cache
            .borrow_mut()
            .insert(key, Rc::clone(&words));
        words
    }
}

fn flatten(flag_sets: &BTreeSet<FlagSet>) -> Vec<Flag> {
    let flags: BTreeSet<Flag> = flag_sets.iter().flatten().copied().collect();
    flags.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loading::{ImportOptions, load};

    fn forms(affix: &str, words: &str) -> Vec<String> {
        let dictionary = load(
            affix.as_bytes(),
            &[words.as_bytes()],
            ImportOptions::default(),
        )
        .unwrap();
        let forms = WordFormGenerator::new(&dictionary).all_word_forms(&['a']);
        forms
            .iter()
            .map(|form| form.word.iter().collect())
            .collect()
    }

    #[test]
    fn ignores_entries_with_the_flag_0() {
        let affix = "FLAG num\nSFX 0 N 1\nSFX 0 0 x .\nSFX 1 N 1\nSFX 1 0 y .\n";
        assert_eq!(forms(affix, "1\na/1\n"), ["a", "ay"]);
        assert_eq!(forms(affix, "1\na/0,1\n"), [""; 0]);
    }
}
