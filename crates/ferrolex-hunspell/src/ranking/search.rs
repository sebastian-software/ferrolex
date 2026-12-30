//! Candidate expansion for the three UTF-8 benchmark dictionaries only.
//! Their flags occupy one character. Never treat corpus tokens as dictionary entries.
use super::engine::{AcceptedPiece, Explanation, HunspellDictionary};
use super::{Result, common::Matcher};
use std::collections::HashSet;

const PREFIX: usize = 7;

#[derive(Default)]
pub(super) struct Index<'a> {
    pub(super) roots: Vec<&'a str>,
    restricted: HashSet<String>,
    // Each distinct prefix points to a range of sorted roots.
    starts: Vec<u32>,
    // Bucket offsets into a flat array of prefix IDs. Hash collisions
    // only add candidates to the final distance check.
    offsets: Vec<u32>,
    entries: Vec<[u8; 3]>,
}

// For two edits, both prefixes can reach a common subsequence by dropping
// at most two characters each. Use a short prefix to bound index size.
fn signatures(word: &str, mask: usize, mut visit: impl FnMut(usize)) {
    let mut chars = [0u32; PREFIX];
    let mut n = 0;
    for ch in word.chars().take(PREFIX) {
        chars[n] = u32::from(ch);
        n += 1;
    }
    // Cache the hash before each deletion. Deleting any one character
    // in a run of equal letters gives the same subsequence.
    let hash = |key: u32, ch| key.wrapping_mul(16_777_619) ^ ch;
    let mut emit = |key: u32| visit((key ^ (key >> 16)) as usize & mask);
    let mut prefix = 1;
    for i in 0..n {
        if i == 0 || chars[i] != chars[i - 1] {
            let mut middle = prefix;
            for j in i + 1..n {
                if j == i + 1 || chars[j] != chars[j - 1] {
                    emit(chars[j + 1..n].iter().copied().fold(middle, hash));
                }
                middle = hash(middle, chars[j]);
            }
            if n < PREFIX {
                emit(middle);
            }
        }
        prefix = hash(prefix, chars[i]);
    }
    if n <= PREFIX - 2 {
        emit(prefix);
    }
}

impl<'a> Index<'a> {
    pub(super) fn new(aff: &str, dic: &'a str) -> Result<Self> {
        let mut index = Self::default();
        let mut restricted = Vec::new();
        let mut excluded = Vec::new();
        for line in aff.lines() {
            let mut fields = line.split_whitespace();
            match fields.next() {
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
                    index.restricted.insert(word.to_lowercase());
                }
            } else if word
                .chars()
                .all(|c| c.is_alphabetic() || matches!(c, '\'' | '-'))
            {
                index.roots.push(word);
            }
        }
        index.roots.retain(|w| !blocked.contains(*w));
        drop(blocked);
        index.roots.sort_unstable();
        index.roots.dedup();
        for (id, word) in index.roots.iter().enumerate() {
            if id > 0
                && word
                    .chars()
                    .take(PREFIX)
                    .eq(index.roots[id - 1].chars().take(PREFIX))
            {
                continue;
            }
            index.starts.push(u32::try_from(id)?);
        }
        // Count first, then fill backwards so the same offsets double as
        // write cursors. No global sort or temporary array of (key, id) pairs.
        // At most (PREFIX + 1) * (PREFIX + 2) / 2 pairs per prefix,
        // even when all signatures collide in one bucket.
        let max_keys = (PREFIX + 1) * (PREFIX + 2) / 2;
        if index.starts.len() > u32::MAX as usize / max_keys {
            return Err("too many prefixes".into());
        }
        let buckets = index.starts.len().next_power_of_two().min(1 << 19) * 4;
        let mask = buckets - 1;
        index.offsets = vec![0; buckets + 1];
        let mut size = 0_u32;
        for &start in &index.starts {
            signatures(index.roots[start as usize], mask, |bucket| {
                index.offsets[bucket] += 1;
            });
        }
        for offset in &mut index.offsets {
            size += *offset;
            *offset = size;
        }
        // Each prefix generates up to 21 postings. A 16 MiB dictionary
        // cannot contain more than 2^24 distinct nonempty prefixes.
        if index.starts.len() > 1 << 24 {
            return Err("too many prefix IDs".into());
        }
        index.entries = vec![[0; 3]; size as usize];
        for (id, &start) in index.starts.iter().enumerate() {
            let [a, b, c, _] = u32::try_from(id)?.to_le_bytes();
            signatures(index.roots[start as usize], mask, |bucket| {
                index.offsets[bucket] -= 1;
                index.entries[index.offsets[bucket] as usize] = [a, b, c];
            });
        }
        index.starts.push(u32::try_from(index.roots.len())?);
        Ok(index)
    }

    pub(super) fn nearby(&self, typo: &str) -> Vec<&str> {
        let input: Vec<_> = typo.chars().collect();
        let matcher = Matcher::new(&input);
        let mut ids = Vec::new();
        signatures(typo, self.offsets.len() - 2, |bucket| {
            let range = self.offsets[bucket] as usize..self.offsets[bucket + 1] as usize;
            ids.extend(
                self.entries[range]
                    .iter()
                    .map(|&[a, b, c]| u32::from_le_bytes([a, b, c, 0])),
            );
        });
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter()
            .flat_map(|id| {
                let i = id as usize;
                self.starts[i] as usize..self.starts[i + 1] as usize
            })
            .map(|id| self.roots[id])
            .filter(|w| matcher.bounded::<2>(w) <= 2)
            .collect()
    }

    // Check an inflection or compound with the real affix rules. A stem
    // restricted to compounds or requiring an affix is valid in that role.
    pub(super) fn derived(&self, dictionary: &HunspellDictionary, word: &str) -> bool {
        if self.restricted.contains(&word.to_lowercase()) {
            return false;
        }
        let Explanation::Accepted(parts) = dictionary.explain(word) else {
            return false;
        };
        let allowed = |stem: &str| !self.restricted.contains(&stem.to_lowercase());
        match parts.as_slice() {
            [AcceptedPiece::Word(d)] => !d.affixes.is_empty() && allowed(&d.stem),
            [AcceptedPiece::Compound(parts)] => parts.iter().all(|d| allowed(&d.stem)),
            _ => false,
        }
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
        let letters = if locale == "en_US" {
            "abcdefghijklmnopqrstuvwxyz"
        } else {
            "abcdefghijklmnopqrstuvwxyzäöüß"
        };
        let title = chars[0].is_uppercase();
        let mut candidate = Vec::with_capacity(chars.len() + 3);
        let possible = super::prefix_checker(dictionary, &chars, letters);
        let mut contains = super::batch_checker(dictionary);
        let mut check = |value: &[char]| {
            if contains(value) {
                let word: String = value.iter().collect();
                if !words.contains(&word) && self.derived(dictionary, &word) {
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
            for j in 0..=chars.len() {
                // Every edit at or after j leaves this prefix intact.
                if !possible(&chars[..j]) {
                    break;
                }
                candidate.clear();
                candidate.extend_from_slice(&chars[..j]);
                if j < chars.len() {
                    candidate.extend_from_slice(&chars[j + 1..]);
                    check(&candidate);
                }
                if title && j == 0 {
                    for letter in letters.chars() {
                        candidate.clear();
                        candidate.extend(letter.to_uppercase());
                        candidate.extend(chars[0].to_lowercase());
                        candidate.extend_from_slice(&chars[1..]);
                        check(&candidate);
                    }
                } else {
                    candidate.truncate(j);
                    candidate.push(' ');
                    candidate.extend_from_slice(&chars[j..]);
                    for letter in letters.chars() {
                        candidate[j] = letter;
                        check(&candidate);
                    }
                }
            }
            chars.swap(i - 1, i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::common::distance;
    use super::*;

    #[test]
    fn fallback_finds_inflections_and_compounds_and_respects_restrictions() {
        let aff = "SET UTF-8\nCOMPOUNDFLAG C\nNOSUGGEST !\nSFX S Y 1\nSFX S 0 s .\n";
        let dic = "4\nplant/S\nsun/C\nflower/C\nplanet/S!\n";
        let dictionary =
            super::super::engine::import(aff.as_bytes(), dic.as_bytes()).expect("fixture");
        let index = Index::new(aff, dic).expect("fixture");
        for (typo, target) in [("plnst", "plants"), ("suflowre", "sunflower")] {
            let mut words = Vec::new();
            index.add_forms(&dictionary, "en_US", typo, &mut words);
            assert!(words.iter().any(|w| w == target), "{typo}: {words:?}");
        }
        assert!(!index.derived(&dictionary, "planets"));
        let mut words = vec!["plants".to_owned()];
        index.add_forms(&dictionary, "en_US", "plnts", &mut words);
        assert_eq!(words, ["plants"]);
    }

    #[test]
    fn signatures_match_all_deletions_including_repeated_letters() {
        for len in 0..=PREFIX {
            for pattern in 0..1 << len {
                let word: String = (0..len)
                    .map(|i| if pattern & (1 << i) == 0 { 'a' } else { 'ü' })
                    .collect();
                let mut expected = HashSet::new();
                for removed in 0_usize..1 << len {
                    if removed.count_ones() > 2 || len - removed.count_ones() as usize > PREFIX - 2
                    {
                        continue;
                    }
                    let key = word
                        .chars()
                        .enumerate()
                        .filter(|(i, _)| removed & (1 << i) == 0)
                        .fold(1_u32, |hash, (_, ch)| {
                            hash.wrapping_mul(16_777_619) ^ u32::from(ch)
                        });
                    expected.insert((key ^ (key >> 16)) as usize);
                }
                let mut actual = HashSet::new();
                signatures(&word, usize::MAX, |key| {
                    actual.insert(key);
                });
                assert_eq!(actual, expected, "{word}");
            }
        }
    }

    #[test]
    fn bucket_lookup_matches_exhaustive_search_with_repeated_and_unicode_keys() {
        let dic = "10\na\nää\nääa\naaa\naaaa\naaaaaaa\naaaaaaaa\nääabcde\nääabcdef\nzebra";
        let index = Index::new("", dic).expect("fixture");
        for typo in [
            "",
            "a",
            "ää",
            "ääa",
            "aaaaaa",
            "äaäbcde",
            "aaaaaaa",
            "zeber",
        ] {
            let input: Vec<_> = typo.chars().collect();
            let expected: Vec<_> = index
                .roots
                .iter()
                .copied()
                .filter(|w| distance(&input, &w.chars().collect::<Vec<_>>()) <= 2)
                .collect();
            assert_eq!(index.nearby(typo), expected, "{typo}");
        }
    }

    #[test]
    fn shared_prefix_ranges_retain_all_matching_roots() {
        let index = Index::new("", "3\nabcdefgh\nabcdefghi\nabcdefghij").expect("fixture");
        assert_eq!(
            index.nearby("abcdefgh"),
            ["abcdefgh", "abcdefghi", "abcdefghij"]
        );
    }

    #[test]
    fn checks_full_words_and_blocks_flagged_homonyms() {
        let index = Index::new(
            "NOSUGGEST !\nNEEDAFFIX h",
            "5\nSchüler\nSchülermann\nSchülern\nSchülern/!\nSchülerin/h",
        )
        .expect("fixture");
        assert_eq!(index.nearby("Shülre"), ["Schüler"]);
        assert_eq!(index.nearby("Schüler"), ["Schüler"]);
    }

    #[test]
    fn handles_edits_at_the_prefix_boundary() {
        let index = Index::new("", "1\nabcdefghij").expect("fixture");
        for typo in [
            "abcdefhgi",
            "abdefgihj",
            "bacdefghji",
            "xxcdefghij",
            "abcdefghiZZZZ",
        ] {
            let expected = distance(
                &typo.chars().collect::<Vec<_>>(),
                &"abcdefghij".chars().collect::<Vec<_>>(),
            ) <= 2;
            assert_eq!(!index.nearby(typo).is_empty(), expected);
        }
    }
}
