//! Quick rejection of texts that no word ends with.

use rustc_hash::{FxHashMap, FxHashSet};

use crate::compound_rule::CompoundRule;
use crate::dictionary::{Dictionary, StripId};
use crate::flags::Flag;
use crate::hash_filter::HashFilter;
use crate::root_filter::{Place, SuffixSearch, for_each_suffix};
use crate::word_storage::{EndingHash, WordHash};

/// Knows how the accepted words can end. An edit leaves everything after it alone,
/// so an impossible ending rules out all edits before it at once.
///
/// It accepts some impossible texts, but never rejects a possible one. Lucene has
/// nothing like it and checks every candidate.
#[derive(Debug)]
pub(crate) struct WordEndings {
    /// The endings of the dictionary entries.
    entries: HashFilter,
    /// The strip texts of the prefixes by the endings of the prefix texts.
    prefixes: FxHashMap<WordHash, Vec<StripId>>,
    max_prefix_length: usize,
}

impl WordEndings {
    /// Returns nothing if a word can be put together in ways that are not covered:
    /// with several prefixes, without any character of the entry, or with other
    /// characters at the boundaries of a compound.
    pub(crate) fn new(dictionary: &Dictionary) -> Option<Self> {
        let directives = &dictionary.directives;
        if directives.complex_prefixes
            || directives.full_strip
            || directives.simplified_triple
            || !dictionary.compound_replacement_starts.is_empty()
        {
            return None;
        }
        // Only the last part of a COMPOUNDRULE compound may be without a digit.
        // A text without digits is then an ending of that part alone.
        let inner_flags: FxHashSet<Flag> = directives
            .compound_rules
            .iter()
            .flatten()
            .flat_map(CompoundRule::inner_flags)
            .collect();
        let mut known_sets = FxHashMap::default();
        let mut is_inner_part = |flag_set| {
            !inner_flags.is_empty()
                && *known_sets.entry(flag_set).or_insert_with(|| {
                    let mut flags = dictionary.flag_lookup.flags(flag_set).iter();
                    flags.any(|flag| inner_flags.contains(flag))
                })
        };
        let mut hashes = FxHashSet::default();
        dictionary
            .words
            .process_words(1, usize::MAX, false, |entry| {
                if !entry.root.last().is_some_and(char::is_ascii_digit)
                    && entry.forms.iter().any(|form| is_inner_part(form.flag_set))
                {
                    return Err(());
                }
                hashes.extend(endings(entry.root).map(|(_, hash)| hash));
                Ok(())
            })
            .ok()?;

        let mut prefixes: FxHashMap<WordHash, Vec<StripId>> = FxHashMap::default();
        let mut max_prefix_length = 0;
        dictionary.prefixes.for_each(|text, affixes| {
            max_prefix_length = max_prefix_length.max(text.len());
            for (_, hash) in endings(text) {
                let strips = prefixes.entry(hash).or_default();
                for &affix in affixes {
                    let strip = dictionary.affix(affix).strip;
                    if !strips.contains(&strip) {
                        strips.push(strip);
                    }
                }
            }
        });
        Some(Self {
            entries: HashFilter::new(hashes.iter().copied()),
            prefixes,
            max_prefix_length,
        })
    }

    /// Whether a word or a part of a compound with flags can end with the text.
    pub(crate) fn might_end_with(&self, dictionary: &Dictionary, text: &[char]) -> bool {
        // Digits can belong to several parts of a COMPOUNDRULE compound.
        if dictionary.directives.compound_rules.is_some() && text.iter().any(char::is_ascii_digit) {
            return true;
        }
        if self.is_ending(dictionary, text, true) {
            return true;
        }
        // The text can also begin within a prefix. Then the rest is the whole stem.
        let place = Place::alone(dictionary);
        let mut hash = WordHash::default();
        let limit = self.max_prefix_length.min(text.len().saturating_sub(1));
        (0..limit).any(|index| {
            hash = hash.followed_by(&[text[index]]);
            let Some(strips) = self.prefixes.get(&hash) else {
                return false;
            };
            let rest = &text[index + 1..];
            strips
                .iter()
                .any(|&strip| match dictionary.strip_text(strip) {
                    [] => place.might_be_stem(rest, true),
                    strip => place.might_be_stem(&[strip, rest].concat(), true),
                })
        })
    }

    /// Whether the text can be the ending of an entry with up to two suffixes, or
    /// with only one if the outer suffix was already removed.
    fn is_ending(&self, dictionary: &Dictionary, text: &[char], is_outer: bool) -> bool {
        let hash = WordHash::of(text);
        if self.entries.might_contain(hash) {
            return true;
        }
        let end = for_each_suffix(dictionary, text, hash, false, |length, hash, group| {
            group.strips.iter().any(|&strip| {
                let strip = dictionary.strip_text(strip);
                self.entries.might_contain(hash.followed_by(strip))
                    || is_outer
                        && group.has_second_stage
                        && self.is_ending(dictionary, &[&text[..length], strip].concat(), false)
            })
        });
        // The text may be nothing but the ending of a suffix.
        matches!(end, SuffixSearch::Found | SuffixSearch::InsideSuffix)
    }
}

/// The lengths and hashes of all endings of the text, except for the empty one.
fn endings(text: &[char]) -> impl Iterator<Item = (usize, WordHash)> {
    let mut ending = EndingHash::EMPTY;
    text.iter().rev().zip(1..).map(move |(&c, length)| {
        ending = ending.preceded_by(c);
        (length, WordHash::default().joined_with(ending))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hunspell::Hunspell;
    use crate::loading::{ImportOptions, load};

    fn dictionary(affix: &str, words: &str) -> Dictionary {
        let words = format!("9\n{words}");
        load(
            affix.as_bytes(),
            &[words.as_bytes()],
            ImportOptions::default(),
        )
        .unwrap()
    }

    fn longest_ending(dictionary: &Dictionary, word: &str) -> usize {
        let endings = WordEndings::new(dictionary).expect("the directives are covered");
        let speller = Hunspell::new(dictionary);
        let (tail, _) =
            crate::edit_filter::longest_ending(&speller, &crate::to_chars(word), &endings).unwrap();
        tail
    }

    #[test]
    fn knows_where_an_error_ends() {
        let dictionary = dictionary(
            "SET UTF-8\nPFX P Y 1\nPFX P k unver k\nSFX S Y 1\nSFX S en est/T en\n\
             SFX T Y 1\nSFX T 0 t .\n",
            "kaufen/PS\n",
        );
        for (word, expected) in [
            ("unveraufestt", 0),
            ("kaufen", 0),
            ("kqufen", 2),
            ("kaufxst", 5),
            ("unvxraufen", 4),
            ("kaufenx", 7),
        ] {
            assert_eq!(longest_ending(&dictionary, word), expected, "{word}");
        }
    }

    #[test]
    fn joins_the_parts_of_compounds() {
        let dictionary = dictionary(
            "COMPOUNDBEGIN B\nCOMPOUNDMIDDLE M\nCOMPOUNDEND E\nCOMPOUNDMIN 2\n",
            "sun/B\nbeam/M\nlight/E\n",
        );
        for (word, expected) in [
            ("sunbeamlight", 0),
            ("sxnbeamlight", 2),
            ("sunbxamlight", 5),
            ("sunbeamxight", 8),
            ("sunlightbeam", 8),
        ] {
            assert_eq!(longest_ending(&dictionary, word), expected, "{word}");
        }
    }

    #[test]
    fn is_not_available_for_words_with_other_boundaries() {
        for directives in [
            "COMPLEXPREFIXES\n",
            "FULLSTRIP\n",
            "SIMPLIFIEDTRIPLE\n",
            "CHECKCOMPOUNDPATTERN 1\nCHECKCOMPOUNDPATTERN a b c\n",
            "COMPOUNDRULE 1\nCOMPOUNDRULE AB\n",
        ] {
            let dictionary = dictionary(directives, "word/A\nend/B\n");
            assert!(WordEndings::new(&dictionary).is_none(), "{directives}");
        }
        // English ordinals only combine numbers with a last part.
        let rules = "COMPOUNDMIN 1\nCOMPOUNDRULE 1\nCOMPOUNDRULE A*B\n";
        let dictionary = dictionary(rules, "1/A\n2/A\n1st/B\nword\n");
        assert_eq!(longest_ending(&dictionary, "2121st"), 0);
        assert_eq!(longest_ending(&dictionary, "wxrd"), 2);
    }
}
