//! Single-affix expansion for the UTF-8 benchmark dictionaries. The index
//! proposes spellings. Hunspell itself checks the conditions and derivation.
use super::Result;
use super::common::{Matcher, State};
use super::engine::HunspellDictionary;
use super::search::{PREFIX, Prefixes, Restricted};
use rustc_hash::FxHashMap;
use std::collections::HashMap;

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

struct Form {
    start: u32,
    bytes: u16,
    rule: u16,
}

pub(super) struct Affixes<'a> {
    dic: &'a str,
    rules: Vec<Rule<'a>>,
    // Each distinct beginning of a form points to a range of forms.
    prefixes: Prefixes,
    starts: Vec<u32>,
    forms: Vec<Form>,
    restricted: Restricted,
}

type Beginning = [char; PREFIX];

fn beginning(text: impl Iterator<Item = char>) -> Beginning {
    let mut result = ['\0'; PREFIX];
    for (slot, c) in result.iter_mut().zip(text) {
        *slot = c;
    }
    result
}

fn literal(field: &str) -> &str {
    if field == "0" { "" } else { field }
}

/// The flags of entries and rules that must not be used for suggestions.
fn restriction_flags(aff: &str) -> Result<Vec<&str>> {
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
    Ok(blocked)
}

impl<'a> Affixes<'a> {
    pub(super) fn new(aff: &'a str, dic: &'a str) -> Result<Self> {
        let mut result = Self {
            dic,
            rules: Vec::new(),
            prefixes: Prefixes::default(),
            starts: Vec::new(),
            forms: Vec::new(),
            restricted: Restricted::default(),
        };
        let blocked = restriction_flags(aff)?;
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
        let lengths: Vec<_> = result
            .rules
            .iter()
            .map(|rule| (rule.strip.chars().count(), rule.add.chars().count()))
            .collect();
        let mut ids: FxHashMap<Beginning, u32> = FxHashMap::default();
        let mut id_of = |key: Beginning| -> Result<u32> {
            let next = u32::try_from(ids.len())?;
            Ok(*ids.entry(key).or_insert(next))
        };
        let mut unsorted = Vec::new();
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
                result.restricted.insert(stem);
                continue;
            }
            if !stem.chars().all(char::is_alphabetic) {
                continue;
            }
            let start = u32::try_from(stem.as_ptr() as usize - dic.as_ptr() as usize)?;
            let stem_len = stem.chars().count();
            // Most suffixes leave the indexed beginning of the stem intact.
            let mut stem_id = None;
            for flag in flags.chars() {
                let Some(ids) = groups.get(&flag) else {
                    continue;
                };
                remaining = remaining
                    .checked_sub(ids.len())
                    .ok_or("too many affix expansions")?;
                for &id in ids {
                    let rule = result.rules[usize::from(id)];
                    let Some((first, second)) = rule.apply(stem) else {
                        continue;
                    };
                    let (strip, add) = lengths[usize::from(id)];
                    if stem_len - strip + add > MAX_FORM {
                        continue;
                    }
                    let text = first.chars().chain(second.chars());
                    let prefix = if rule.prefix || stem_len - strip < PREFIX {
                        id_of(beginning(text))?
                    } else if let Some(prefix) = stem_id {
                        prefix
                    } else {
                        *stem_id.insert(id_of(beginning(text))?)
                    };
                    let form = Form {
                        start,
                        bytes: u16::try_from(stem.len())?,
                        rule: id,
                    };
                    unsorted.push((prefix, form));
                }
            }
        }
        result.group(unsorted)?;
        Ok(result)
    }

    /// Stores the forms by the IDs of their beginnings and indexes those.
    fn group(&mut self, mut unsorted: Vec<(u32, Form)>) -> Result<()> {
        // Prefix IDs follow the dictionary order, so most of this is presorted.
        unsorted.sort_by_key(|&(prefix, _)| prefix);
        for (i, &(prefix, _)) in unsorted.iter().enumerate() {
            if prefix as usize == self.starts.len() {
                self.starts.push(u32::try_from(i)?);
            }
        }
        self.forms = unsorted.into_iter().map(|(_, form)| form).collect();
        self.forms.shrink_to_fit();
        self.prefixes = Prefixes::new(self.starts.len(), |id| {
            let (first, second) = self.text(&self.forms[self.starts[id] as usize]);
            first.chars().chain(second.chars())
        })?;
        self.starts.push(u32::try_from(self.forms.len())?);
        Ok(())
    }

    /// The two parts of the spelling of a form.
    fn text(&self, form: &Form) -> (&str, &str) {
        let start = form.start as usize;
        self.rules[usize::from(form.rule)]
            .apply(&self.dic[start..start + usize::from(form.bytes)])
            .expect("only forms with a matching rule are stored")
    }

    pub(super) fn add(&self, dictionary: &HunspellDictionary, typo: &str, words: &mut Vec<String>) {
        let input: Vec<_> = typo.chars().collect();
        if !(4..=MAX_INPUT).contains(&input.len()) {
            return;
        }
        let mut candidates = Vec::new();
        let matcher = Matcher::new(&input);
        for id in self.prefixes.near(&input) {
            let id = id as usize;
            let forms = &self.forms[self.starts[id] as usize..self.starts[id + 1] as usize];
            // All forms in this range begin alike, so align that part once.
            let mut shared = State::new();
            let (first, second) = self.text(&forms[0]);
            let mut prefix = first.chars().chain(second.chars()).take(PREFIX);
            if !prefix.all(|c| matcher.advance::<2>(&mut shared, c)) {
                continue;
            }
            for form in forms {
                let (first, second) = self.text(form);
                let mut state = shared;
                let mut rest = first.chars().chain(second.chars()).skip(PREFIX);
                if rest.all(|c| matcher.advance::<2>(&mut state, c))
                    && matcher.finish::<2>(&state) <= 2
                {
                    candidates.push([first, second].concat());
                }
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
        let mut parts_of = super::part_finder(dictionary);
        candidates.retain(|word| {
            !words.contains(word)
                && !self.restricted.contains(word)
                && matches!(
                    &parts_of(word)[..],
                    [part] if part.has_affixes && !self.restricted.contains(&part.stem)
                )
        });
        words.extend(candidates);
    }
}

#[cfg(test)]
mod tests {
    use super::super::common::distance;
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn shared_beginnings_find_all_forms_within_two_edits() {
        let words = |length: u32| {
            (0_u32..1 << length).map(move |bits| -> String {
                (0..length)
                    .map(|i| if bits >> i & 1 == 0 { 'a' } else { 'ü' })
                    .collect()
            })
        };
        let aff = "SET UTF-8\nSFX S Y 2\nSFX S a üaa a\nSFX S 0 aüaüa .\n\
                   PFX P Y 1\nPFX P a bü a\nSFX T Y 1\nSFX T üa 0 üa\n";
        let stems: Vec<_> = (3..=8).flat_map(words).collect();
        let dic = format!("{}\n{}/SPT\n", stems.len(), stems.join("/SPT\n"));
        let dictionary =
            super::super::engine::import(aff.as_bytes(), dic.as_bytes()).expect("fixture");
        let index = Affixes::new(aff, &dic).expect("fixture");
        let forms: HashSet<String> = index
            .forms
            .iter()
            .map(|form| index.text(form))
            .map(|(first, second)| [first, second].concat())
            .collect();
        for typo in ["aaaa", "büaaüa", "xaüaüaü", "aüaüaüaüa", "aaaüaüaaüüab"] {
            let input: Vec<_> = typo.chars().collect();
            let mut expected: Vec<_> = forms
                .iter()
                .filter(|form| distance(&input, &form.chars().collect::<Vec<_>>()) <= 2)
                // Hunspell prefers the entry to a derivation with the same spelling.
                .filter(|form| !stems.contains(form))
                .cloned()
                .collect();
            expected.sort_unstable();
            assert!(!expected.is_empty(), "{typo}");
            let mut words = Vec::new();
            index.add(&dictionary, typo, &mut words);
            assert_eq!(words, expected, "{typo}");
        }
    }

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
