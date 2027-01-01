//! Quick rejection of texts that no word starts with.

mod next_chars;
mod next_letters;

pub(crate) use next_chars::NextChars;
use next_letters::{Classes, NextLetters};

use std::collections::BTreeSet;
use std::convert::Infallible;
use std::ops::Bound::{Included, Unbounded};

use rustc_hash::{FxHashMap, FxHashSet};

use crate::affix_trie::AffixNode;
use crate::compound_rule::CompoundRule;
use crate::dictionary::{AffixId, Dictionary};
use crate::flags::Flag;
use crate::hash_filter::HashFilter;
use crate::part_roots::PartRoots;
use crate::ranking::background;
use crate::timeout::{Checked, TimeLimit, spend};
use crate::word_storage::{EndingHash, WordHash};

/// The most characters that all suffixes together can usually have. Korean has 700,000,
/// and most other languages have less than 50,000.
const MAX_SUFFIX_CHARS: usize = 2_000_000;

/// Knows how the accepted words can begin, so that the search for corrections can
/// skip all candidates with an impossible beginning.
///
/// It accepts some impossible texts, but never rejects a possible one. Lucene has
/// nothing like it and checks every candidate.
#[derive(Debug)]
pub(crate) struct WordBeginnings {
    /// The beginnings of the dictionary entries.
    entries: HashFilter,
    /// The beginnings of the texts of suffixes.
    suffixes: HashFilter,
    /// The same for the suffixes that can follow another one.
    outer_suffixes: HashFilter,
    max_suffix_length: usize,
    /// The first five characters of the entries that `COMPOUNDRULE` combines with others.
    compound_starts: BTreeSet<Vec<char>>,
    /// The classes of the letters in the following tables, and in the prefixes.
    classes: Classes,
    /// Which letters can follow after the beginning of an entry or suffix.
    entry_letters: NextLetters,
    suffix_letters: NextLetters,
    outer_suffix_letters: NextLetters,
}

impl WordBeginnings {
    /// How much of the entries for `COMPOUNDRULE` is known.
    const RULE_LENGTH: usize = 5;

    /// Flag-based compounds need a separate check for part boundaries. Only pay
    /// for it when MAP can generate a large number of candidates. A simplified
    /// triple or a replacement pattern can change the text across a boundary.
    pub(crate) fn new(dictionary: &Dictionary) -> Option<Self> {
        let directives = &dictionary.directives;
        if directives.complex_prefixes
            || (directives.have_compound_flags()
                && (directives.map_table.is_empty() || directives.simplified_triple))
        {
            return None;
        }
        let has_long_suffixes = dictionary.suffixes.total_text_length() > MAX_SUFFIX_CHARS;
        let is_essential = !directives.map_table.is_empty() && directives.compound_rules.is_none();
        if has_long_suffixes && !is_essential {
            return None;
        }
        let mut suffixes = Vec::new();
        let mut outer_suffixes = Vec::new();
        let mut max_suffix_length = 0;
        dictionary.suffixes.for_each(|reversed, affixes| {
            max_suffix_length = max_suffix_length.max(reversed.len());
            let mut hash = WordHash::default();
            let pairs = reversed.iter().rev().map(|&c| {
                let before = hash;
                hash = hash.followed_by(&[c]);
                (before, c)
            });
            let first = suffixes.len();
            suffixes.extend(pairs);
            let is_outer = |&affix: &AffixId| dictionary.affix(affix).has_second_stage;
            if affixes.iter().any(is_outer) {
                outer_suffixes.extend_from_slice(&suffixes[first..]);
            }
        });
        let entries = dictionary.words.beginnings();
        let classes = Classes::new(entries.iter().map(|&(_, c)| c));
        let filter = |pairs: &[(WordHash, char)]| {
            HashFilter::new(pairs.iter().map(|&(before, c)| before.followed_by(&[c])))
        };
        Some(Self {
            entries: filter(&entries),
            suffixes: filter(&suffixes),
            outer_suffixes: filter(&outer_suffixes),
            max_suffix_length,
            compound_starts: compound_starts(dictionary),
            entry_letters: NextLetters::new(&classes, &entries),
            suffix_letters: NextLetters::new(&classes, &suffixes),
            outer_suffix_letters: NextLetters::new(&classes, &outer_suffixes),
            classes,
        })
    }

    /// Whether a single part or a COMPOUNDRULE compound can start with the text.
    pub(crate) fn might_start_with(
        &self,
        dictionary: &Dictionary,
        text: &[char],
        time_limit: Option<&TimeLimit>,
    ) -> Checked<bool> {
        // A replacement may change both sides of a compound boundary.
        // Fall back to the full check only when its first character occurs.
        if text
            .iter()
            .any(|c| dictionary.compound_replacement_starts.contains(c))
        {
            return Ok(true);
        }
        // A short entry may already end within the text, or the text
        // may still be a prefix of a longer entry.
        let prefix = &text[..text.len().min(Self::RULE_LENGTH)];
        if (!self.compound_starts.is_empty()
            && ((1..prefix.len()).any(|n| self.compound_starts.contains(&prefix[..n]))
                || self.begins_compound_rule(prefix)))
            || self.might_be_stem(text, time_limit)?
        {
            return Ok(true);
        }
        let trie = &dictionary.prefixes;
        let mut node = AffixNode::ROOT;
        let mut rest = text;
        loop {
            for &strip in trie.group(node).map_or(&[][..], |group| group.strips) {
                // The unmodified text already failed the stem check above.
                if rest.len() == text.len() && dictionary.strip_text(strip).is_empty() {
                    continue;
                }
                // A suffix can begin within the restored text.
                let might_be_stem = match dictionary.strip_text(strip) {
                    [] => self.might_be_stem(rest, time_limit)?,
                    strip => self.might_be_stem(&[strip, rest].concat(), time_limit)?,
                };
                if might_be_stem {
                    return Ok(true);
                }
            }
            let Some((&c, after)) = rest.split_first() else {
                // The text is the beginning of a prefix.
                return Ok(true);
            };
            let Some(next) = trie.next(node, c) else {
                return Ok(false);
            };
            node = next;
            rest = after;
        }
    }

    /// Whether an entry can begin with a text that has this hash.
    pub(crate) fn might_begin_entry(&self, hash: WordHash) -> bool {
        // Nothing is known about the empty text.
        hash == WordHash::default() || self.entries.might_contain(hash)
    }

    /// Whether an entry that `COMPOUNDRULE` combines with others begins with the text,
    /// of which only the first five characters matter.
    fn begins_compound_rule(&self, text: &[char]) -> bool {
        let text = &text[..text.len().min(Self::RULE_LENGTH)];
        self.compound_starts
            .range::<[char], _>((Included(text), Unbounded))
            .next()
            .is_some_and(|entry| entry.starts_with(text))
    }

    /// Whether the text can be the beginning of a dictionary entry, followed by the
    /// beginning of a suffix.
    fn might_be_stem(&self, text: &[char], time_limit: Option<&TimeLimit>) -> Checked<bool> {
        spend(time_limit, text.len())?;
        let mut hash = WordHash::default();
        let entry_length = text
            .iter()
            .position(|&c| {
                hash = hash.followed_by(&[c]);
                !self.entries.might_contain(hash)
            })
            .unwrap_or(text.len());
        if entry_length == text.len() {
            return Ok(true);
        }
        let is_suffix =
            |(start, suffix)| start <= entry_length && self.suffixes.might_contain(suffix);
        for (start, suffix) in self.endings(text) {
            if is_suffix((start, suffix)) {
                return Ok(true);
            }
            if self.outer_suffixes.might_contain(suffix) {
                spend(time_limit, start.min(self.max_suffix_length))?;
                if self.endings(&text[..start]).any(is_suffix) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// The hashes of the last characters of the text, as many as suffixes can have,
    /// and where they start.
    fn endings(&self, text: &[char]) -> impl Iterator<Item = (usize, WordHash)> {
        let shortest = text.len().saturating_sub(self.max_suffix_length);
        let mut ending = EndingHash::EMPTY;
        (shortest..text.len()).rev().map(move |start| {
            ending = ending.preceded_by(text[start]);
            (start, WordHash::default().joined_with(ending))
        })
    }
}

/// The first five characters of the entries with a flag that a compound rule uses.
fn compound_starts(dictionary: &Dictionary) -> BTreeSet<Vec<char>> {
    let mut starts = BTreeSet::new();
    let Some(rules) = &dictionary.directives.compound_rules else {
        return starts;
    };
    let rule_flags: FxHashSet<Flag> = rules.iter().flat_map(CompoundRule::flags).collect();
    // Many entries can share a large set of flags.
    let mut known_sets = FxHashMap::default();
    let mut forms_compounds = |flag_set| {
        *known_sets.entry(flag_set).or_insert_with(|| {
            let mut flags = dictionary.flag_lookup.flags(flag_set).iter();
            flags.any(|flag| rule_flags.contains(flag))
        })
    };
    let Ok(()) = dictionary
        .words
        .process_words(1, usize::MAX, false, |entry| {
            if entry
                .forms
                .iter()
                .any(|form| forms_compounds(form.flag_set))
            {
                starts.insert(
                    entry.root[..entry.root.len().min(WordBeginnings::RULE_LENGTH)].to_vec(),
                );
            }
            Ok::<_, Infallible>(())
        });
    starts
}

/// Conservative starts of compounds. A miss rules out every split at once. Hits
/// still go through the ordinary stem and boundary checks.
#[derive(Debug)]
pub(crate) struct CompoundStarts {
    /// The beginnings of the first parts of flag-based compounds, if they are known.
    parts: Option<HashFilter>,
    /// The first characters of the entries that another part can follow according to
    /// `COMPOUNDRULE`. For English ordinals, these are the digits.
    rule_initials: BTreeSet<char>,
    /// The entries for the parts of flag-based compounds.
    roots: Option<PartRoots>,
}

impl CompoundStarts {
    const LIMIT: usize = 8;

    pub(crate) fn new(dictionary: &Dictionary, use_threads: bool) -> Self {
        // Each of them goes through all entries.
        std::thread::scope(|scope| {
            let parts = background(scope, use_threads, || Self::parts(dictionary));
            let roots = background(scope, use_threads, || PartRoots::new(dictionary));
            Self {
                rule_initials: Self::rule_initials(dictionary),
                parts: parts(),
                roots: roots(),
            }
        })
    }

    fn rule_initials(dictionary: &Dictionary) -> BTreeSet<char> {
        let mut initials = BTreeSet::new();
        let Some(rules) = &dictionary.directives.compound_rules else {
            return initials;
        };
        let inner: FxHashSet<Flag> = rules.iter().flat_map(CompoundRule::inner_flags).collect();
        let Ok(()) = dictionary
            .words
            .process_words(1, usize::MAX, false, |entry| {
                let is_inner = |flag_set| {
                    let mut flags = dictionary.flag_lookup.flags(flag_set).iter();
                    flags.any(|flag| inner.contains(flag))
                };
                if !initials.contains(&entry.root[0])
                    && entry.forms.iter().any(|form| is_inner(form.flag_set))
                {
                    initials.insert(entry.root[0]);
                }
                Ok::<_, Infallible>(())
            });
        initials
    }

    fn parts(dictionary: &Dictionary) -> Option<HashFilter> {
        let d = &dictionary.directives;
        if !d.have_compound_flags()
            || d.complex_prefixes
            || d.simplified_triple
            || d.full_strip
            || !dictionary.compound_replacement_starts.is_empty()
        {
            return None;
        }
        // An internal suffix needs COMPOUNDPERMITFLAG. Keep only the part
        // of each root guaranteed to survive any such single suffix.
        let mut strips = FxHashMap::default();
        let mut chained = false;
        dictionary.suffixes.for_each(|_, ids| {
            for &id in ids {
                let rule = dictionary.affix(id);
                if rule
                    .special_flags
                    .contains(crate::flags::SpecialFlag::CompoundPermit)
                {
                    chained |= rule.has_second_stage;
                    let length = dictionary.strip(rule).len();
                    let strip = strips.entry(rule.flag).or_insert(0);
                    *strip = length.max(*strip);
                }
            }
        });
        if chained {
            return None;
        }

        // Nonempty prefixes bypass the filter at query time. Empty prefixes
        // must preserve the text and cannot license an otherwise absent suffix.
        let mut eligible = Vec::new();
        eligible.extend(d.compound_begin);
        eligible.extend(d.compound_flag);
        for &id in dictionary.prefixes.affixes(AffixNode::ROOT) {
            let rule = dictionary.affix(id);
            if !dictionary.strip(rule).is_empty()
                || dictionary.has_flag(rule.append, rule.flag)
                || dictionary
                    .flag_lookup
                    .flags(rule.append)
                    .iter()
                    .any(|f| strips.contains_key(f))
            {
                return None;
            }
            eligible.push(rule.flag);
        }

        for flag in eligible {
            strips.entry(flag).or_insert(0);
        }

        let mut known = FxHashMap::default();
        let mut hashes = Vec::new();
        let Ok(()) = dictionary
            .words
            .process_words(1, usize::MAX, false, |entry| {
                let removed = entry
                    .forms
                    .iter()
                    .filter_map(|form| {
                        *known.entry(form.flag_set).or_insert_with(|| {
                            dictionary
                                .flag_lookup
                                .flags(form.flag_set)
                                .iter()
                                .filter_map(|flag| strips.get(flag).copied())
                                .max()
                        })
                    })
                    .max();
                if let Some(n) = removed {
                    // FULLSTRIP is disabled, so at least one root character remains.
                    let length = entry.root.len().saturating_sub(n).clamp(1, Self::LIMIT);
                    hashes.push(WordHash::of(&entry.root[..length]));
                }
                Ok::<_, Infallible>(())
            });
        Some(HashFilter::new(hashes.into_iter()))
    }

    pub(crate) fn roots(&self) -> Option<&PartRoots> {
        self.roots.as_ref()
    }

    /// Whether a compound that follows a `COMPOUNDRULE` can start like the word.
    pub(crate) fn might_start_rule(&self, word: &[char]) -> bool {
        word.first().is_some_and(|c| self.rule_initials.contains(c))
    }

    /// Whether a flag-based compound can start like the word.
    pub(crate) fn might_start(&self, dictionary: &Dictionary, word: &[char]) -> bool {
        let Some(parts) = &self.parts else {
            return true;
        };
        if word
            .first()
            .is_some_and(|&c| dictionary.prefixes.next(AffixNode::ROOT, c).is_some())
        {
            return true;
        }
        let mut hash = WordHash::default();
        word.iter().take(Self::LIMIT).any(|&c| {
            hash = hash.followed_by(&[c]);
            parts.might_contain(hash)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hunspell::Hunspell;
    use crate::loading::{ImportOptions, load};

    fn beginnings(affix: &str, words: &str) -> (Dictionary, Option<WordBeginnings>) {
        let words = format!("9\n{words}");
        let dictionary = load(
            affix.as_bytes(),
            &[words.as_bytes()],
            ImportOptions::default(),
        )
        .unwrap();
        let beginnings = WordBeginnings::new(&dictionary);
        (dictionary, beginnings)
    }

    #[test]
    fn compound_starts_keep_bare_prefixed_and_suffix_licensed_parts() {
        let affix = "SET UTF-8\nCOMPOUNDBEGIN B\nCOMPOUNDEND E\nCOMPOUNDPERMITFLAG C\n\
                     COMPOUNDMIN 2\nMAP 1\nMAP ab\nPFX P Y 1\nPFX P 0 re .\n\
                     SFX S Y 1\nSFX S y ies/CB y\n";
        let (dictionary, beginnings) =
            beginnings(affix, "sun/B\nplay/BP\nberry/S\nlight/E\nabcdefghij/B\n");
        let filter = CompoundStarts::new(&dictionary, false);
        let plain = Hunspell::new(&dictionary);
        let fast = Hunspell::for_batch(&dictionary, Some(&filter));
        for text in ["sunlight", "replaylight", "berrieslight", "abcdefghijlight"] {
            let word = crate::to_chars(text);
            assert!(plain.spell(&word).unwrap(), "{text}");
            assert!(fast.spell(&word).unwrap(), "{text}");
            assert!(
                fast.might_start_compound(&word, beginnings.as_ref().unwrap())
                    .unwrap()
            );
        }
        let impossible = crate::to_chars("zzzlight");
        assert!(!filter.might_start(&dictionary, &impossible));
        assert!(!fast.spell(&impossible).unwrap());
    }

    #[test]
    fn suffixes_can_begin_within_the_text_that_a_prefix_replaced() {
        let affix = "PFX P Y 1\nPFX P ab x ab\nSFX S Y 1\nSFX S 0 bc .\n";
        let (dictionary, beginnings) = beginnings(affix, "a/PS\n");
        let beginnings = beginnings.unwrap();
        let accepted = crate::to_chars("xc");
        assert_eq!(Hunspell::new(&dictionary).check_word(&accepted), Ok(true));
        assert!(beginnings.might_begin_entry(WordHash::default()));
        let word = crate::to_chars("xd");
        let next = NextChars::new(&dictionary, &beginnings, None, &word, &[0]).unwrap();
        assert_eq!(next.might_follow(1, 'c'), Ok(true));
        assert_eq!(next.might_follow(1, 'a'), Ok(false));
    }

    #[test]
    fn next_characters_match_fresh_checks_at_all_positions() {
        let (dictionary, beginnings) = beginnings(
            "SET UTF-8\nCOMPOUNDBEGIN B\nCOMPOUNDMIDDLE M\nCOMPOUNDEND E\nCOMPOUNDMIN 2\nMAP 1\nMAP ab\n",
            "sun/B\nbeam/M\nlight/E\n",
        );
        let beginnings = beginnings.unwrap();
        let checker = Hunspell::for_batch(&dictionary, None);
        let word = crate::to_chars("sunbeamlight");
        let next = NextChars::new(&dictionary, &beginnings, None, &word, &[0, 3, 7]).unwrap();
        for position in 0..=word.len() {
            for letter in ['z', 'b', 'l', 't'] {
                let text = [&word[..position], &[letter]].concat();
                let expected = beginnings
                    .might_start_with(&dictionary, &text, None)
                    .unwrap()
                    || checker.might_start_compound(&text, &beginnings).unwrap();
                assert_eq!(
                    next.might_follow(position, letter),
                    Ok(expected),
                    "{text:?}"
                );
            }
        }
        assert_eq!(next.might_follow(7, 'l'), Ok(true));
        assert_eq!(next.might_follow(7, 'z'), Ok(false));
    }

    #[test]
    fn compound_starts_skip_boundary_changes_and_chained_affixes() {
        for rules in [
            "SIMPLIFIEDTRIPLE\n",
            "FULLSTRIP\n",
            "COMPLEXPREFIXES\n",
            "CHECKCOMPOUNDPATTERN 1\nCHECKCOMPOUNDPATTERN a b c\n",
            "PFX P Y 1\nPFX P x 0 .\n",
            "SFX S Y 1\nSFX S 0 s/C .\nSFX T Y 1\nSFX T 0 t/SC .\n",
            "PFX P Y 1\nPFX P 0 0/S .\nSFX S Y 1\nSFX S 0 s/C .\n",
        ] {
            let affix = format!("COMPOUNDFLAG B\nCOMPOUNDPERMITFLAG C\n{rules}");
            let (dictionary, _) = beginnings(&affix, "word/B\n");
            assert!(
                CompoundStarts::new(&dictionary, false).parts.is_none(),
                "{rules}"
            );
        }
    }

    #[test]
    fn knows_entries_with_affixes() {
        let affix = "SET UTF-8\nPFX P Y 1\nPFX P k unver k\nSFX S Y 1\nSFX S en est en\n";
        let (dictionary, beginnings) = beginnings(affix, "kaufen/PS\nab\n");
        let beginnings = beginnings.unwrap();
        for word in ["kaufen", "kaufest", "unveraufen", "unveraufest", "ab"] {
            let word: Vec<char> = word.chars().collect();
            for length in 0..=word.len() {
                assert!(
                    beginnings
                        .might_start_with(&dictionary, &word[..length], None)
                        .unwrap()
                );
            }
        }
        for text in ["x", "kx", "ux", "kaufx", "unverkx", "abc"] {
            let text: Vec<char> = text.chars().collect();
            assert!(
                !beginnings
                    .might_start_with(&dictionary, &text, None)
                    .unwrap(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn knows_nested_suffixes() {
        let affix = "SFX S Y 1\nSFX S 0 ing/T .\nSFX T Y 1\nSFX T g kly g\n";
        let (dictionary, beginnings) = beginnings(affix, "will/S\n");
        let beginnings = beginnings.unwrap();
        let word: Vec<char> = "willinkly".chars().collect();
        for length in 0..=word.len() {
            assert!(
                beginnings
                    .might_start_with(&dictionary, &word[..length], None)
                    .unwrap()
            );
        }
        let text: Vec<char> = "willklyi".chars().collect();
        assert!(
            !beginnings
                .might_start_with(&dictionary, &text, None)
                .unwrap()
        );
    }

    #[test]
    fn a_suffix_can_begin_in_the_text_that_a_prefix_has_replaced() {
        let affix = "PFX P Y 1\nPFX P za qr za\nSFX S Y 1\nSFX S 0 abc .\n";
        let (dictionary, beginnings) = beginnings(affix, "z/PS\n");
        let word: Vec<char> = "qrbc".chars().collect();
        assert!(Hunspell::new(&dictionary).check_word(&word).unwrap());
        for length in 0..=word.len() {
            assert!(
                beginnings
                    .as_ref()
                    .unwrap()
                    .might_start_with(&dictionary, &word[..length], None)
                    .unwrap()
            );
        }
    }

    #[test]
    fn repeated_prefixes_keep_distinct_strips_and_suffix_roots() {
        use std::fmt::Write;
        let mut affix = String::from("SFX S Y 1\nSFX S 0 s .\n");
        for flag in 'A'..='G' {
            writeln!(affix, "PFX {flag} Y 1\nPFX {flag} z re z").unwrap();
        }
        affix.push_str("PFX H Y 1\nPFX H b re b\n");
        let (dictionary, _) = beginnings(&affix, "book/HS\n");
        for word in ["reook", "reooks"] {
            let text: Vec<char> = word.chars().collect();
            assert!(Hunspell::new(&dictionary).check_word(&text).unwrap());
        }
    }

    #[test]
    fn knows_the_compounds_of_rules() {
        let affix = "COMPOUNDMIN 1\nCOMPOUNDRULE 1\nCOMPOUNDRULE D*T\n";
        let (dictionary, beginnings) = beginnings(affix, "1/D\n2/D\nabcdef/D\nth/T\nfoo/X\n");
        let beginnings = beginnings.unwrap();
        let might_start_with = |text: &str| {
            let text: Vec<char> = text.chars().collect();
            beginnings
                .might_start_with(&dictionary, &text, None)
                .unwrap()
        };
        assert!(might_start_with("211t"));
        assert!(might_start_with("abc"));
        assert!(might_start_with("abcdefth"));
        assert!(!might_start_with("ax"));
        assert!(might_start_with("fo"));
        assert!(!might_start_with("fth"));
    }

    #[test]
    fn does_not_support_too_many_long_suffixes() {
        let suffixes = |count: usize| {
            let rules: Vec<String> = (0..count)
                .map(|number| format!("SFX S 0 {number:04}q ."))
                .collect();
            let (long, rules) = ("v".repeat(200), rules.join("\n"));
            format!("ICONV 1\nICONV q {long}\nSFX S Y {count}\n{rules}\n")
        };
        assert!(beginnings(&suffixes(9_000), "ab/S\n").1.is_some());
        assert!(beginnings(&suffixes(10_000), "ab/S\n").1.is_none());
        let with_map = format!("{}MAP 1\nMAP ae\n", suffixes(10_000));
        assert!(beginnings(&with_map, "ab/S\n").1.is_some());
        let with_compounds = format!("{with_map}COMPOUNDRULE 1\nCOMPOUNDRULE CD\n");
        assert!(beginnings(&with_compounds, "ab/S\n").1.is_none());
    }

    #[test]
    fn skips_compound_filter_without_map_or_with_boundary_changes() {
        let affix = "MAP 1\nMAP ab\nCOMPOUNDFLAG C\nSIMPLIFIEDTRIPLE\n";
        assert!(beginnings(affix, "ab/C\n").1.is_none());
        let affix =
            "MAP 1\nMAP ab\nCOMPOUNDFLAG C\nCHECKCOMPOUNDPATTERN 1\nCHECKCOMPOUNDPATTERN a b c\n";
        let (dictionary, filter) = beginnings(affix, "ab/C\n");
        let filter = filter.unwrap();
        assert!(
            filter
                .might_start_with(&dictionary, &['c', 'z'], None)
                .unwrap()
        );
        assert!(
            !filter
                .might_start_with(&dictionary, &['z', 'z'], None)
                .unwrap()
        );
        assert!(beginnings("COMPOUNDFLAG C\n", "ab/C\n").1.is_none());
    }
}
