//! Single-affix expansion for the UTF-8 benchmark dictionaries. The index
//! proposes spellings. Hunspell itself checks the conditions and derivation.
use super::Result;
use super::beginnings::{Beginning, Match, PREFIX};
use super::common::{Matcher, State};
use super::engine::HunspellDictionary;
use super::search::Restricted;
use rustc_hash::FxHashMap;
use std::collections::HashMap;
use std::ops::Range;

const MAX_INPUT: usize = 24;
const MAX_FORM: usize = MAX_INPUT + 2;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Rule<'a> {
    prefix: bool,
    strip: &'a str,
    /// The number of letters in `strip`.
    stripped: usize,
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

/// Rules that can be applied to the same entries.
struct RuleList {
    ids: Range<usize>,
    /// Whether they are suffixes that do not change the beginnings of the entries.
    keeps_beginning: bool,
    /// The most letters that one of them strips.
    most_stripped: usize,
}

/// A dictionary entry and the rules that give its forms with the same beginning.
#[derive(Clone, Copy)]
struct Stem {
    /// Where it starts in the dictionary file. It ends before the slash.
    start: u32,
    rules: u32,
}

/// The forms with one affix.
pub(super) struct Affixes<'a> {
    dic: &'a str,
    rules: Vec<Rule<'a>>,
    rule_ids: Vec<u16>,
    lists: Vec<RuleList>,
    // Sorted by the beginnings of the forms.
    stems: Vec<Stem>,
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

/// The numbers of the rules that each flag allows.
type Groups = HashMap<char, Vec<u16>>;

fn read_rules(aff: &str, restricted: impl Fn(&str) -> bool) -> Result<(Vec<Rule<'_>>, Groups)> {
    let mut rules = Vec::new();
    let mut groups = Groups::new();
    for line in aff.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        let [kind @ ("PFX" | "SFX"), flag, strip, addition, _, ..] = fields.as_slice() else {
            continue;
        };
        let (add, continuation) = addition.split_once('/').unwrap_or((addition, ""));
        let rule = Rule {
            prefix: *kind == "PFX",
            strip: literal(strip),
            stripped: literal(strip).chars().count(),
            add: literal(add),
        };
        if restricted(continuation) || !rule.add.chars().all(char::is_alphabetic) {
            continue;
        }
        // Multiple conditions often generate exactly the same spelling.
        let ids = groups
            .entry(flag.chars().next().ok_or("missing affix flag")?)
            .or_default();
        if !ids.iter().any(|&id| rules[usize::from(id)] == rule) {
            ids.push(u16::try_from(rules.len())?);
            rules.push(rule);
        }
    }
    Ok((rules, groups))
}

/// The numbers of the rule lists, first of those that can change the beginnings of the
/// entries, then of those that keep them.
type KnownLists = [FxHashMap<Box<[u16]>, u32>; 2];

impl<'a> Affixes<'a> {
    /// Also returns the beginnings of the forms.
    pub(super) fn new(aff: &'a str, dic: &'a str) -> Result<(Self, Vec<Beginning>)> {
        let blocked = restriction_flags(aff)?;
        let restricted = |flags: &str| blocked.iter().any(|flag| flags.contains(flag));
        let (rules, groups) = read_rules(aff, restricted)?;
        let added: Vec<_> = rules.iter().map(|rule| rule.add.chars().count()).collect();
        let mut result = Self {
            dic,
            rules,
            rule_ids: Vec::new(),
            lists: Vec::new(),
            stems: Vec::new(),
        };
        let mut known = KnownLists::default();
        let mut stems = Vec::new();
        let (mut kept, mut changed) = (Vec::new(), Vec::new());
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
            if restricted(flags) || !stem.chars().all(char::is_alphabetic) {
                continue;
            }
            let start = u32::try_from(stem.as_ptr() as usize - dic.as_ptr() as usize)?;
            let length = stem.chars().count();
            kept.clear();
            changed.clear();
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
                    let rest = length - rule.stripped;
                    if rest + added[usize::from(id)] > MAX_FORM {
                        continue;
                    }
                    if rule.prefix || rest < PREFIX {
                        let form = first.chars().chain(second.chars());
                        changed.push((Beginning::of(form), id));
                    } else {
                        kept.push(id);
                    }
                }
            }
            if !kept.is_empty() {
                let rules = result.list_of(&mut known, &kept, true)?;
                stems.push((Beginning::of(stem.chars()), Stem { start, rules }));
            }
            changed.sort_by_key(|&(beginning, _)| beginning);
            for same in changed.chunk_by(|(a, _), (b, _)| a == b) {
                let ids: Vec<_> = same.iter().map(|&(_, id)| id).collect();
                let rules = result.list_of(&mut known, &ids, false)?;
                stems.push((same[0].0, Stem { start, rules }));
            }
        }
        // Dictionaries are sorted in a similar way, so there is little left to do.
        stems.sort_by_key(|&(beginning, _)| beginning);
        let beginnings;
        (beginnings, result.stems) = stems.into_iter().unzip();
        Ok((result, beginnings))
    }

    /// The number of the list with these rules. Few combinations of rules occur, so many
    /// entries share a list.
    fn list_of(
        &mut self,
        known: &mut KnownLists,
        ids: &[u16],
        keeps_beginning: bool,
    ) -> Result<u32> {
        let known = &mut known[usize::from(keeps_beginning)];
        if let Some(&list) = known.get(ids) {
            return Ok(list);
        }
        let list = u32::try_from(self.lists.len())?;
        let start = self.rule_ids.len();
        self.rule_ids.extend_from_slice(ids);
        let stripped = ids.iter().map(|&id| self.rules[usize::from(id)].stripped);
        self.lists.push(RuleList {
            ids: start..self.rule_ids.len(),
            keeps_beginning,
            most_stripped: stripped.max().unwrap_or(0),
        });
        known.insert(ids.into(), list);
        Ok(list)
    }

    /// Finds the forms within two edits among those that begin alike.
    /// The states are only scratch space.
    pub(super) fn find(
        &self,
        matcher: &Matcher<'_>,
        near: &Match,
        states: &mut Vec<State>,
        found: &mut Vec<String>,
    ) {
        if !(4..=MAX_INPUT).contains(&matcher.letters().count()) {
            return;
        }
        for &Stem { start, rules } in &self.stems[near.stems.clone()] {
            let list = &self.lists[rules as usize];
            let rules = self.rule_ids[list.ids.clone()]
                .iter()
                .map(|&id| self.rules[usize::from(id)]);
            let text = &self.dic[start as usize..];
            if list.keeps_beginning {
                states.clear();
                states.push(near.state);
                let Some(end) = align_rest(matcher, list, states, text, near) else {
                    continue;
                };
                for rule in rules {
                    if let Some(&state) = end
                        .letters
                        .checked_sub(rule.stripped)
                        .and_then(|n| states.get(n))
                        && matcher.goes_on::<2>(state, rule.add.chars())
                    {
                        found.push([&text[..end.bytes - rule.strip.len()], rule.add].concat());
                    }
                }
            } else {
                let end = text.bytes().position(|byte| byte == b'/');
                let stem = &text[..end.unwrap_or(text.len())];
                for rule in rules {
                    let (first, second) = rule
                        .apply(stem)
                        .expect("only entries that match the rule are stored");
                    let rest = first.chars().chain(second.chars()).skip(PREFIX);
                    if matcher.goes_on::<2>(near.state, rest) {
                        found.push([first, second].concat());
                    }
                }
            }
        }
    }
}

/// Keeps only the forms that Hunspell derives from a single entry with affixes.
pub(super) fn retain_derived(
    dictionary: &HunspellDictionary,
    restricted: &Restricted,
    forms: &mut Vec<String>,
) {
    let mut derivations = super::derivations(dictionary);
    forms.retain(|word| {
        !restricted.contains(word)
            && matches!(
                derivations.parts(word),
                [part] if !part.root.affixes.is_empty()
                    && !restricted.contains_stem(&part.root.word)
            )
    });
}

/// Where an entry ends.
struct End {
    /// The number of letters after the beginning.
    letters: usize,
    bytes: usize,
}

/// Aligns the letters of an entry after the beginning, and keeps the state after each of
/// them. Returns `None` if none of the rules strips enough letters for a match.
fn align_rest(
    matcher: &Matcher<'_>,
    list: &RuleList,
    states: &mut Vec<State>,
    text: &str,
    near: &Match,
) -> Option<End> {
    let start = near.beginning.size();
    let mut state = near.state;
    let mut is_near = true;
    let mut end = End {
        letters: 0,
        bytes: start,
    };
    for c in text[start..].chars() {
        if c == '/' {
            break;
        }
        end.letters += 1;
        end.bytes += c.len_utf8();
        is_near = is_near && matcher.advance::<2>(&mut state, c);
        if is_near {
            states.push(state);
        } else if end.letters >= states.len() + list.most_stripped {
            return None;
        }
    }
    Some(end)
}
