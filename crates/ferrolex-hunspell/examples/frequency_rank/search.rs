//! Candidate expansion for the three UTF-8 benchmark dictionaries only.
//! Their flags occupy one character. Never treat corpus tokens as dictionary entries.
use super::{Result, distance};
use std::collections::HashSet;

const PREFIX: usize = 7;

#[derive(Default)]
pub(super) struct Index {
    roots: Vec<String>,
    // Sorted (deletion signature, root index). Verify collisions with full distance.
    entries: Vec<(u32, u32)>,
}

// For two edits, both prefixes can reach a common subsequence by dropping
// at most two characters each. Use a short prefix to bound index size.
fn signatures(word: &str) -> Vec<u32> {
    let chars: Vec<_> = word.chars().take(PREFIX).collect();
    let mut keys = Vec::new();
    for i in 0..=chars.len() {
        for j in i..=chars.len() {
            let mut key = 1u32;
            for (k, &ch) in chars.iter().enumerate() {
                if k != i && k != j {
                    key = key.wrapping_mul(1_114_113).wrapping_add(u32::from(ch));
                }
            }
            keys.push(key);
        }
    }
    keys.sort_unstable();
    keys.dedup();
    keys
}

impl Index {
    pub(super) fn new(aff: &str, dic: &str) -> Result<Self> {
        let mut excluded = Vec::new();
        for line in aff.lines() {
            let mut fields = line.split_whitespace();
            match fields.next() {
                Some("FLAG" | "AF") => return Err("unsupported flag encoding or alias".into()),
                Some(
                    "NOSUGGEST" | "FORBIDDENWORD" | "ONLYINCOMPOUND" | "NEEDAFFIX" | "SUBSTANDARD",
                ) => {
                    let flag = fields.next().ok_or("missing flag")?;
                    if flag.chars().count() != 1 {
                        return Err("expected single-character flag".into());
                    }
                    excluded.push(flag);
                }
                _ => {}
            }
        }
        let mut index = Self::default();
        let mut blocked = HashSet::new();
        for entry in dic
            .lines()
            .skip(1)
            .filter_map(|line| line.split_whitespace().next())
        {
            let (word, flags) = entry.split_once('/').unwrap_or((entry, ""));
            if excluded.iter().any(|flag| flags.contains(flag)) {
                blocked.insert(word);
            } else if word
                .chars()
                .all(|c| c.is_alphabetic() || matches!(c, '\'' | '-'))
            {
                index.roots.push(word.to_owned());
            }
        }
        index.roots.retain(|w| !blocked.contains(w.as_str()));
        index.roots.sort_unstable();
        index.roots.dedup();
        for (id, word) in index.roots.iter().enumerate() {
            let id = u32::try_from(id)?;
            index
                .entries
                .extend(signatures(word).into_iter().map(|key| (key, id)));
        }
        index.entries.sort_unstable();
        Ok(index)
    }

    pub(super) fn nearby(&self, typo: &str) -> Vec<&str> {
        let input: Vec<_> = typo.chars().collect();
        let mut ids = Vec::new();
        for key in signatures(typo) {
            let start = self.entries.partition_point(|&(k, _)| k < key);
            ids.extend(
                self.entries[start..]
                    .iter()
                    .take_while(|&&(k, _)| k == key)
                    .map(|&(_, id)| id),
            );
        }
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter()
            .map(|id| self.roots[id as usize].as_str())
            .filter(|w| {
                let chars: Vec<_> = w.chars().collect();
                input.len().abs_diff(chars.len()) <= 2 && distance(&input, &chars) <= 2
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
