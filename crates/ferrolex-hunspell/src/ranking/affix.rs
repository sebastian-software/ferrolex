//! Single-affix expansion for the UTF-8 benchmark dictionaries. The index
//! proposes spellings. Hunspell itself checks their derivation.
use super::beginnings::{Beginning, Match, PREFIX};
use super::common::{Matcher, State};
use super::engine::HunspellDictionary;
use super::search::Restricted;
use super::{Condition, Result};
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

/// The flags that restrict entries and rules.
struct Flags<'a> {
    /// Those that must not be used for suggestions.
    blocked: Vec<&'a str>,
    only_in_compound: Option<&'a str>,
}

impl<'a> Flags<'a> {
    fn new(aff: &'a str) -> Result<Self> {
        let mut result = Self {
            blocked: Vec::new(),
            only_in_compound: None,
        };
        for line in aff.lines() {
            let mut fields = line.split_whitespace();
            match fields.next() {
                Some("FLAG") if fields.clone().next() == Some("UTF-8") => {}
                Some("FLAG" | "AF") => return Err("unsupported flag encoding or alias".into()),
                Some("NOSUGGEST" | "SUBSTANDARD" | "FORBIDDENWORD") => {
                    let flag = fields.next().ok_or("missing restriction flag")?;
                    result.blocked.push(flag);
                }
                Some("ONLYINCOMPOUND") => result.only_in_compound = fields.next(),
                _ => {}
            }
        }
        Ok(result)
    }

    fn are_blocked(&self, flags: &str) -> bool {
        self.blocked.iter().any(|flag| flags.contains(flag))
    }

    /// Whether an entry with these flags is a word outside of compounds.
    fn allow_words(&self, flags: &str) -> bool {
        self.only_in_compound
            .is_none_or(|flag| !flags.contains(flag))
    }
}

/// The rules that a flag allows, and the conditions of each of them. One is enough.
type Groups = HashMap<char, Vec<(u16, Vec<Condition>)>>;

fn read_rules<'a>(aff: &'a str, restrictions: &Flags<'_>) -> Result<(Vec<Rule<'a>>, Groups)> {
    let mut rules = Vec::new();
    let mut groups = Groups::new();
    for line in aff.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        let [kind @ ("PFX" | "SFX"), flag, strip, addition, condition, ..] = fields.as_slice()
        else {
            continue;
        };
        let (add, continuation) = addition.split_once('/').unwrap_or((addition, ""));
        let rule = Rule {
            prefix: *kind == "PFX",
            strip: literal(strip),
            stripped: literal(strip).chars().count(),
            add: literal(add),
        };
        if restrictions.are_blocked(continuation) || !rule.add.chars().all(char::is_alphabetic) {
            continue;
        }
        let condition = Condition::new(rule.prefix, rule.strip, condition);
        // Multiple conditions often generate exactly the same spelling.
        let group = groups
            .entry(flag.chars().next().ok_or("missing affix flag")?)
            .or_default();
        let is_same = |(id, _): &&mut (u16, _)| rules[usize::from(*id)] == rule;
        if let Some((_, conditions)) = group.iter_mut().find(is_same) {
            conditions.push(condition);
        } else {
            group.push((u16::try_from(rules.len())?, vec![condition]));
            rules.push(rule);
        }
    }
    Ok((rules, groups))
}

/// Whether a word that consists of two parts starts with this text.
fn starts_with((first, second): (&str, &str), text: &str) -> bool {
    first.starts_with(text)
        || text
            .strip_prefix(first)
            .is_some_and(|rest| second.starts_with(rest))
}

/// The numbers of the rule lists, first of those that can change the beginnings of the
/// entries, then of those that keep them.
type KnownLists = [FxHashMap<Box<[u16]>, u32>; 2];

impl<'a> Affixes<'a> {
    /// Also returns the beginnings of the forms.
    pub(super) fn new(aff: &'a str, dic: &'a str) -> Result<(Self, Vec<Beginning>)> {
        let restrictions = Flags::new(aff)?;
        let (rules, groups) = read_rules(aff, &restrictions)?;
        // With one of them, a form can also be correct because of a prefix and a suffix.
        let prefixes: Vec<_> = rules
            .iter()
            .filter(|rule| rule.prefix && !rule.add.is_empty())
            .map(|rule| rule.add)
            .collect();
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
        let (mut kept, mut changed, mut letters) = (Vec::new(), Vec::new(), Vec::new());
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
            if restrictions.are_blocked(flags) || !stem.chars().all(char::is_alphabetic) {
                continue;
            }
            let is_word = restrictions.allow_words(flags);
            let start = u32::try_from(stem.as_ptr() as usize - dic.as_ptr() as usize)?;
            letters.clear();
            letters.extend(stem.chars());
            kept.clear();
            changed.clear();
            for flag in flags.chars() {
                let Some(group) = groups.get(&flag) else {
                    continue;
                };
                remaining = remaining
                    .checked_sub(group.len())
                    .ok_or("too many affix expansions")?;
                for &(id, ref conditions) in group {
                    let rule = result.rules[usize::from(id)];
                    let Some((first, second)) = rule.apply(stem) else {
                        continue;
                    };
                    let rest = letters.len() - rule.stripped;
                    if rest + added[usize::from(id)] > MAX_FORM {
                        continue;
                    }
                    let unchanged = if rule.prefix {
                        &letters[rule.stripped..]
                    } else {
                        &letters[..rest]
                    };
                    // Otherwise, only a coincidence can make the form correct.
                    let is_met = |condition: &Condition| condition.accepts(unchanged);
                    let is_form = is_word && conditions.iter().any(is_met);
                    if !is_form && !prefixes.iter().any(|add| starts_with((first, second), add)) {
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
    let mut text = String::new();
    forms.retain(|word| {
        !restricted.contains(word)
            && derivations.is_form(word, |stem| {
                text.clear();
                text.extend(stem);
                !restricted.contains(&text)
            })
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

#[cfg(test)]
mod tests {
    use super::starts_with;

    #[test]
    fn texts_can_end_in_both_parts_of_a_word() {
        for (text, expected) in [
            ("", true),
            ("un", true),
            ("ung", true),
            ("unge", true),
            ("ungern", true),
            ("unger ", false),
            ("ungerne", false),
            ("ur", false),
            ("ge", false),
        ] {
            assert_eq!(starts_with(("ung", "ern"), text), expected, "{text}");
        }
    }
}
