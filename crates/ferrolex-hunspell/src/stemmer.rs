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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/Stemmer.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Removal of affixes from words.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::convert::Infallible;
use std::hash::{Hash, Hasher};
use std::ops::ControlFlow;

use rustc_hash::FxHashSet;

use crate::affix_condition::AffixKind;
use crate::affix_trie::AffixNode;
use crate::chars::{is_lower, to_upper};
use crate::dictionary::{AffixId, Dictionary, StripId};
use crate::flag_enumerator::FlagSetId;
use crate::flags::{Flag, SpecialFlag};
use crate::timeout::{self, Checked, Stopped, TimeLimit};
use crate::word_case::WordCase;
use crate::word_context::WordContext;
use crate::word_storage::{Forms, Joined, WordHash};

/// No word can be split in so many ways, so the prefixes most likely make it longer.
const MAX_REMAINING_WORDS: usize = 256;

/// The affixes that were removed from a word, at most three.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Affixes {
    pub(crate) outer_prefix: Option<AffixId>,
    pub(crate) inner_prefix: Option<AffixId>,
    pub(crate) outer_suffix: Option<AffixId>,
    pub(crate) inner_suffix: Option<AffixId>,
}

impl Affixes {
    pub(crate) fn is_empty(self) -> bool {
        self == Self::default()
    }
}

/// A dictionary entry that a word can be derived from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FoundRoot<'w> {
    /// The text of the dictionary entry.
    pub(crate) stem: &'w [char],
    pub(crate) flag_set: FlagSetId,
    pub(crate) morph_data_id: u32,
    pub(crate) affixes: Affixes,
}

/// A word that remains after removing affixes and may be a dictionary entry.
pub(crate) struct StemCandidate<'c, 'd> {
    stripped: &'c StrippedWord<'c, 'd>,
    /// All affixes that were removed.
    pub(crate) affixes: Affixes,
}

impl StemCandidate<'_, '_> {
    pub(crate) fn word(&self) -> Cow<'_, [char]> {
        self.stripped.word.to_word()
    }
}

/// The strip text and the result of the last lookup. Many affixes with the same text
/// also have the same strip text, so that they lead to the same word.
type LastLookup<'d> = Cell<Option<(StripId, Option<Forms<'d>>)>>;

impl<'d> StrippedWord<'_, 'd> {
    /// The dictionary entries for the word.
    fn forms(&self, dictionary: &'d Dictionary) -> Option<Forms<'d>> {
        let strip = dictionary.affix(self.affix).strip;
        match self.lookup.get() {
            Some((last_strip, forms)) if last_strip == strip => forms,
            _ => {
                let forms = dictionary.words.lookup(self.word);
                self.lookup.set(Some((strip, forms)));
                forms
            }
        }
    }
}

/// A word from which one more affix was removed.
struct StrippedWord<'w, 'd> {
    word: Joined<'w>,
    affix: AffixId,
    kind: AffixKind,
    lookup: &'w LastLookup<'d>,
}

/// What remains after removing at least two prefixes.
#[derive(Eq, PartialEq)]
struct RemainingWord {
    text: Vec<char>,
    hash: WordHash,
    /// The first and the last prefix.
    affixes: Affixes,
}

impl Hash for RemainingWord {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // The hash of the text is already known, and the text can be long.
        self.hash.hash(state);
    }
}

/// What to look for when removing affixes.
#[derive(Clone, Copy)]
struct Search<'s> {
    context: WordContext,
    /// Whether words that are not in the dictionary can be left out.
    known_only: bool,
    /// Where the search for more prefixes was already started. Trying them again would
    /// only find the same roots, but could double the work with each prefix.
    tried: &'s RefCell<FxHashSet<RemainingWord>>,
}

/// Why a search ended before it had tried everything.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SearchEnd {
    /// The rest does not matter for the result.
    Settled,
    /// The time was over, so the result is not known.
    Stopped,
}

/// Goes on with a search unless the time is over.
pub(crate) fn unless_stopped<T>(result: Checked<T>) -> ControlFlow<SearchEnd, T> {
    match result {
        Ok(value) => ControlFlow::Continue(value),
        Err(Stopped) => ControlFlow::Break(SearchEnd::Stopped),
    }
}

/// Receives the roots of a word and decides whether the search goes on.
pub(crate) type RootProcessor<'p> = dyn FnMut(&FoundRoot<'_>) -> ControlFlow<SearchEnd> + 'p;

/// Receives the words that remain after removing affixes.
pub(crate) type CandidateProcessor<'p, 'd> =
    dyn FnMut(&StemCandidate<'_, 'd>) -> ControlFlow<SearchEnd> + 'p;

/// Receives the case variants of a word. The case is missing for guesses about "ß".
pub(crate) type VariantProcessor<'p, B> =
    dyn FnMut(&[char], Option<WordCase>) -> ControlFlow<B> + 'p;

/// Uses the affix rules declared in the [`Dictionary`] to find the stems of a word.
/// It conforms to the algorithm in Hunspell, including recursive suffix stripping.
#[derive(Clone, Copy)]
pub(crate) struct Stemmer<'d> {
    dictionary: &'d Dictionary,
    time_limit: Option<&'d TimeLimit>,
}

impl<'d> Stemmer<'d> {
    pub(crate) fn new(dictionary: &'d Dictionary) -> Self {
        Self {
            dictionary,
            time_limit: None,
        }
    }

    pub(crate) fn with_time_limit(self, time_limit: &'d TimeLimit) -> Self {
        Self {
            time_limit: Some(time_limit),
            ..self
        }
    }

    fn spend(self, work: usize) -> ControlFlow<SearchEnd> {
        unless_stopped(timeout::spend(self.time_limit, work))
    }

    /// Finds the stems of a word, including those of its case variants.
    pub(crate) fn stem(self, word: &[char]) -> Vec<Vec<char>> {
        let mut stems = Vec::new();
        self.analyze(word, &mut |root| {
            stems.push(self.output_stem(root));
        });
        stems
    }

    pub(crate) fn analyze(self, word: &[char], processor: &mut dyn FnMut(&FoundRoot<'_>)) {
        let word = if self.dictionary.needs_input_cleaning(word) {
            let Some(cleaned) = self.dictionary.clean_input(word) else {
                return;
            };
            Cow::Owned(cleaned)
        } else {
            Cow::Borrowed(word)
        };
        if word.is_empty() {
            return;
        }
        let mut process = |word: &[char]| {
            // There is no time limit, so the search cannot be stopped.
            let _ = self.find_roots(word, WordContext::SimpleWord, &mut |root| {
                processor(root);
                ControlFlow::Continue(())
            });
        };
        process(&word);
        let word_case = self.case_of(&word);
        if matches!(word_case, WordCase::Upper | WordCase::Title) {
            let ControlFlow::Continue(()) =
                self.vary_case::<Infallible>(&word, word_case, &mut |variant, _| {
                    process(variant);
                    ControlFlow::Continue(())
                });
        }
    }

    /// Calls the processor for the case variants of a word that Hunspell tries,
    /// together with the original case, unless the variant is a guess about "ß".
    pub(crate) fn vary_case<B>(
        self,
        word: &[char],
        word_case: WordCase,
        processor: &mut VariantProcessor<'_, B>,
    ) -> ControlFlow<B> {
        let mut lower = if word_case == WordCase::Upper {
            let title = self.fold_title(word);
            if let Some(apostrophe) = capitalize_after_apostrophe(&title) {
                processor(&apostrophe, Some(word_case))?;
            }
            processor(&title, Some(word_case))?;
            if self.dictionary.directives.check_sharp_s {
                vary_sharp_s(&title, processor)?;
            }
            title
        } else {
            word.to_vec()
        };
        if self.dictionary.is_dot_i_case_change_disallowed(word) {
            return ControlFlow::Continue(());
        }
        lower[0] = self.dictionary.case_fold(lower[0]);
        processor(&lower, Some(word_case))?;
        if word_case == WordCase::Upper && self.dictionary.directives.check_sharp_s {
            vary_sharp_s(&lower, processor)?;
        }
        ControlFlow::Continue(())
    }

    /// The case of a word if variants of it should be tried, otherwise
    /// [`WordCase::Mixed`].
    pub(crate) fn case_of(self, word: &[char]) -> WordCase {
        if self.dictionary.ignore_case || word.first().is_none_or(|&c| is_lower(c)) {
            WordCase::Mixed
        } else {
            WordCase::of(word)
        }
    }

    fn fold_title(self, word: &[char]) -> Vec<char> {
        let mut title = word.to_vec();
        for c in &mut title[1..] {
            *c = self.dictionary.case_fold(*c);
        }
        title
    }

    /// Finds the dictionary entries that the word can be derived from, until the
    /// processor needs no more of them or a flag forbids the word in this context.
    ///
    /// An error means that the time is over, and that there may be more roots.
    pub(crate) fn find_roots(
        self,
        word: &[char],
        context: WordContext,
        processor: &mut RootProcessor<'_>,
    ) -> Checked<()> {
        match self.search_roots(word, context, processor) {
            ControlFlow::Continue(()) | ControlFlow::Break(SearchEnd::Settled) => Ok(()),
            ControlFlow::Break(SearchEnd::Stopped) => Err(Stopped),
        }
    }

    fn search_roots(
        self,
        word: &[char],
        context: WordContext,
        processor: &mut RootProcessor<'_>,
    ) -> ControlFlow<SearchEnd> {
        let dictionary = self.dictionary;
        for form in dictionary
            .lookup_word(word)
            .into_iter()
            .flat_map(Forms::iter)
        {
            self.spend(1)?;
            // We cannot add this form, it is a pseudo stem requiring an affix.
            if dictionary.has_flag(form.flag_set, dictionary.directives.need_affix) {
                continue;
            }
            if matches!(
                context,
                WordContext::CompoundBegin | WordContext::CompoundMiddle
            ) && dictionary.has_flag(form.flag_set, dictionary.directives.compound_forbid)
            {
                return ControlFlow::Break(SearchEnd::Settled);
            }
            if self.is_root_compatible(context, None, form.flag_set) {
                processor(&FoundRoot {
                    stem: word,
                    flag_set: form.flag_set,
                    morph_data_id: form.morph_data_id,
                    affixes: Affixes::default(),
                })?;
            }
        }
        let search = Search {
            context,
            known_only: true,
            tried: &RefCell::default(),
        };
        self.remove_affixes(
            Joined::new(word, &[]),
            search,
            true,
            Affixes::default(),
            &mut |candidate| self.check_candidate(candidate, context, processor),
        )
    }

    /// Finds the words that remain after removing affixes, whether or not they are in
    /// the dictionary.
    #[cfg(test)]
    pub(crate) fn find_candidates(
        self,
        word: &[char],
        processor: &mut CandidateProcessor<'_, 'd>,
    ) -> ControlFlow<SearchEnd> {
        let search = Search {
            context: WordContext::SimpleWord,
            known_only: false,
            tried: &RefCell::default(),
        };
        let word = Joined::new(word, &[]);
        self.remove_affixes(word, search, true, Affixes::default(), processor)
    }

    fn check_candidate(
        self,
        candidate: &StemCandidate<'_, 'd>,
        context: WordContext,
        processor: &mut RootProcessor<'_>,
    ) -> ControlFlow<SearchEnd> {
        let dictionary = self.dictionary;
        let stripped = candidate.stripped;
        let Some(forms) = stripped.forms(dictionary) else {
            return ControlFlow::Continue(());
        };
        let Affixes {
            outer_prefix,
            inner_prefix,
            ..
        } = candidate.affixes;
        let flag = dictionary.affix(stripped.affix).flag;
        let last_affix = Some(stripped.affix);
        for form in forms.iter() {
            self.spend(1)?;
            if !dictionary.has_flag(form.flag_set, flag)
                && !dictionary.is_flag_appended_by_affix(inner_prefix.or(outer_prefix), flag)
            {
                continue;
            }
            if let (Some(prefix), None) = (outer_prefix, inner_prefix) {
                let prefix_flag = dictionary.affix(prefix).flag;
                if !dictionary.has_flag(form.flag_set, prefix_flag)
                    && !dictionary.is_flag_appended_by_affix(last_affix, prefix_flag)
                {
                    continue;
                }
            }
            if self.is_root_compatible(context, last_affix, form.flag_set) {
                processor(&FoundRoot {
                    stem: &candidate.word(),
                    flag_set: form.flag_set,
                    morph_data_id: form.morph_data_id,
                    affixes: candidate.affixes,
                })?;
            }
        }
        ControlFlow::Continue(())
    }

    /// The stem to present for a root, which morphological data and output
    /// conversion can change.
    fn output_stem(self, root: &FoundRoot<'_>) -> Vec<char> {
        let exception = self.stem_exception(root.morph_data_id);
        let stem = exception.map_or_else(|| root.stem.to_vec(), |stem| stem.chars().collect());
        self.dictionary.convert_output(stem)
    }

    fn stem_exception(self, morph_data_id: u32) -> Option<&'d str> {
        if morph_data_id == 0 {
            return None;
        }
        let data = &self.dictionary.morph_data[morph_data_id as usize];
        let start = if data.starts_with("st:") {
            0
        } else {
            data.find(" st:")?
        };
        // Like Lucene, this keeps the colon if "st:" is not the first field.
        let stem = &data[start + "st:".len()..];
        Some(stem.split(' ').next().unwrap_or(stem))
    }

    /// Removes affixes from the word. It is called recursively when applying affixes
    /// one by one; `affixes` are those that were already removed.
    fn remove_affixes(
        self,
        word: Joined<'_>,
        search: Search<'_>,
        do_prefix: bool,
        affixes: Affixes,
        processor: &mut CandidateProcessor<'_, 'd>,
    ) -> ControlFlow<SearchEnd> {
        let hash = word.hash();
        let word = word.to_word();
        self.spend(word.len())?;
        if do_prefix {
            self.remove_prefix(&word, search, affixes, processor)?;
        }
        self.remove_suffix(&word, hash, search, affixes, processor)
    }

    fn remove_prefix(
        self,
        word: &[char],
        search: Search<'_>,
        affixes: Affixes,
        processor: &mut CandidateProcessor<'_, 'd>,
    ) -> ControlFlow<SearchEnd> {
        let dictionary = self.dictionary;
        let trie = &dictionary.prefixes;
        let mut node = AffixNode::ROOT;
        let limit = word.len() + usize::from(dictionary.directives.full_strip);
        for length in 0..limit {
            if length > 0 {
                let Some(next) = trie.next(node, word[length - 1]) else {
                    break;
                };
                node = next;
            }
            let Some(group) = trie.group(node) else {
                continue;
            };
            self.spend(group.affixes.len())?;
            let stem = &word[length..];
            let stem_hash = WordHash::of(stem);
            let lookup = LastLookup::default();
            let mut impossible_strip = None;
            for &prefix in group.affixes {
                if Some(prefix) == affixes.outer_prefix {
                    continue;
                }
                let rule = dictionary.affix(prefix);
                if impossible_strip == Some(rule.strip) {
                    continue;
                }
                let strip = dictionary.strip(rule);
                let hash = WordHash::of(strip).followed_by_word(stem_hash, stem.len());
                let stripped = StrippedWord {
                    word: Joined::with_hash(strip, stem, hash),
                    affix: prefix,
                    kind: AffixKind::Prefix,
                    lookup: &lookup,
                };
                // Many Finnish prefix flags restore the same text. Rule compatibility
                // cannot matter if neither that text nor a suffix removal yields a root.
                if search.known_only
                    && group.affixes.len() >= 8
                    && !dictionary.directives.complex_prefixes
                    && stripped.forms(dictionary).is_none()
                    && !self.possible_suffix_root(stripped.word)?
                {
                    impossible_strip = Some(rule.strip);
                    continue;
                }
                if self.accepts_affix(prefix, AffixKind::Prefix, stem, affixes, search.context)? {
                    self.apply_affix(&stripped, search, affixes, processor)?;
                }
            }
        }
        ControlFlow::Continue(())
    }

    /// Conservative check before repeating the same suffix traversal for another flag.
    fn possible_suffix_root(self, joined: Joined<'_>) -> ControlFlow<SearchEnd, bool> {
        let dictionary = self.dictionary;
        let mut hash = joined.hash();
        let text = joined.to_word();
        let trie = &dictionary.suffixes;
        let mut node = AffixNode::ROOT;
        for length in (0..=text.len()).rev() {
            if length < text.len() {
                let Some(next) = trie.next(node, text[length]) else {
                    break;
                };
                node = next;
                hash = hash.without_last(text[length]);
            }
            if let Some(group) = trie.group(node) {
                self.spend(group.strips.len())?;
                if group.has_second_stage
                    || group.strips.iter().any(|&strip| {
                        let tail = dictionary.strip_text(strip);
                        dictionary
                            .words
                            .lookup(Joined::with_hash(
                                &text[..length],
                                tail,
                                hash.followed_by(tail),
                            ))
                            .is_some()
                    })
                {
                    return ControlFlow::Continue(true);
                }
            }
        }
        ControlFlow::Continue(false)
    }

    fn remove_suffix(
        self,
        word: &[char],
        mut stem_hash: WordHash,
        search: Search<'_>,
        affixes: Affixes,
        processor: &mut CandidateProcessor<'_, 'd>,
    ) -> ControlFlow<SearchEnd> {
        let dictionary = self.dictionary;
        let needs_permit = search.context.is_compound()
            && !search
                .context
                .is_affix_allowed_without_special_permit(false);
        let may_have_second_stage = affixes.outer_suffix.is_none();
        let trie = &dictionary.suffixes;
        let mut node = AffixNode::ROOT;
        let limit = usize::from(!dictionary.directives.full_strip);
        for length in (limit..=word.len()).rev() {
            if length < word.len() {
                let c = word[length];
                let Some(next) = trie.next(node, c) else {
                    break;
                };
                node = next;
                stem_hash = stem_hash.without_last(c);
            }
            if needs_permit && !trie.leads_to(node, SpecialFlag::CompoundPermit) {
                break;
            }
            let Some(group) = trie.group(node) else {
                continue;
            };
            if needs_permit && !group.special_flags.contains(SpecialFlag::CompoundPermit) {
                continue;
            }
            self.spend(group.strips.len())?;
            // Most groups lead to no word in the dictionary, which is cheaper to find
            // out than whether the affixes are possible.
            let hash_with = |strip| stem_hash.followed_by(strip);
            if search.known_only
                && !(may_have_second_stage && group.has_second_stage)
                && !group.strips.iter().any(|&strip| {
                    let hash = hash_with(dictionary.strip_text(strip));
                    dictionary.words.might_contain(hash)
                })
            {
                continue;
            }
            self.spend(group.affixes.len())?;
            let stem = &word[..length];
            let lookup = LastLookup::default();
            for &suffix in group.affixes {
                if Some(suffix) == affixes.outer_suffix {
                    continue;
                }
                let affix = dictionary.affix(suffix);
                let strip = dictionary.strip(affix);
                let stripped = StrippedWord {
                    word: Joined::with_hash(stem, strip, hash_with(strip)),
                    affix: suffix,
                    kind: AffixKind::Suffix,
                    lookup: &lookup,
                };
                if search.known_only
                    && !(may_have_second_stage && affix.has_second_stage)
                    && stripped.forms(dictionary).is_none()
                {
                    continue;
                }
                if self.accepts_affix(suffix, AffixKind::Suffix, stem, affixes, search.context)? {
                    self.apply_affix(&stripped, search, affixes, processor)?;
                }
            }
        }
        ControlFlow::Continue(())
    }

    /// Whether the affix can be removed so that the given stem remains, to which the
    /// strip text is added.
    fn accepts_affix(
        self,
        affix: AffixId,
        kind: AffixKind,
        stem: &[char],
        affixes: Affixes,
        context: WordContext,
    ) -> ControlFlow<SearchEnd, bool> {
        let affix_id = affix;
        let affix = self.dictionary.affix(affix);
        if !self.is_affix_compatible(affix_id, kind, affixes, context)
            || stem.is_empty() && self.dictionary.strip(affix).is_empty()
        {
            return ControlFlow::Continue(false);
        }
        match self.dictionary.condition(affix) {
            Some(condition) => unless_stopped(condition.accepts_stem(stem, self.time_limit)),
            None => ControlFlow::Continue(true),
        }
    }

    fn is_affix_compatible(
        self,
        affix: AffixId,
        kind: AffixKind,
        affixes: Affixes,
        context: WordContext,
    ) -> bool {
        let dictionary = self.dictionary;
        let affix = dictionary.affix(affix);
        let has_flag = |flag| affix.special_flags.contains(flag);
        let is_prefix = kind == AffixKind::Prefix;
        let previous_was_prefix = affixes.outer_suffix.is_none() && affixes.outer_prefix.is_some();
        if context.is_compound() {
            if !is_prefix && has_flag(SpecialFlag::CompoundForbid) {
                return false;
            }
            if !context.is_affix_allowed_without_special_permit(is_prefix)
                && !has_flag(SpecialFlag::CompoundPermit)
            {
                return false;
            }
            if context == WordContext::CompoundEnd
                && !is_prefix
                && !previous_was_prefix
                && has_flag(SpecialFlag::OnlyInCompound)
            {
                return false;
            }
        } else if has_flag(SpecialFlag::OnlyInCompound) {
            return false;
        }

        match (affixes.outer_prefix, affixes.outer_suffix) {
            (None, None) => true,
            _ if !affix.is_cross_product => false,
            // Cross-check the incoming continuation class (the flag of the previous
            // affix) against this affix's flags.
            (_, Some(suffix)) => dictionary.has_flag(affix.append, dictionary.affix(suffix).flag),
            (Some(_), None) => true,
        }
    }

    /// Continues with a word from which another affix was removed.
    fn apply_affix(
        self,
        stripped: &StrippedWord<'_, 'd>,
        search: Search<'_>,
        previous: Affixes,
        processor: &mut CandidateProcessor<'_, 'd>,
    ) -> ControlFlow<SearchEnd> {
        let dictionary = self.dictionary;
        let &StrippedWord {
            word, affix, kind, ..
        } = stripped;
        let mut affixes = previous;
        match kind {
            AffixKind::Prefix if affixes.outer_prefix.is_none() => {
                affixes.outer_prefix = Some(affix);
            }
            AffixKind::Prefix => affixes.inner_prefix = Some(affix),
            AffixKind::Suffix if affixes.outer_suffix.is_none() => {
                affixes.outer_suffix = Some(affix);
            }
            AffixKind::Suffix => affixes.inner_suffix = Some(affix),
        }
        if !self.needs_another_affix(affix, kind, previous) {
            processor(&StemCandidate { stripped, affixes })?;
        }
        if affixes.inner_suffix.is_some() {
            return ControlFlow::Continue(());
        }

        let count = usize::from(affixes.outer_suffix.is_some())
            + usize::from(affixes.outer_prefix.is_some())
            + usize::from(affixes.inner_prefix.is_some());
        let affix = dictionary.affix(affix);
        if !affix.is_cross_product || count > 2 {
            return ControlFlow::Continue(());
        }
        let is_prefix = kind == AffixKind::Prefix;
        let is_second_stage_suffix = !is_prefix && affix.has_second_stage;
        let do_prefix = if count == 1 {
            if is_prefix {
                // We took away the first prefix. With COMPLEXPREFIXES, combine it
                // with a second prefix and another suffix, otherwise only with a
                // suffix.
                affix.has_second_stage
            } else if is_second_stage_suffix {
                // We took away a suffix, so combine it with another suffix. With
                // COMPLEXPREFIXES, only one suffix is allowed.
                false
            } else {
                return ControlFlow::Continue(());
            }
        } else if is_prefix && dictionary.directives.complex_prefixes {
            // We took away the second prefix: go look for another suffix. Like Lucene,
            // this also tries more prefixes. If they do not make the word shorter,
            // Lucene never stops and reports a stack overflow. Here, the search ends
            // with the roots that were found so far.
            let mut tried = search.tried.borrow_mut();
            let is_new = tried.insert(RemainingWord {
                text: word.to_word().into_owned(),
                hash: word.hash(),
                affixes,
            });
            if !is_new {
                return ControlFlow::Continue(());
            }
            if tried.len() > MAX_REMAINING_WORDS {
                return ControlFlow::Break(SearchEnd::Settled);
            }
            true
        } else if is_second_stage_suffix {
            // We took away a prefix, then a suffix: go look for another suffix.
            false
        } else {
            return ControlFlow::Continue(());
        };
        self.remove_affixes(word, search, do_prefix, affixes, processor)
    }

    fn is_root_compatible(
        self,
        context: WordContext,
        last_affix: Option<AffixId>,
        flag_set: FlagSetId,
    ) -> bool {
        let dictionary = self.dictionary;
        let has_flag = |flag: Option<Flag>| {
            dictionary.has_flag(flag_set, flag)
                || dictionary.is_flag_appended_by_affix(last_affix, flag)
        };
        match context {
            WordContext::SimpleWord => {
                !dictionary.has_flag(flag_set, dictionary.directives.only_in_compound)
            }
            WordContext::CompoundRuleEnd => true,
            _ => {
                has_flag(context.required_flag(dictionary))
                    || has_flag(dictionary.directives.compound_flag)
            }
        }
    }

    fn needs_another_affix(self, affix: AffixId, kind: AffixKind, previous: Affixes) -> bool {
        let has_flag = |affix: Option<AffixId>, flag| {
            affix.is_some_and(|affix| self.dictionary.affix(affix).special_flags.contains(flag))
        };
        let prefix = previous.inner_prefix.or(previous.outer_prefix);
        // If circumfix was previously set by a prefix, we must check this suffix to
        // ensure it has it, and vice versa.
        if kind == AffixKind::Suffix
            && has_flag(prefix, SpecialFlag::Circumfix)
                != has_flag(Some(affix), SpecialFlag::Circumfix)
        {
            return true;
        }
        if has_flag(Some(affix), SpecialFlag::NeedAffix) {
            let previous_affix = previous.outer_suffix.or(prefix);
            return kind == AffixKind::Prefix
                || previous_affix.is_none()
                || has_flag(previous_affix, SpecialFlag::NeedAffix);
        }
        false
    }
}

/// Special prefix handling for Catalan, French, and Italian, where prefixes are
/// separated by an apostrophe (SANT'ELIA -> Sant'+Elia).
fn capitalize_after_apostrophe(word: &[char]) -> Option<Vec<char>> {
    (1..word.len().saturating_sub(1))
        .filter(|&index| word[index] == '\'')
        .find_map(|index| {
            let next = word[index + 1];
            let upper = to_upper(next);
            (upper != next).then(|| {
                let mut copy = word.to_vec();
                copy[index + 1] = to_upper(upper);
                copy
            })
        })
}

/// Tries to replace "ss" by "ß" in all combinations.
fn vary_sharp_s<B>(word: &[char], processor: &mut VariantProcessor<'_, B>) -> ControlFlow<B> {
    for variant in replace_ss(word, 0).unwrap_or_default() {
        if variant != word {
            processor(&variant, None)?;
        }
    }
    ControlFlow::Continue(())
}

fn replace_ss(word: &[char], depth: usize) -> Option<Vec<Vec<char>>> {
    if depth > 5 {
        // Cut off too large enumerations.
        return Some(vec![word.to_vec()]);
    }
    let ss = word.windows(2).position(|pair| pair == ['s', 's'])?;
    let (prefix, tail) = (&word[..ss], &word[ss + 2..]);
    let tails = replace_ss(tail, depth + 1).unwrap_or_else(|| vec![tail.to_vec()]);
    Some(
        tails
            .iter()
            .flat_map(|tail| {
                [
                    [prefix, &['s', 's'], tail].concat(),
                    [prefix, &['ß'], tail].concat(),
                ]
            })
            .collect(),
    )
}
