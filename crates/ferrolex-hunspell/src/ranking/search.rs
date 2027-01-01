//! Candidate expansion for the three UTF-8 benchmark dictionaries only.
//! Their flags occupy one character. Never treat corpus tokens as dictionary entries.
use super::engine::HunspellDictionary;
use super::{Derivations, Result, beginnings::Beginning, common::Matcher};
use rustc_hash::FxHashSet;
use std::collections::HashSet;

/// Dictionary entries that must not be suggested, in lower case.
#[derive(Default)]
pub(super) struct Restricted(FxHashSet<String>);

impl Restricted {
    pub(super) fn insert(&mut self, word: &str) {
        self.0.insert(word.to_lowercase());
    }

    pub(super) fn contains(&self, word: &str) -> bool {
        if self.0.is_empty() {
            false
        } else if word.bytes().all(|byte| byte.is_ascii_lowercase()) {
            self.0.contains(word)
        } else {
            self.0.contains(&word.to_lowercase())
        }
    }

    pub(super) fn contains_stem(&self, stem: &[char]) -> bool {
        !self.0.is_empty() && self.contains(&stem.iter().collect::<String>())
    }
}

#[derive(Default)]
pub(super) struct Index<'a> {
    /// The correct words that can be suggested, sorted by their beginnings.
    pub(super) roots: Vec<&'a str>,
    pub(super) restricted: Restricted,
}

impl<'a> Index<'a> {
    /// Also returns the beginnings of the roots. The check tells which words are correct, so
    /// that there is no need to check the roots that are found later.
    pub(super) fn new(
        aff: &str,
        dic: &'a str,
        check: impl FnOnce(&[(Beginning, &str)]) -> Vec<bool>,
    ) -> Result<(Self, Vec<Beginning>)> {
        let mut index = Self::default();
        let mut roots = Vec::new();
        let mut restricted = Vec::new();
        let mut excluded = Vec::new();
        for line in aff.lines() {
            let mut fields = line.split_whitespace();
            match fields.next() {
                Some("FLAG") if fields.clone().next() == Some("UTF-8") => {}
                Some("FLAG" | "AF") => return Err("unsupported flag encoding or alias".into()),
                Some(
                    kind @ ("NOSUGGEST" | "FORBIDDENWORD" | "ONLYINCOMPOUND" | "NEEDAFFIX"
                    | "SUBSTANDARD"),
                ) => {
                    let flag = fields.next().ok_or("missing flag")?;
                    if flag.chars().count() != 1 {
                        return Err("expected single-character flag".into());
                    }
                    if matches!(kind, "NOSUGGEST" | "SUBSTANDARD" | "FORBIDDENWORD") {
                        restricted.push(flag);
                    }
                    excluded.push(flag);
                }
                _ => {}
            }
        }
        let mut blocked = HashSet::new();
        for entry in dic
            .lines()
            .skip(1)
            .filter_map(|line| line.split_whitespace().next())
        {
            let (word, flags) = entry.split_once('/').unwrap_or((entry, ""));
            if excluded.iter().any(|flag| flags.contains(flag)) {
                blocked.insert(word);
                if restricted.iter().any(|flag| flags.contains(flag)) {
                    index.restricted.insert(word);
                }
            } else if word
                .chars()
                .all(|c| c.is_alphabetic() || matches!(c, '\'' | '-'))
            {
                roots.push((Beginning::of(word.chars()), word));
            }
        }
        roots.retain(|(_, word)| !blocked.contains(word));
        drop(blocked);
        roots.sort_unstable();
        roots.dedup();
        let are_correct = check(&roots);
        let beginnings;
        (beginnings, index.roots) = roots
            .into_iter()
            .zip(are_correct)
            .filter_map(|(root, is_correct)| is_correct.then_some(root))
            .unzip();
        Ok((index, beginnings))
    }

    // Check an inflection or compound with the real affix rules. A stem
    // restricted to compounds or requiring an affix is valid in that role.
    pub(super) fn derived(&self, derivations: &mut Derivations<'_>, word: &str) -> bool {
        if self.restricted.contains(word) {
            return false;
        }
        let parts = derivations.parts(word);
        let is_derived = match parts {
            [] => false,
            [part] => !part.root.affixes.is_empty(),
            _ => true,
        };
        is_derived
            && !parts
                .iter()
                .any(|part| self.restricted.contains_stem(&part.root.word))
    }

    pub(super) fn add_forms(
        &self,
        dictionary: &HunspellDictionary,
        locale: &str,
        typo: &str,
        words: &mut Vec<String>,
    ) {
        let mut chars: Vec<_> = typo.chars().collect();
        let matcher = Matcher::new(&chars);
        if !(5..=16).contains(&chars.len())
            || !chars.iter().all(|c| c.is_alphabetic())
            || words.iter().any(|w| matcher.bounded::<1>(w) <= 1)
        {
            return;
        }
        let letters = if matches!(locale, "en_US" | "en_GB") {
            "abcdefghijklmnopqrstuvwxyz"
        } else {
            "abcdefghijklmnopqrstuvwxyzäöüß"
        };
        let title = chars[0].is_uppercase();
        let mut candidate = Vec::with_capacity(chars.len() + 3);
        let checker = super::EditChecker::new(dictionary, &chars, letters);
        let mut contains = super::batch_checker(dictionary);
        let mut derivations = super::derivations(dictionary);
        let mut check = |value: &[char]| {
            if contains(value) {
                let word: String = value.iter().collect();
                if !words.contains(&word) && self.derived(&mut derivations, &word) {
                    words.push(word);
                }
            }
        };
        // Undo a transposition, then try a missing or extra character.
        for i in 1..chars.len() {
            if chars[i - 1] == chars[i] {
                continue;
            }
            chars.swap(i - 1, i);
            checker.around(&chars, |might_be_correct| {
                for j in 0..=chars.len() {
                    candidate.clear();
                    candidate.extend_from_slice(&chars[..j]);
                    if j < chars.len() {
                        candidate.extend_from_slice(&chars[j + 1..]);
                        if might_be_correct(&candidate, j..j) {
                            check(&candidate);
                        }
                    }
                    if title && j == 0 {
                        for letter in letters.chars() {
                            candidate.clear();
                            candidate.extend(letter.to_uppercase());
                            candidate.extend(chars[0].to_lowercase());
                            let changed = 0..candidate.len();
                            candidate.extend_from_slice(&chars[1..]);
                            if might_be_correct(&candidate, changed) {
                                check(&candidate);
                            }
                        }
                    } else {
                        candidate.truncate(j);
                        candidate.push(' ');
                        candidate.extend_from_slice(&chars[j..]);
                        for letter in letters.chars() {
                            candidate[j] = letter;
                            if might_be_correct(&candidate, j..j + 1) {
                                check(&candidate);
                            }
                        }
                    }
                }
            });
            chars.swap(i - 1, i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_correct_words_are_roots() {
        let check = |roots: &[(Beginning, &str)]| {
            let is_correct = |&(_, word): &(_, &str)| word != "cot";
            roots.iter().map(is_correct).collect()
        };
        let (index, beginnings) = Index::new("", "3\ncut\ncot\ncat\n", check).expect("fixture");
        assert_eq!(index.roots, ["cat", "cut"]);
        assert_eq!(beginnings.len(), 2);
    }

    #[test]
    fn fallback_finds_inflections_and_compounds_and_respects_restrictions() {
        let aff = "SET UTF-8\nFLAG UTF-8\nCOMPOUNDFLAG C\nNOSUGGEST !\nSFX S Y 1\nSFX S 0 s .\n";
        let dic = "4\nplant/S\nsun/C\nflower/C\nplanet/S!\n";
        let dictionary =
            super::super::engine::import(aff.as_bytes(), dic.as_bytes()).expect("fixture");
        let (index, _) = Index::new(aff, dic, |roots| vec![true; roots.len()]).expect("fixture");
        for (typo, target) in [("plnst", "plants"), ("suflowre", "sunflower")] {
            let mut words = Vec::new();
            index.add_forms(&dictionary, "en_US", typo, &mut words);
            assert!(words.iter().any(|w| w == target), "{typo}: {words:?}");
        }
        assert!(!index.derived(&mut super::super::derivations(&dictionary), "planets"));
        let mut words = vec!["plants".to_owned()];
        index.add_forms(&dictionary, "en_US", "plnts", &mut words);
        assert_eq!(words, ["plants"]);
    }
}
