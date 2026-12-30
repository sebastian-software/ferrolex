//! Explanations of why a word is accepted or rejected.

use crate::affix_condition::AffixKind;
use crate::dictionary::{AffixId, Dictionary};
use crate::flags::Flag;
use crate::hunspell::{Finding, FoundPart, Hunspell, Root};
use crate::word_beginnings::CompoundStarts;

/// Why a dictionary accepts or rejects a word.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Explanation {
    /// The word is correct. There is one piece, unless the word was split, for
    /// example at a hyphen. A text without a word, such as `.`, has no pieces.
    Accepted(Vec<AcceptedPiece>),
    /// The word is not correct.
    Rejected(Rejection),
}

/// A word or a piece of it that was looked up on its own.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum AcceptedPiece {
    /// Digits, which are always correct.
    Number(String),
    /// A word from the dictionary, possibly with affixes.
    Word(Derivation),
    /// Several words from the dictionary that form a compound.
    Compound(Vec<Derivation>),
}

/// How a word is derived from a dictionary entry.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Derivation {
    /// The spelling that was found. Its case can differ from the checked word.
    pub word: String,
    /// The dictionary entry.
    pub stem: String,
    /// The affixes that were added to the entry, prefixes first, and the outermost
    /// ones first.
    pub affixes: Vec<AppliedAffix>,
}

/// An affix rule that was applied to a dictionary entry.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct AppliedAffix {
    /// Whether the affix is a prefix or a suffix.
    pub kind: AffixKind,
    /// The flag of the rule as it is written in the affix file.
    pub flag: String,
    /// The text that the rule removes from the entry.
    pub strip: String,
    /// The text that the rule adds.
    pub add: String,
}

/// The reason why a word is not correct.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Rejection {
    /// The dictionary forbids the word.
    Forbidden {
        /// The dictionary entry that forbids it.
        stem: String,
    },
    /// The word is only allowed as a part of a compound.
    OnlyInCompound {
        /// The dictionary entry.
        stem: String,
    },
    /// The dictionary entry is not a word without an affix.
    NeedsAffix {
        /// The dictionary entry.
        stem: String,
    },
    /// Neither the word nor a derivation or compound was found.
    NotFound,
}

pub(crate) fn explain(dictionary: &Dictionary, word: &[char]) -> Explanation {
    let mut speller = Hunspell::new(dictionary).recording();
    // There is no time limit, so the check cannot be stopped.
    if speller.spell(word) == Ok(true) {
        return Explanation::Accepted(
            speller
                .findings_mut()
                .iter()
                .map(|finding| piece_of(dictionary, finding))
                .collect(),
        );
    }
    Explanation::Rejected(rejection(dictionary, word))
}

/// Finds the dictionary entries behind related words, without describing the affixes.
pub(crate) struct Derivations<'d> {
    speller: Hunspell<'d>,
    word: Vec<char>,
}

impl<'d> Derivations<'d> {
    pub(crate) fn new(
        dictionary: &'d Dictionary,
        compound_starts: Option<&'d CompoundStarts>,
    ) -> Self {
        Self {
            speller: Hunspell::for_batch(dictionary, compound_starts).recording(),
            word: Vec::new(),
        }
    }

    /// Whether the word is correct because it is a form of a single dictionary entry that the
    /// function accepts.
    pub(crate) fn is_form(&mut self, word: &str, mut accepts: impl FnMut(&[char]) -> bool) -> bool {
        self.word.clear();
        self.word.extend(word.chars());
        if let Some(is_form) = self.speller.is_form(&self.word, &mut accepts) {
            return is_form;
        }
        matches!(
            self.parts(word),
            [part] if !part.root.affixes.is_empty() && accepts(&part.root.word)
        )
    }

    /// The parts of a correct word. There are several if it is a compound, and none if
    /// the word was split, for example at a hyphen.
    pub(crate) fn parts(&mut self, word: &str) -> &[FoundPart] {
        self.word.clear();
        self.word.extend(word.chars());
        self.speller.findings_mut().clear();
        let is_correct = self.speller.spell(&self.word) == Ok(true);
        match &self.speller.findings_mut()[..] {
            [Finding::Word(parts)] if is_correct => parts,
            _ => &[],
        }
    }
}

fn to_string(text: &[char]) -> String {
    text.iter().collect()
}

fn piece_of(dictionary: &Dictionary, finding: &Finding) -> AcceptedPiece {
    match finding {
        Finding::Number(text) => AcceptedPiece::Number(to_string(text)),
        Finding::Word(parts) => match &parts[..] {
            [part] => AcceptedPiece::Word(derivation(dictionary, part)),
            parts => AcceptedPiece::Compound(
                parts
                    .iter()
                    .map(|part| derivation(dictionary, part))
                    .collect(),
            ),
        },
    }
}

fn derivation(dictionary: &Dictionary, part: &FoundPart) -> Derivation {
    let Root { word, affixes, .. } = &part.root;
    let prefixes = [affixes.outer_prefix, affixes.inner_prefix];
    let suffixes = [affixes.outer_suffix, affixes.inner_suffix];
    let describe = |kind| move |affix| applied_affix(dictionary, kind, affix);
    Derivation {
        word: to_string(&part.text),
        stem: to_string(word),
        affixes: prefixes
            .into_iter()
            .flatten()
            .map(describe(AffixKind::Prefix))
            .chain(
                suffixes
                    .into_iter()
                    .flatten()
                    .map(describe(AffixKind::Suffix)),
            )
            .collect(),
    }
}

fn applied_affix(dictionary: &Dictionary, kind: AffixKind, id: AffixId) -> AppliedAffix {
    let affix = dictionary.affix(id);
    let mut add = String::new();
    dictionary.affix_trie(kind).for_each(|text, ids| {
        if ids.contains(&id) {
            add = match kind {
                AffixKind::Prefix => text.iter().collect(),
                AffixKind::Suffix => text.iter().rev().collect(),
            };
        }
    });
    AppliedAffix {
        kind,
        flag: dictionary.directives.flag_parsing.print_flag(affix.flag),
        strip: to_string(dictionary.strip(affix)),
        add,
    }
}

fn rejection(dictionary: &Dictionary, word: &[char]) -> Rejection {
    let mut word = word.to_vec();
    if dictionary.needs_input_cleaning(&word) {
        let Some(cleaned) = dictionary.clean_input(&word) else {
            return Rejection::NotFound;
        };
        word = cleaned;
    }
    while word.len() > 1 && word.ends_with(&['.']) {
        word.pop();
    }
    let variants = [
        dictionary.to_lower_case(&word),
        dictionary.to_title_case(&word),
    ];
    let speller = Hunspell::new(dictionary);
    let find_with = |flag: Option<Flag>| {
        std::iter::once(&word)
            .chain(&variants)
            .find(|variant| {
                dictionary
                    .lookup_word(variant)
                    .is_some_and(|forms| dictionary.any_has_flag(forms, flag))
            })
            .map(|variant| to_string(variant))
    };
    if let Some(stem) = speller.find_forbidden(&word) {
        return Rejection::Forbidden {
            stem: to_string(&stem),
        };
    }
    if let Some(stem) = find_with(dictionary.directives.only_in_compound) {
        return Rejection::OnlyInCompound { stem };
    }
    if let Some(stem) = find_with(dictionary.directives.need_affix) {
        return Rejection::NeedsAffix { stem };
    }
    Rejection::NotFound
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import;

    #[test]
    fn a_split_word_has_several_pieces() {
        let affix = b"COMPOUNDMIN 1\nCOMPOUNDRULE 1\nCOMPOUNDRULE DT\n";
        let dictionary = import(affix, b"3\n1/D\nth/T\nfoo\n").unwrap();
        let entry = |text: &str| Derivation {
            word: text.to_owned(),
            stem: text.to_owned(),
            affixes: Vec::new(),
        };
        assert_eq!(
            dictionary.explain("foo-12-1th."),
            Explanation::Accepted(vec![
                AcceptedPiece::Word(entry("foo")),
                AcceptedPiece::Number("12".to_owned()),
                AcceptedPiece::Compound(vec![entry("1"), entry("th")]),
            ])
        );
    }

    #[test]
    fn a_text_without_a_word_has_no_pieces() {
        let dictionary = import(b"", b"1\nfoo\n").unwrap();
        for text in ["", ".", "..."] {
            assert!(dictionary.contains(text), "{text:?}");
            assert_eq!(dictionary.explain(text), Explanation::Accepted(Vec::new()));
        }
    }
}
