//! Candidate expansion for the three UTF-8 benchmark dictionaries only.
//! Their flags occupy one character. Never treat corpus tokens as dictionary entries.
use super::{Result, distance};
use ferrolex_hunspell::{AcceptedPiece, Explanation, HunspellDictionary};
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
    entries: Vec<u32>,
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
    // A full prefix needs just the two-deletion keys. Shorter prefixes
    // also need the zero- and one-deletion variants up to that length.
    for i in 0..=n {
        for j in i..=n {
            let removed = usize::from(i < n) + usize::from(i != j && j < n);
            if n - removed > PREFIX - 2 {
                continue;
            }
            let mut key = 1u32;
            for (k, &ch) in chars[..n].iter().enumerate() {
                if k != i && k != j {
                    key = key.wrapping_mul(16_777_619) ^ ch;
                }
            }
            visit((key ^ (key >> 16)) as usize & mask);
        }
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
        index.entries = vec![0; size as usize];
        for (id, &start) in index.starts.iter().enumerate() {
            let id = u32::try_from(id)?;
            signatures(index.roots[start as usize], mask, |bucket| {
                index.offsets[bucket] -= 1;
                index.entries[index.offsets[bucket] as usize] = id;
            });
        }
        index.starts.push(u32::try_from(index.roots.len())?);
        Ok(index)
    }

    pub(super) fn nearby(&self, typo: &str) -> Vec<&str> {
        let input: Vec<_> = typo.chars().collect();
        let mut ids = Vec::new();
        signatures(typo, self.offsets.len() - 2, |bucket| {
            let range = self.offsets[bucket] as usize..self.offsets[bucket + 1] as usize;
            ids.extend_from_slice(&self.entries[range]);
        });
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter()
            .flat_map(|id| {
                let i = id as usize;
                self.starts[i] as usize..self.starts[i + 1] as usize
            })
            .map(|id| self.roots[id])
            .filter(|w| {
                let chars: Vec<_> = w.chars().collect();
                input.len().abs_diff(chars.len()) <= 2 && distance(&input, &chars) <= 2
            })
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
        if !(5..=16).contains(&chars.len())
            || !chars.iter().all(|c| c.is_alphabetic())
            || words
                .iter()
                .any(|w| distance(&chars, &w.chars().collect::<Vec<_>>()) <= 1)
        {
            return;
        }
        let letters = if locale == "en_US" {
            "abcdefghijklmnopqrstuvwxyz"
        } else {
            "abcdefghijklmnopqrstuvwxyzäöüß"
        };
        let title = chars[0].is_uppercase();
        let mut candidate = String::new();
        let mut check = |value: &str| {
            if dictionary.contains(value)
                && !words.iter().any(|w| w == value)
                && self.derived(dictionary, value)
            {
                words.push(value.to_owned());
            }
        };
        // Undo a transposition, then try a missing or extra character.
        for i in 1..chars.len() {
            if chars[i - 1] == chars[i] {
                continue;
            }
            chars.swap(i - 1, i);
            for j in 0..=chars.len() {
                candidate.clear();
                candidate.extend(&chars[..j]);
                let prefix = candidate.len();
                if j < chars.len() {
                    candidate.extend(&chars[j + 1..]);
                    check(&candidate);
                }
                for letter in letters.chars() {
                    candidate.truncate(prefix);
                    if title && j == 0 {
                        candidate.extend(letter.to_uppercase());
                        candidate.extend(chars[0].to_lowercase());
                        candidate.extend(&chars[1..]);
                    } else {
                        candidate.push(letter);
                        candidate.extend(&chars[j..]);
                    }
                    check(&candidate);
                }
            }
            chars.swap(i - 1, i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_finds_inflections_and_compounds_and_respects_restrictions() {
        let aff = "SET UTF-8\nCOMPOUNDFLAG C\nNOSUGGEST !\nSFX S Y 1\nSFX S 0 s .\n";
        let dic = "4\nplant/S\nsun/C\nflower/C\nplanet/S!\n";
        let dictionary =
            ferrolex_hunspell::import(aff.as_bytes(), dic.as_bytes()).expect("fixture");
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
