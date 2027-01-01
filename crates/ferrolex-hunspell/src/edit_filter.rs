//! Quick rejection of edits that cannot lead to a correct word.

use std::ops::Range;

use crate::dictionary::Dictionary;
use crate::hunspell::Hunspell;
use crate::root_filter::RootsAround;
use crate::suggester::SuggesterCache;
use crate::timeout::Checked;
use crate::word_beginnings::NextChars;
use crate::word_context::WordContext;
use crate::word_endings::WordEndings;

/// Knows what can stand between the parts of a word that an edit leaves alone, so that
/// they do not have to be read again for each edit. It never rejects a correct word.
///
/// Lucene has nothing like it and checks every candidate.
pub(crate) struct EditFilter<'w> {
    speller: &'w Hunspell<'w>,
    next_chars: Option<NextChars<'w>>,
    parts: Option<Parts<'w>>,
    /// Where the longest possible ending of the word begins. No correct word ends
    /// with more of it, so edits must reach that position.
    pub(crate) tail: usize,
}

/// Where the unchanged text around an edit can be divided, because complete compound
/// parts reach from there to the beginning or to the end of the word.
struct Parts<'w> {
    /// The positions after complete parts, and the beginning of the word.
    before: Vec<usize>,
    /// How much of the word complete parts at its end have, and zero for the end.
    after: Vec<usize>,
    /// The texts that begin and end at these positions.
    roots: RootsAround<'w>,
}

impl<'w> EditFilter<'w> {
    pub(crate) fn new(
        speller: &'w Hunspell<'w>,
        cache: Option<&'w SuggesterCache>,
        word: &'w [char],
    ) -> Checked<Self> {
        let mut result = Self {
            speller,
            next_chars: None,
            parts: None,
            tail: 0,
        };
        let Some(cache) = cache else {
            return Ok(result);
        };
        let dictionary = speller.dictionary;
        let before = part_ends(speller, word)?;
        let beginnings = cache.beginnings(dictionary);
        if let Some(beginnings) = beginnings {
            let time_limit = speller.time_limit;
            let next_chars = NextChars::new(dictionary, beginnings, time_limit, word, &before)?;
            result.next_chars = Some(next_chars);
        }
        if let Some(endings) = cache.endings() {
            let (tail, starts) = longest_ending(speller, word, endings)?;
            let after = starts.into_iter().map(|start| word.len() - start);
            let after: Vec<usize> = std::iter::once(0).chain(after).collect();
            speller.spend(word.len() * (before.len() + after.len()))?;
            result.tail = tail;
            result.parts = Some(Parts {
                roots: RootsAround::new(dictionary, beginnings, word, &before, &after),
                before,
                after,
            });
        }
        Ok(result)
    }

    /// Whether a correct word can start with the first characters of the word, followed
    /// by the given one.
    pub(crate) fn might_follow(&self, position: usize, c: char) -> Checked<bool> {
        match &self.next_chars {
            Some(next_chars) => next_chars.might_follow(position, c),
            None => Ok(true),
        }
    }

    /// Whether the candidate, which only differs from the word in the changed characters,
    /// can be correct. This also checks what can follow the text before them.
    pub(crate) fn might_accept_edit(
        &self,
        candidate: &[char],
        changed: Range<usize>,
    ) -> Checked<bool> {
        if let Some(&c) = candidate.get(changed.start)
            && !self.might_follow(changed.start, c)?
        {
            return Ok(false);
        }
        self.might_accept(candidate, changed)
    }

    /// Does the same if the first changed character can follow the text before it.
    pub(crate) fn might_accept(&self, candidate: &[char], changed: Range<usize>) -> Checked<bool> {
        let Some(parts) = &self.parts else {
            return Ok(true);
        };
        if self.speller.might_follow_compound_rule(candidate) {
            return Ok(true);
        }
        let rest = candidate.len() - changed.end;
        let starts = parts.before.iter().enumerate();
        let starts = starts
            .map(|(index, &start)| Edge {
                position: start,
                part: Some(index),
                unchanged: changed.start.saturating_sub(start),
            })
            .take_while(|start| start.position <= changed.start);
        let ends = parts.after.iter().enumerate();
        let ends = ends
            .take_while(|&(_, &length)| length <= rest)
            .map(|(index, &length)| Edge {
                position: candidate.len() - length,
                part: Some(index),
                unchanged: rest - length,
            });
        for start in starts.clone() {
            for end in ends.clone() {
                if self.is_part(&parts.roots, candidate, start, end)? {
                    return Ok(true);
                }
            }
        }
        if !self.speller.dictionary.directives.have_compound_flags() {
            return Ok(false);
        }
        // Parts can also begin and end between the changed characters. Few of them reach
        // the end, so look for those first.
        let mut inside = Vec::new();
        for position in (changed.start + 1..changed.end).rev() {
            let edge = Edge {
                position,
                part: None,
                unchanged: 0,
            };
            for end in ends.clone().chain(inside.clone()) {
                if self.is_part(&parts.roots, candidate, edge, end)? {
                    inside.push(edge);
                    break;
                }
            }
        }
        for start in starts {
            for &end in &inside {
                if self.is_part(&parts.roots, candidate, start, end)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Whether the text between the edges can be a whole word or a complete part of a
    /// compound.
    fn is_part(
        &self,
        roots: &RootsAround<'_>,
        candidate: &[char],
        start: Edge,
        end: Edge,
    ) -> Checked<bool> {
        let text = &candidate[start.position..end.position];
        // After removing characters, there may be nothing between two parts.
        if text.is_empty() {
            return Ok(true);
        }
        let directives = &self.speller.dictionary.directives;
        let context = match (start.position == 0, end.position == candidate.len()) {
            (true, true) => WordContext::SimpleWord,
            _ if text.len() < directives.compound_min => return Ok(false),
            (true, false) => WordContext::CompoundBegin,
            (false, false) => WordContext::CompoundMiddle,
            (false, true) => WordContext::CompoundEnd,
        };
        self.speller.spend(1)?;
        let unchanged = (start.unchanged, end.unchanged);
        if !roots.might_have_root(
            self.speller.place(context),
            text,
            (start.part, end.part),
            unchanged,
        ) {
            return Ok(false);
        }
        if !directives.have_compound_flags() {
            // Only the full check is left.
            return Ok(true);
        }
        self.speller.spend(Hunspell::LOOKUP_WORK)?;
        self.speller.is_part(text, context)
    }
}

/// Where a part of a compound can begin or end.
#[derive(Clone, Copy)]
struct Edge {
    position: usize,
    /// The index in [`Parts`], unless the position is between the changed characters.
    part: Option<usize>,
    /// How many unchanged characters are between it and the changed ones.
    unchanged: usize,
}

/// The positions in the word that complete parts of a compound reach from its beginning,
/// which is the first of them.
fn part_ends(speller: &Hunspell<'_>, word: &[char]) -> Checked<Vec<usize>> {
    let directives = &speller.dictionary.directives;
    let mut ends = vec![0];
    if directives.have_compound_flags() {
        for end in directives.compound_min..=word.len() {
            if speller.can_end_part(word, end, &ends)? {
                ends.push(end);
            }
        }
    }
    Ok(ends)
}

/// Finds out where the longest possible ending of the word begins, and from which
/// positions in it complete compound parts reach the end.
pub(crate) fn longest_ending(
    speller: &Hunspell<'_>,
    word: &[char],
    endings: &WordEndings,
) -> Checked<(usize, Vec<usize>)> {
    let Dictionary { directives, .. } = speller.dictionary;
    let mut parts = Vec::new();
    for start in (0..word.len()).rev() {
        speller.spend(Hunspell::LOOKUP_WORK)?;
        let might_end_with = |text| endings.might_end_with(speller.dictionary, text);
        if !might_end_with(&word[start..])
            && !parts.iter().any(|&end| might_end_with(&word[start..end]))
        {
            return Ok((start + 1, parts));
        }
        if directives.have_compound_flags()
            && start + directives.compound_min <= word.len()
            && is_compound_ending(speller, word, start, &parts)?
        {
            parts.push(start);
        }
    }
    Ok((0, parts))
}

/// Whether complete parts reach from the position to the end of the word. `parts` are the
/// later positions with that property.
fn is_compound_ending(
    speller: &Hunspell<'_>,
    word: &[char],
    start: usize,
    parts: &[usize],
) -> Checked<bool> {
    let last = speller.find_stem(&word[start..], None, WordContext::CompoundEnd)?;
    if last.is_some() {
        return Ok(true);
    }
    for &end in parts {
        if start + speller.dictionary.directives.compound_min <= end
            && speller
                .find_stem(&word[start..end], None, WordContext::CompoundMiddle)?
                .is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}
