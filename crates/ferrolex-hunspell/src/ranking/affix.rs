//! Single-affix expansion for the UTF-8 benchmark dictionaries. The index
//! proposes spellings. Hunspell itself checks the conditions and derivation.
use super::engine::{AcceptedPiece, Explanation, HunspellDictionary};
use super::{Result, common::Matcher};
use std::collections::{HashMap, HashSet};

const MAX_INPUT: usize = 24;
const MAX_FORM: usize = MAX_INPUT + 2;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Rule<'a> {
    prefix: bool,
    strip: &'a str,
    add: &'a str,
}

impl<'a> Rule<'a> {
    fn apply(self, stem: &'a str) -> Option<(&'a str, &'a str)> {
        if self.prefix {
            Some((self.add, stem.strip_prefix(self.strip)?))
        } else {
            Some((stem.strip_suffix(self.strip)?, self.add))
        }
    }
}

// One bit per character, toggled on every occurrence. Each edit changes
// at most two bits. Collisions only admit extra candidates for verification.
fn parity(chars: impl Iterator<Item = char>) -> u64 {
    chars.fold(0, |bits, c| bits ^ (1 << (u32::from(c) % 64)))
}

struct Form {
    parity: u64,
    start: u32,
    bytes: u16,
    rule: u16,
}

// Append in fixed blocks so growing common lengths never copies
// an entire bucket or leaves a half-empty allocation behind.
#[derive(Default)]
struct Forms {
    blocks: Vec<Vec<Form>>,
}

impl Forms {
    fn push(&mut self, form: Form) {
        const BLOCK: usize = 1024;
        if self.blocks.last().is_none_or(|b| b.len() == BLOCK) {
            self.blocks.push(Vec::with_capacity(BLOCK));
        }
        self.blocks.last_mut().expect("nonempty bucket").push(form);
    }
}

pub(super) struct Affixes<'a> {
    dic: &'a str,
    rules: Vec<Rule<'a>>,
    by_length: Vec<Forms>,
    restricted: HashSet<String>,
}

fn literal(field: &str) -> &str {
    if field == "0" { "" } else { field }
}

impl<'a> Affixes<'a> {
    pub(super) fn new(aff: &'a str, dic: &'a str) -> Result<Self> {
        let mut result = Self {
            dic,
            rules: Vec::new(),
            by_length: (0..=MAX_FORM).map(|_| Forms::default()).collect(),
            restricted: HashSet::new(),
        };
        let mut blocked = Vec::new();
        for line in aff.lines() {
            let mut fields = line.split_whitespace();
            match fields.next() {
                Some("FLAG" | "AF") => return Err("unsupported flag encoding or alias".into()),
                Some("NOSUGGEST" | "SUBSTANDARD" | "FORBIDDENWORD") => {
                    blocked.push(fields.next().ok_or("missing restriction flag")?);
                }
                _ => {}
            }
        }
        let restricted = |flags: &str| blocked.iter().any(|flag| flags.contains(flag));
        let mut groups: HashMap<char, Vec<u16>> = HashMap::new();
        for line in aff.lines() {
            let fields: Vec<_> = line.split_whitespace().collect();
            let [kind @ ("PFX" | "SFX"), flag, strip, addition, _, ..] = fields.as_slice() else {
                continue;
            };
            let (add, continuation) = addition.split_once('/').unwrap_or((addition, ""));
            let rule = Rule {
                prefix: *kind == "PFX",
                strip: literal(strip),
                add: literal(add),
            };
            if restricted(continuation) || !rule.add.chars().all(char::is_alphabetic) {
                continue;
            }
            // Multiple conditions often generate exactly the same spelling.
            let ids = groups
                .entry(flag.chars().next().ok_or("missing affix flag")?)
                .or_default();
            if !ids.iter().any(|&id| result.rules[usize::from(id)] == rule) {
                ids.push(u16::try_from(result.rules.len())?);
                result.rules.push(rule);
            }
        }
        // Strip and add are constant per rule. XOR removes a stripped
        // character just as it adds one, independent of prefix/suffix order.
        let deltas: Vec<_> = result
            .rules
            .iter()
            .map(|rule| {
                (
                    rule.strip.chars().count(),
                    rule.add.chars().count(),
                    parity(rule.strip.chars().chain(rule.add.chars())),
                )
            })
            .collect();
        u32::try_from(dic.len())?;
        // Bound the cross product of flags and rules for custom dictionaries.
        let mut remaining = 8_000_000_usize;
        for entry in dic
            .lines()
            .skip(1)
            .filter_map(|line| line.split_whitespace().next())
        {
            let Some((stem, flags)) = entry.split_once('/') else {
                continue;
            };
            if restricted(flags) {
                result.restricted.insert(stem.to_lowercase());
                continue;
            }
            if !stem.chars().all(char::is_alphabetic) {
                continue;
            }
            let start = u32::try_from(stem.as_ptr() as usize - dic.as_ptr() as usize)?;
            let stem_len = stem.chars().count();
            let stem_bits = parity(stem.chars());
            for flag in flags.chars() {
                let Some(ids) = groups.get(&flag) else {
                    continue;
                };
                remaining = remaining
                    .checked_sub(ids.len())
                    .ok_or("too many affix expansions")?;
                for &rule in ids {
                    if result.rules[usize::from(rule)].apply(stem).is_none() {
                        continue;
                    }
                    let (strip, add, bits) = deltas[usize::from(rule)];
                    let len = stem_len - strip + add;
                    if len <= MAX_FORM {
                        result.by_length[len].push(Form {
                            parity: stem_bits ^ bits,
                            start,
                            bytes: u16::try_from(stem.len())?,
                            rule,
                        });
                    }
                }
            }
        }
        Ok(result)
    }

    pub(super) fn add(&self, dictionary: &HunspellDictionary, typo: &str, words: &mut Vec<String>) {
        let input: Vec<_> = typo.chars().collect();
        if !(4..=MAX_INPUT).contains(&input.len()) {
            return;
        }
        let bits = parity(input.iter().copied());
        let mut candidates = HashSet::new();
        let matcher = Matcher::new(&input);
        let mut word = String::with_capacity(MAX_FORM);
        for n in input.len() - 2..=input.len() + 2 {
            // Every required insertion/deletion consumes one edit and changes one bit.
            let limit = 4 - n.abs_diff(input.len());
            for form in self.by_length[n].blocks.iter().flatten() {
                if (bits ^ form.parity).count_ones() as usize > limit {
                    continue;
                }
                let start = form.start as usize;
                let stem = &self.dic[start..start + usize::from(form.bytes)];
                let Some((a, b)) = self.rules[usize::from(form.rule)].apply(stem) else {
                    continue;
                };
                word.clear();
                word.push_str(a);
                word.push_str(b);
                if matcher.bounded::<2>(&word) <= 2 {
                    candidates.insert(word.clone());
                }
            }
        }
        let mut additions = Vec::new();
        for word in candidates {
            if words.contains(&word) || self.restricted.contains(&word.to_lowercase()) {
                continue;
            }
            let Explanation::Accepted(parts) = dictionary.explain(&word) else {
                continue;
            };
            if let [AcceptedPiece::Word(d)] = parts.as_slice()
                && !d.affixes.is_empty()
                && !self.restricted.contains(&d.stem.to_lowercase())
            {
                additions.push(word);
            }
        }
        additions.sort_unstable();
        words.extend(additions);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_conditions_and_restrictions_and_deduplicates() {
        let aff = "SET UTF-8\nNOSUGGEST !\nSFX S Y 2\nSFX S y ies [^aeiou]y\nSFX S 0 s [^y]\nPFX R Y 1\nPFX R 0 re .\n";
        let dic = "6\nstory/S\nplay/S\nbad/S!\nlock/R\nTür/S\nblock/R!\n";
        let dictionary =
            super::super::engine::import(aff.as_bytes(), dic.as_bytes()).expect("fixture");
        let index = Affixes::new(aff, dic).expect("fixture");
        for (typo, expected) in [
            ("stareis", "stories"),
            ("relokc", "relock"),
            ("Turs", "Türs"),
        ] {
            let mut words = Vec::new();
            index.add(&dictionary, typo, &mut words);
            index.add(&dictionary, typo, &mut words);
            assert_eq!(words.iter().filter(|w| w.as_str() == expected).count(), 1);
        }
        for typo in ["plais", "bads", "reblok"] {
            let mut words = Vec::new();
            index.add(&dictionary, typo, &mut words);
            assert!(
                words
                    .iter()
                    .all(|w| !matches!(w.as_str(), "plaies" | "bads" | "reblock"))
            );
        }
    }
}
