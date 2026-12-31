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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/Hunspell.java and
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/Root.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Spell checking of words.

use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;

use rustc_hash::FxHashMap;

use crate::char_set::CharSet;
use crate::chars::{ShortWord, is_upper};
use crate::check_compound_pattern::CheckCompoundPattern;
use crate::compound_rule::{CompoundRule, PartFlags};
use crate::dictionary::Dictionary;
use crate::flag_enumerator::FlagSetId;
use crate::flags::HIDDEN_FLAG;
use crate::root_filter::Place;
use crate::stemmer::{Affixes, FoundRoot, SearchEnd, Stemmer, unless_stopped};
use crate::timeout::{self, Checked, TimeLimit};
use crate::word_beginnings::CompoundStarts;
use crate::word_case::WordCase;
use crate::word_context::WordContext;
use crate::word_storage::Forms;

/// Longer compounds are not searched with `COMPOUNDRULE`.
const MAX_COMPOUND_RULE_PARTS: usize = 100;

/// Compounds with more parts and words with more nested breaks are not accepted.
/// Java reports a stack overflow for absurdly long words, but Rust would abort.
const MAX_DEPTH: usize = 256;

/// The dictionary entry a word or a part of it was found with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Root {
    pub(crate) word: Vec<char>,
    pub(crate) flag_set: FlagSetId,
    pub(crate) affixes: Affixes,
}

impl From<&FoundRoot<'_>> for Root {
    fn from(root: &FoundRoot<'_>) -> Self {
        Self {
            word: root.stem.to_vec(),
            flag_set: root.flag_set,
            affixes: root.affixes,
        }
    }
}

/// A spell checker based on a Hunspell dictionary.
///
/// It can be used in place of Hunspell for many languages. Not everything is
/// supported, for example:
///
/// - Hungarian, as it does not only rely on dictionaries, but has some logic
///   directly in Hunspell's source code
/// - languages with characters outside of the Basic Multilingual Plane
/// - the `PHONE` directive for suggestions
pub(crate) struct Hunspell<'d> {
    pub(crate) dictionary: &'d Dictionary,
    pub(crate) stemmer: Stemmer<'d>,
    pub(crate) time_limit: Option<&'d TimeLimit>,
    suggesting: bool,
    compound_starts: Option<&'d CompoundStarts>,
    compound_cache: Option<CompoundCache>,
    /// The number of word breaks that are being tried.
    break_depth: Cell<usize>,
    /// How the parts of an accepted word were found, if that is of interest.
    findings: Option<RefCell<Vec<Finding>>>,
}

/// An accepted word, or an accepted part of a word that was split at a word break.
#[derive(Clone, Debug)]
pub(crate) enum Finding {
    Number(Vec<char>),
    /// The parts of the word. There are several if it is a compound.
    Word(Vec<FoundPart>),
}

#[derive(Clone, Debug)]
pub(crate) struct FoundPart {
    /// The case variant that was found.
    pub(crate) text: Vec<char>,
    pub(crate) root: Root,
}

/// Caches the expensive searches for the first, middle and last parts of compounds. The
/// suggestion algorithm issues many of them, often with the same text.
type CompoundCache = [RefCell<Parts>; 3];

#[derive(Default)]
struct Parts {
    // Most parts miss. Keep the table compact and allocate only for hits.
    short: FxHashMap<ShortWord, Option<Box<Root>>>,
    other: FxHashMap<Vec<char>, Option<Root>>,
}

/// The parts found so far in a word with COMPOUNDFLAG/BEGIN/MIDDLE/END compounding.
struct CompoundPart<'p> {
    previous: Option<&'p CompoundPart<'p>>,
    index: usize,
    /// The whole text, which starts before `start` for later parts.
    text: &'p [char],
    start: usize,
    length: usize,
    root: Root,
    enabling_pattern: Option<&'p CheckCompoundPattern>,
}

impl CompoundPart<'_> {
    /// The finding for a compound that ends with the given part after this one.
    fn finding(&self, last: Root, last_text: &[char]) -> Finding {
        let mut parts = vec![FoundPart {
            text: last_text.to_vec(),
            root: last,
        }];
        let mut part = Some(self);
        while let Some(current) = part {
            parts.push(FoundPart {
                text: current.text[current.start..][..current.length].to_vec(),
                root: current.root.clone(),
            });
            part = current.previous;
        }
        parts.reverse();
        Finding::Word(parts)
    }
}

/// Reads something from the root of a part in the cache, or searches the root and adds it.
fn cached<T>(
    cache: &RefCell<Parts>,
    word: &[char],
    search: impl FnOnce() -> Checked<Option<Root>>,
    read: impl FnOnce(&Root) -> T,
) -> Checked<Option<T>> {
    if let Some(key) = ShortWord::new(word) {
        if let Some(root) = cache.borrow().short.get(&key) {
            return Ok(root.as_deref().map(read));
        }
        let root = search()?;
        let result = root.as_ref().map(read);
        cache.borrow_mut().short.insert(key, root.map(Box::new));
        return Ok(result);
    }
    if let Some(root) = cache.borrow().other.get(word) {
        return Ok(root.as_ref().map(read));
    }
    let root = search()?;
    let result = root.as_ref().map(read);
    cache.borrow_mut().other.insert(word.to_vec(), root);
    Ok(result)
}

impl<'d> Hunspell<'d> {
    /// The least amount of work for looking up a word, see [`TimeLimit::spend`].
    pub(crate) const LOOKUP_WORK: usize = 200;

    pub(crate) fn new(dictionary: &'d Dictionary) -> Self {
        Self {
            dictionary,
            stemmer: Stemmer::new(dictionary),
            time_limit: None,
            suggesting: false,
            compound_starts: None,
            compound_cache: None,
            break_depth: Cell::new(0),
            findings: None,
        }
    }

    pub(crate) fn for_batch(
        dictionary: &'d Dictionary,
        compound_starts: Option<&'d CompoundStarts>,
    ) -> Self {
        Self {
            compound_starts,
            compound_cache: Some(CompoundCache::default()),
            ..Self::new(dictionary)
        }
    }

    /// Remembers how it finds the words.
    pub(crate) fn recording(self) -> Self {
        Self {
            findings: Some(RefCell::default()),
            ..self
        }
    }

    /// How it has found the words since the list was last cleared.
    pub(crate) fn findings_mut(&mut self) -> &mut Vec<Finding> {
        self.findings.get_or_insert_default().get_mut()
    }

    fn record(&self, finding: impl FnOnce() -> Finding) {
        if let Some(findings) = &self.findings {
            findings.borrow_mut().push(finding());
        }
    }

    /// A spell checker that only accepts words that may be suggested.
    pub(crate) fn for_suggestions(
        dictionary: &'d Dictionary,
        time_limit: &'d TimeLimit,
        compound_starts: Option<&'d CompoundStarts>,
    ) -> Self {
        Self {
            dictionary,
            stemmer: Stemmer::new(dictionary).with_time_limit(time_limit),
            time_limit: Some(time_limit),
            suggesting: true,
            compound_starts,
            compound_cache: Some(CompoundCache::default()),
            break_depth: Cell::new(0),
            findings: None,
        }
    }

    /// Notes that some work will be done, see [`TimeLimit::spend`].
    pub(crate) fn spend(&self, work: usize) -> Checked<()> {
        timeout::spend(self.time_limit, work)
    }

    /// Whether the word's spelling is considered correct.
    pub(crate) fn spell(&self, word: &[char]) -> Checked<bool> {
        self.spend(Self::LOOKUP_WORK)?;
        if word.is_empty() {
            return Ok(true);
        }
        let cleaned;
        let word = if self.dictionary.needs_input_cleaning(word) {
            let Some(converted) = self.dictionary.clean_input(word) else {
                return Ok(false);
            };
            cleaned = converted;
            &cleaned
        } else {
            word
        };
        if word.ends_with(&['.']) {
            return self.spell_with_trailing_dots(word);
        }
        self.spell_clean(word)
    }

    /// Whether the word is correct because it is a dictionary entry without a flag that
    /// restricts it. This is faster than [`Self::spell`], but there can be other reasons
    /// why the word is correct.
    pub(crate) fn is_plain_entry(&self, word: &[char]) -> bool {
        let dictionary = self.dictionary;
        let directives = &dictionary.directives;
        let restrictions = [
            Some(HIDDEN_FLAG),
            directives.need_affix,
            directives.only_in_compound,
            directives.forbidden_word,
        ];
        !dictionary.needs_input_cleaning(word)
            && !word.ends_with(&['.'])
            && dictionary
                .lookup_word(word)
                .and_then(|forms| forms.iter().next())
                .is_some_and(|form| {
                    let is_restricted = |flag| dictionary.has_flag(form.flag_set, flag);
                    !restrictions.into_iter().any(is_restricted)
                })
    }

    fn spell_clean(&self, word: &[char]) -> Checked<bool> {
        if is_number(word) {
            if !word.is_empty() {
                self.record(|| Finding::Number(word.to_vec()));
            }
            return Ok(true);
        }
        if let Some(is_accepted) = self.accept_simple_word(word, None)? {
            return Ok(is_accepted);
        }
        if self.check_compounds(word, None)? {
            return Ok(true);
        }
        let word_case = self.stemmer.case_of(word);
        if matches!(word_case, WordCase::Upper | WordCase::Title) {
            let found = self
                .stemmer
                .vary_case(word, word_case, &mut |variant, original_case| match self
                    .check_word_in_case(variant, original_case)
                {
                    Ok(false) => ControlFlow::Continue(()),
                    result => ControlFlow::Break(result),
                });
            if let ControlFlow::Break(result) = found {
                return result;
            }
        }
        if !self.dictionary.directives.breaks.is_empty()
            && !self.has_too_many_break_occurrences(word)?
        {
            let depth = self.break_depth.get();
            if depth >= MAX_DEPTH {
                return Ok(false);
            }
            self.break_depth.set(depth + 1);
            let result = self.try_breaks(word);
            self.break_depth.set(depth);
            return result;
        }
        Ok(false)
    }

    fn spell_with_trailing_dots(&self, word: &[char]) -> Checked<bool> {
        let length = word
            .iter()
            .rposition(|&c| c != '.')
            .map_or(0, |last| last + 1);
        Ok(self.spell_clean(&word[..length])? || self.spell_clean(&word[..=length])?)
    }

    /// Whether the word is correct exactly as it is, without other case variants.
    pub(crate) fn check_word(&self, word: &[char]) -> Checked<bool> {
        self.check_word_in_case(word, None)
    }

    fn check_word_in_case(&self, word: &[char], original_case: Option<WordCase>) -> Checked<bool> {
        match self.accept_simple_word(word, original_case)? {
            Some(is_accepted) => Ok(is_accepted),
            None => self.check_compounds(word, original_case),
        }
    }

    /// Like [`Self::check_simple_word`], but also notes how an accepted word was found.
    fn accept_simple_word(
        &self,
        word: &[char],
        original_case: Option<WordCase>,
    ) -> Checked<Option<bool>> {
        // Only a finding needs its own copy of the root.
        if self.findings.is_none() {
            return self.check_simple_word(word, original_case);
        }
        let root = self.find_stem(word, original_case, WordContext::SimpleWord)?;
        Ok(root.map(|root| {
            let is_accepted = !self.is_forbidden(&root);
            if is_accepted {
                self.record(|| {
                    let text = word.to_vec();
                    Finding::Word(vec![FoundPart { text, root }])
                });
            }
            is_accepted
        }))
    }

    /// Whether the word is correct without being a compound, or `None` if it was not
    /// found.
    pub(crate) fn check_simple_word(
        &self,
        word: &[char],
        original_case: Option<WordCase>,
    ) -> Checked<Option<bool>> {
        let forbidden = self.dictionary.directives.forbidden_word;
        self.find_root(word, original_case, WordContext::SimpleWord, |root| {
            !self.dictionary.has_flag(root.flag_set, forbidden)
        })
    }

    /// Whether the word is a form of a dictionary entry that the function accepts, or `None`
    /// if there can be other reasons why it is correct.
    pub(crate) fn is_form(
        &self,
        word: &[char],
        mut accepts: impl FnMut(&[char]) -> bool,
    ) -> Option<bool> {
        let dictionary = self.dictionary;
        if dictionary.needs_input_cleaning(word) || word.ends_with(&['.']) || is_number(word) {
            return None;
        }
        let forbidden = dictionary.directives.forbidden_word;
        self.search_root(word, None, WordContext::SimpleWord, |root| {
            !root.affixes.is_empty()
                && !dictionary.has_flag(root.flag_set, forbidden)
                && accepts(root.stem)
        })
        .unwrap_or_default()
    }

    fn is_forbidden(&self, root: &Root) -> bool {
        self.dictionary
            .has_flag(root.flag_set, self.dictionary.directives.forbidden_word)
    }

    /// The forbidden dictionary entry that a word is derived from, if there is one.
    pub(crate) fn find_forbidden(&self, word: &[char]) -> Option<Vec<char>> {
        let find = |variant: &[char], original_case| {
            self.find_stem(variant, original_case, WordContext::SimpleWord)
                .ok()
                .flatten()
                .filter(|root| self.is_forbidden(root))
                .map(|root| root.word)
        };
        find(word, None).or_else(|| {
            let word_case = self.stemmer.case_of(word);
            if !matches!(word_case, WordCase::Upper | WordCase::Title) {
                return None;
            }
            let found = self
                .stemmer
                .vary_case(word, word_case, &mut |variant, original_case| match find(
                    variant,
                    original_case,
                ) {
                    Some(stem) => ControlFlow::Break(stem),
                    None => ControlFlow::Continue(()),
                });
            match found {
                ControlFlow::Break(stem) => Some(stem),
                ControlFlow::Continue(()) => None,
            }
        })
    }

    pub(crate) fn check_compounds(
        &self,
        word: &[char],
        original_case: Option<WordCase>,
    ) -> Checked<bool> {
        if self.might_follow_compound_rule(word)
            && self.check_compound_rules(word, &mut Vec::new())?
        {
            return Ok(true);
        }
        if self.dictionary.directives.have_compound_flags() {
            if self
                .compound_starts
                .is_some_and(|filter| !filter.might_start(self.dictionary, word))
            {
                return Ok(false);
            }
            return self.check_compound_parts(word, 0, original_case, None);
        }
        Ok(false)
    }

    /// Whether the word can be a compound according to `COMPOUNDRULE`.
    pub(crate) fn might_follow_compound_rule(&self, word: &[char]) -> bool {
        self.dictionary.directives.compound_rules.is_some()
            && self
                .compound_starts
                .is_none_or(|filter| filter.might_start_rule(word))
    }

    /// After ruling out a single word, try every reachable compound boundary.
    /// Each completed part needs a stem in its actual position. The unfinished
    /// last part only needs a possible beginning. Leave restrictions on pairs
    /// and the number of parts to the full check.
    pub(crate) fn might_start_compound(
        &self,
        text: &[char],
        beginnings: &crate::word_beginnings::WordBeginnings,
    ) -> Checked<bool> {
        let directives = &self.dictionary.directives;
        if !directives.have_compound_flags() || text.len() <= directives.compound_min {
            return Ok(false);
        }
        if self
            .compound_starts
            .is_some_and(|filter| !filter.might_start(self.dictionary, text))
        {
            return Ok(false);
        }
        let mut ends = vec![0];
        for end in directives.compound_min..text.len() {
            if self.can_end_part(text, end, &ends)? {
                ends.push(end);
                if beginnings.might_start_with(self.dictionary, &text[end..], self.time_limit)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Whether another part can end here if one can begin at each of the positions.
    pub(crate) fn can_end_part(
        &self,
        word: &[char],
        end: usize,
        starts: &[usize],
    ) -> Checked<bool> {
        for &start in starts {
            if start + self.dictionary.directives.compound_min > end {
                break;
            }
            let context = if start == 0 {
                WordContext::CompoundBegin
            } else {
                WordContext::CompoundMiddle
            };
            if self.find_stem(&word[start..end], None, context)?.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(crate) fn find_stem(
        &self,
        word: &[char],
        original_case: Option<WordCase>,
        context: WordContext,
    ) -> Checked<Option<Root>> {
        if original_case.is_none()
            && let Some(cache) = self.compound_cache_for(context)
        {
            let search = || self.find_root(word, None, context, |root| Root::from(root));
            return cached(cache, word, search, Root::clone);
        }
        self.find_root(word, original_case, context, |root| Root::from(root))
    }

    /// Whether a part of a compound that [might have a root](Place::might_have_root) really
    /// has one.
    pub(crate) fn is_part(&self, word: &[char], context: WordContext) -> Checked<bool> {
        let search = || self.search_stem(word, None, context);
        Ok(match self.compound_cache_for(context) {
            Some(cache) => cached(cache, word, search, |_| ())?.is_some(),
            None => search()?.is_some(),
        })
    }

    fn compound_cache_for(&self, context: WordContext) -> Option<&RefCell<Parts>> {
        let index = match context {
            WordContext::CompoundBegin => 0,
            WordContext::CompoundMiddle => 1,
            WordContext::CompoundEnd => 2,
            WordContext::SimpleWord | WordContext::CompoundRuleEnd => return None,
        };
        self.compound_cache.as_ref().map(|caches| &caches[index])
    }

    /// Reads the root that [`Self::find_stem`] finds, without the cache for compounds.
    fn find_root<T>(
        &self,
        word: &[char],
        original_case: Option<WordCase>,
        context: WordContext,
        read: impl FnMut(&FoundRoot<'_>) -> T,
    ) -> Checked<Option<T>> {
        self.spend(Self::LOOKUP_WORK)?;
        // Almost all words are misses when many candidates are checked.
        if self.compound_cache.is_some() && !self.place(context).might_have_root(word) {
            return Ok(None);
        }
        self.search_root(word, original_case, context, read)
    }

    /// What can be at this place of a word.
    pub(crate) fn place(&self, context: WordContext) -> Place<'d> {
        let parts = self.compound_starts.and_then(CompoundStarts::roots);
        Place::new(self.dictionary, parts, context)
    }

    pub(crate) fn search_stem(
        &self,
        word: &[char],
        original_case: Option<WordCase>,
        context: WordContext,
    ) -> Checked<Option<Root>> {
        self.search_root(word, original_case, context, |root| Root::from(root))
    }

    /// Reads the root that [`Self::search_stem`] finds.
    fn search_root<T>(
        &self,
        word: &[char],
        original_case: Option<WordCase>,
        context: WordContext,
        mut read: impl FnMut(&FoundRoot<'_>) -> T,
    ) -> Checked<Option<T>> {
        let original_case = match context {
            WordContext::CompoundMiddle | WordContext::CompoundEnd => None,
            _ => original_case,
        };
        let mut result = None;
        self.stemmer.find_roots(word, context, &mut |root| {
            if !self.accepts_case(original_case, root.flag_set, root.stem) {
                return if self.dictionary.has_flag(root.flag_set, HIDDEN_FLAG) {
                    ControlFlow::Continue(())
                } else {
                    ControlFlow::Break(SearchEnd::Settled)
                };
            }
            if self.accepts_stem(root.flag_set) {
                result = Some(read(root));
            }
            ControlFlow::Break(SearchEnd::Settled)
        })?;
        Ok(result)
    }

    fn accepts_case(
        &self,
        original_case: Option<WordCase>,
        flag_set: FlagSetId,
        root: &[char],
    ) -> bool {
        let dictionary = self.dictionary;
        let Some(original_case) = original_case else {
            return !dictionary.has_flag(flag_set, HIDDEN_FLAG);
        };
        !dictionary.has_flag(flag_set, dictionary.directives.keep_case)
            || dictionary.directives.check_sharp_s
                && original_case == WordCase::Title
                && root.contains(&'ß')
    }

    fn accepts_stem(&self, flag_set: FlagSetId) -> bool {
        !self.suggesting
            || !self
                .dictionary
                .has_flag(flag_set, self.dictionary.directives.no_suggest)
                && !self
                    .dictionary
                    .has_flag(flag_set, self.dictionary.directives.sub_standard)
    }

    /// Splits `text` from `start` on into compound parts that follow `previous`.
    fn check_compound_parts(
        &self,
        text: &[char],
        start: usize,
        original_case: Option<WordCase>,
        previous: Option<&CompoundPart<'_>>,
    ) -> Checked<bool> {
        let dictionary = self.dictionary;
        if previous.is_some_and(|part| {
            part.index + 2 > dictionary.directives.compound_max || part.index > MAX_DEPTH
        }) {
            return Ok(false);
        }
        let context = match previous {
            None => WordContext::CompoundBegin,
            Some(_) => WordContext::CompoundMiddle,
        };
        let word = &text[start..];
        let limit = (word.len() + 1).saturating_sub(dictionary.directives.compound_min);
        for length in dictionary.directives.compound_min..limit {
            if self.may_break_into_compounds(text, start, start + length) {
                let mut root = self.find_stem(&word[..length], original_case, context)?;
                if root.is_none()
                    && dictionary.directives.simplified_triple
                    && word[length - 1] == word[length]
                {
                    root = self.find_stem(&word[..=length], original_case, context)?;
                }
                if let Some(root) = root
                    && !self.is_forbidden(&root)
                    && (match previous {
                        None => true,
                        Some(part) => self.may_compound(part, &root, length, original_case)?,
                    })
                {
                    let part = CompoundPart {
                        previous,
                        index: previous.map_or(1, |part| part.index + 1),
                        text,
                        start,
                        length,
                        root,
                        enabling_pattern: None,
                    };
                    if self.check_compounds_after(original_case, &part)? {
                        return Ok(true);
                    }
                }
            }
            if self.check_compound_pattern_replacements(
                text,
                start,
                length,
                original_case,
                previous,
            )? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn check_compound_pattern_replacements(
        &self,
        text: &[char],
        start: usize,
        length: usize,
        original_case: Option<WordCase>,
        previous: Option<&CompoundPart<'_>>,
    ) -> Checked<bool> {
        let context = match previous {
            None => WordContext::CompoundBegin,
            Some(_) => WordContext::CompoundMiddle,
        };
        let starts = &self.dictionary.compound_replacement_starts;
        if !starts.contains(&text[start + length]) {
            return Ok(false);
        }
        let patterns = &self.dictionary.directives.check_compound_patterns;
        self.spend(patterns.len())?;
        for pattern in patterns {
            let Some(expanded) = pattern.expand_replacement(text, &text[start..], length) else {
                continue;
            };
            // Lucene counts from the beginning of the whole word here, even for later
            // parts.
            let length = length + pattern.end_length();
            let Some(root) = self.find_stem(&expanded[..length], original_case, context)? else {
                continue;
            };
            let part = CompoundPart {
                previous,
                index: previous.map_or(1, |part| part.index + 1),
                text: &expanded,
                start: 0,
                length,
                root,
                enabling_pattern: Some(pattern),
            };
            if self.check_compounds_after(original_case, &part)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn check_compounds_after(
        &self,
        original_case: Option<WordCase>,
        previous: &CompoundPart<'_>,
    ) -> Checked<bool> {
        let text = previous.text;
        let start = previous.start + previous.length;
        let rest = &text[start..];
        let last = self.find_stem(rest, original_case, WordContext::CompoundEnd)?;
        if let Some(last) = last
            && !self.is_forbidden(&last)
            && !(self.dictionary.directives.check_compound_dup
                && is_same_root(&previous.root, &last))
            && !self.has_force_upper_case_problem(&last, original_case, text)
            && self.may_compound(previous, &last, rest.len(), original_case)?
        {
            self.record(|| previous.finding(last, rest));
            return Ok(true);
        }
        self.check_compound_parts(text, start, original_case, Some(previous))
    }

    fn has_force_upper_case_problem(
        &self,
        root: &Root,
        original_case: Option<WordCase>,
        text: &[char],
    ) -> bool {
        match original_case {
            Some(WordCase::Title | WordCase::Upper) => return false,
            None if text.first().is_some_and(|&c| is_upper(c)) => return false,
            _ => {}
        }
        self.dictionary
            .has_flag(root.flag_set, self.dictionary.directives.force_upper_case)
    }

    /// Whether `next` can follow the given part.
    fn may_compound(
        &self,
        part: &CompoundPart<'_>,
        next: &Root,
        next_length: usize,
        original_case: Option<WordCase>,
    ) -> Checked<bool> {
        let dictionary = self.dictionary;
        self.spend(dictionary.directives.check_compound_patterns.len())?;
        let tail = &part.text[part.start..];
        let prohibits = |pattern: &CheckCompoundPattern| {
            pattern.prohibits_compounding(dictionary, tail, part.length, &part.root, next)
        };
        let patterns_ok = match part.enabling_pattern {
            Some(pattern) => prohibits(pattern),
            None => !dictionary
                .directives
                .check_compound_patterns
                .iter()
                .any(prohibits),
        };
        if !patterns_ok {
            return Ok(false);
        }
        let pair = &tail[..part.length + next_length];
        if dictionary.directives.check_compound_rep
            && self.is_misspelled_simple_word(pair, original_case)?
        {
            return Ok(false);
        }
        let (first, second) = pair.split_at(part.length);
        let space_separated = [first, &[' '], second].concat();
        Ok(self.check_simple_word(&space_separated, None)? != Some(true))
    }

    fn is_misspelled_simple_word(
        &self,
        word: &[char],
        original_case: Option<WordCase>,
    ) -> Checked<bool> {
        let chars = CharSet::of(word.iter().copied());
        self.spend(self.dictionary.directives.rep_table.len())?;
        for entry in &self.dictionary.directives.rep_table {
            if !entry.is_middle() || !entry.might_match(chars) {
                continue;
            }
            self.spend(word.len())?;
            for suggestion in entry.substitute(word) {
                let context = WordContext::SimpleWord;
                if self
                    .find_stem(&suggestion, original_case, context)?
                    .is_some()
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn may_break_into_compounds(&self, text: &[char], start: usize, position: usize) -> bool {
        let (before, after) = (text[position - 1], text[position]);
        if self.dictionary.directives.check_compound_case
            && (is_upper(before) || is_upper(after))
            && before != '-'
            && after != '-'
        {
            return false;
        }
        if self.dictionary.directives.check_compound_triple && before == after {
            // Lucene compares a position in the whole text with the length of the
            // rest here.
            let length = text.len() - start;
            if position > start + 1 && text[position - 2] == before
                || position + 1 < length && text[position + 1] == after
            {
                return false;
            }
        }
        true
    }

    fn check_compound_rules<'w>(
        &'w self,
        word: &[char],
        parts: &mut Vec<PartFlags<'w>>,
    ) -> Checked<bool> {
        if parts.len() >= MAX_COMPOUND_RULE_PARTS {
            return Ok(false);
        }
        self.spend(Self::LOOKUP_WORK)?;
        let compound_min = self.dictionary.directives.compound_min;
        let limit = (word.len() + 1).saturating_sub(compound_min);
        for length in compound_min..limit {
            let (first, rest) = word.split_at(length);
            let Some(forms) = self.dictionary.lookup_word(first) else {
                continue;
            };
            parts.push(PartFlags::Forms(forms));
            self.spend_for_compound_rules(parts)?;
            if self.may_have_compound_rule(parts)
                && (self.check_last_compound_part(rest, parts)?
                    || self.check_compound_rules(rest, parts)?)
            {
                self.prepend_to_finding(first, forms);
                return Ok(true);
            }
            parts.pop();
        }
        Ok(false)
    }

    /// Adds a part to the finding for the parts that follow it.
    fn prepend_to_finding(&self, part: &[char], forms: Forms<'_>) {
        let Some(findings) = &self.findings else {
            return;
        };
        if let Some(Finding::Word(parts)) = findings.borrow_mut().last_mut() {
            let root = Root {
                word: part.to_vec(),
                flag_set: forms
                    .iter()
                    .next()
                    .map_or(FlagSetId::EMPTY, |form| form.flag_set),
                affixes: Affixes::default(),
            };
            parts.insert(
                0,
                FoundPart {
                    text: part.to_vec(),
                    root,
                },
            );
        }
    }

    /// Notes that all rules will be compared with the parts.
    fn spend_for_compound_rules(&self, parts: &[PartFlags<'_>]) -> Checked<()> {
        if self.time_limit.is_none() {
            return Ok(());
        }
        let rules = self.dictionary.directives.compound_rules.iter().flatten();
        let flag_sets = parts.iter().map(PartFlags::len).sum::<usize>();
        self.spend(flag_sets * rules.map(CompoundRule::len).sum::<usize>())
    }

    fn may_have_compound_rule(&self, parts: &[PartFlags<'_>]) -> bool {
        self.dictionary
            .directives
            .compound_rules
            .iter()
            .flatten()
            .any(|rule| rule.may_match(self.dictionary, parts))
    }

    fn check_last_compound_part<'w>(
        &'w self,
        word: &[char],
        parts: &mut Vec<PartFlags<'w>>,
    ) -> Checked<bool> {
        let last = parts.len();
        parts.push(PartFlags::Entry(FlagSetId::EMPTY));
        let mut found = false;
        self.stemmer
            .find_roots(word, WordContext::CompoundRuleEnd, &mut |root| {
                parts[last] = PartFlags::Entry(root.flag_set);
                unless_stopped(self.spend_for_compound_rules(parts))?;
                found = self
                    .dictionary
                    .directives
                    .compound_rules
                    .iter()
                    .flatten()
                    .any(|rule| rule.fully_matches(self.dictionary, parts));
                if found {
                    self.record(|| {
                        let part = FoundPart {
                            text: word.to_vec(),
                            root: Root::from(root),
                        };
                        Finding::Word(vec![part])
                    });
                    ControlFlow::Break(SearchEnd::Settled)
                } else {
                    ControlFlow::Continue(())
                }
            })?;
        parts.pop();
        Ok(found)
    }

    fn try_breaks(&self, word: &[char]) -> Checked<bool> {
        let breaks = &self.dictionary.directives.breaks;
        self.spend(breaks.len())?;
        for text in &breaks.starting {
            if word.len() > text.len()
                && word.starts_with(text)
                && self.spell(&word[text.len()..])?
            {
                return Ok(true);
            }
        }
        for text in &breaks.ending {
            if word.len() > text.len()
                && word.ends_with(text)
                && self.spell(&word[..word.len() - text.len()])?
            {
                return Ok(true);
            }
        }
        for text in &breaks.middle {
            let Some(position) = find(word, text, 0) else {
                continue;
            };
            if self.can_be_broken_at(word, text, position)? {
                return Ok(true);
            }
            // Try to break at the second occurrence to recognize dictionary words with
            // a word break.
            if position > 0
                && let Some(second) = find(word, text, position + 1)
                && self.can_be_broken_at(word, text, second)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn has_too_many_break_occurrences(&self, word: &[char]) -> Checked<bool> {
        let mut occurrences = 0;
        let breaks = &self.dictionary.directives.breaks.middle;
        self.spend(breaks.len())?;
        for text in breaks {
            let mut position = 0;
            while let Some(found) = find(word, text, position) {
                occurrences += 1;
                if occurrences >= 10 {
                    return Ok(true);
                }
                position = found + text.len();
            }
        }
        Ok(false)
    }

    fn can_be_broken_at(&self, word: &[char], text: &[char], position: usize) -> Checked<bool> {
        let previous_findings = self
            .findings
            .as_ref()
            .map_or(0, |findings| findings.borrow().len());
        let can_be_broken = self.are_both_correct(word, text, position)?;
        if !can_be_broken && let Some(findings) = &self.findings {
            findings.borrow_mut().truncate(previous_findings);
        }
        Ok(can_be_broken)
    }

    fn are_both_correct(&self, word: &[char], text: &[char], position: usize) -> Checked<bool> {
        Ok(position > 0
            && position + text.len() < word.len()
            && self.spell(&word[..position])?
            && self.spell(&word[position + text.len()..])?)
    }
}

fn is_same_root(a: &Root, b: &Root) -> bool {
    a.flag_set == b.flag_set && a.word == b.word
}

/// The first occurrence of `text` in `word` from `start` on.
pub(crate) fn find(word: &[char], text: &[char], start: usize) -> Option<usize> {
    let rest = word.get(start..);
    let position = match text {
        [] => return Some(start.min(word.len())),
        // Most word breaks are a single character.
        [c] => rest?.iter().position(|other| other == c),
        _ => rest?.windows(text.len()).position(|window| window == text),
    };
    position.map(|position| start + position)
}

/// Whether the word consists of nothing but digits with single separators between them.
fn is_number(word: &[char]) -> bool {
    let mut position = 0;
    while let Some(c) = word.get(position) {
        match c {
            '0'..='9' => position += 1,
            '.' | ',' | '-'
                if position > 0 && word.get(position + 1).is_some_and(char::is_ascii_digit) =>
            {
                position += 2;
            }
            _ => return false,
        }
    }
    true
}
