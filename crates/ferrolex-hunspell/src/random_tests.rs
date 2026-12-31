//! Tests with small random dictionaries.
//!
//! Lucene does not have the shortcuts that ferrolex takes to be faster. They must not
//! change any result.

use proptest::prelude::*;

use crate::dictionary::Dictionary;
use crate::edit_filter::{EditFilter, longest_ending};
use crate::explanation::Derivations;
use crate::hunspell::Hunspell;
use crate::loading::{ImportOptions, load};
use crate::part_roots::PartRoots;
use crate::root_filter::{Place, RootsAround};
use crate::suggester::{Suggester, SuggesterCache};
use crate::word_beginnings::WordBeginnings;
use crate::word_context::WordContext;
use crate::word_storage::common_prefix;

/// Affix rules with few letters and flags, so that they often apply together.
fn affix_rules() -> impl Strategy<Value = String> {
    let rule = ("0|[ab]{1,2}", "0|[ab]{1,3}", "[A-D]{0,2}")
        .prop_map(|(strip, text, flags)| format!("{strip} {text}/{flags} ."));
    let affix = ("PFX|SFX", prop::collection::vec(rule, 1..4));
    prop::collection::vec(affix, 4).prop_map(|affixes| {
        let mut lines = Vec::new();
        for (flag, (kind, rules)) in ('A'..).zip(affixes) {
            lines.push(format!("{kind} {flag} Y {}", rules.len()));
            lines.extend(rules.iter().map(|rule| format!("{kind} {flag} {rule}")));
        }
        lines.join("\n") + "\n"
    })
}

fn load_dictionary(affix: &str, entries: &[String]) -> Dictionary {
    let words = format!("{}\n{}\n", entries.len(), entries.join("\n"));
    load(
        affix.as_bytes(),
        &[words.as_bytes()],
        ImportOptions::default(),
    )
    .expect("the files are valid")
}

/// All words with two letters and at most seven of them.
fn all_words([first, second]: [char; 2]) -> impl Iterator<Item = Vec<char>> {
    (1..=7).flat_map(move |length| {
        (0_u32..1 << length).map(move |number| {
            (0..length)
                .map(|bit| {
                    if number >> bit & 1 == 0 {
                        first
                    } else {
                        second
                    }
                })
                .collect()
        })
    })
}

/// Directives that decide which shortcuts are possible.
const WORD_FORMATION: &str = "\
    (FULLSTRIP\n|COMPLEXPREFIXES\n|SIMPLIFIEDTRIPLE\n|CIRCUMFIX D\n|NEEDAFFIX C\n)?\
    (COMPOUNDFLAG A\nCOMPOUNDMIN 1\n\
    |COMPOUNDBEGIN A\nCOMPOUNDMIDDLE B\nCOMPOUNDEND C\nCOMPOUNDPERMITFLAG D\nCOMPOUNDMIN 1\n\
    |COMPOUNDFLAG A\nCOMPOUNDPERMITFLAG B\nCOMPOUNDMIN 2\nCHECKCOMPOUNDPATTERN 1\n\
    CHECKCOMPOUNDPATTERN a a b\n\
    |COMPOUNDRULE 2\nCOMPOUNDRULE AB\nCOMPOUNDRULE C\\*D\nCOMPOUNDMIN 1\n)?";

proptest! {
    #[test]
    fn beginnings_of_accepted_words_are_possible(
        strip in "(FULLSTRIP\n)?",
        rules in affix_rules(),
        entries in prop::collection::vec("[ab]{1,4}/[A-D]{1,4}", 1..4),
    ) {
        let dictionary = load_dictionary(&(strip + &rules), &entries);
        let beginnings = WordBeginnings::new(&dictionary).expect("there are no compounds");
        let hunspell = Hunspell::new(&dictionary);
        for word in all_words(['a', 'b']) {
            if !hunspell.check_word(&word).expect("there is no time limit") {
                continue;
            }
            for length in 0..=word.len() {
                prop_assert!(
                    beginnings.might_start_with(&dictionary, &word[..length], None).unwrap(),
                    "the first {length} characters of {word:?}"
                );
            }
        }
    }

    // These checks of impossible words must not reject anything that is correct.
    #[test]
    fn shortcuts_accept_the_same_words(
        directives in WORD_FORMATION,
        rules in affix_rules(),
        letters in prop::sample::select(vec![['a', 'b'], ['a', '1']]),
        entries in prop::collection::vec("[ab]{1,4}/[A-D]{1,4}", 1..5),
    ) {
        let entries: Vec<_> = entries
            .iter()
            .map(|entry| entry.replace('b', &letters[1].to_string()))
            .collect();
        let dictionary = load_dictionary(&(directives + &rules), &entries);
        let cache = SuggesterCache::prepared(&dictionary, false);
        let starts = cache.compound_starts();
        let hunspell = Hunspell::new(&dictionary);
        let shared = Hunspell::for_batch(&dictionary, starts);
        for word in all_words(letters) {
            let expected = hunspell.check_word(&word).expect("there is no time limit");
            let fast = Hunspell::for_batch(&dictionary, starts);
            prop_assert_eq!(fast.check_word(&word), Ok(expected), "{:?}", word);
            prop_assert_eq!(shared.check_word(&word), Ok(expected), "{:?}", word);
            if let Some(endings) = cache.endings().filter(|_| expected) {
                let ending = longest_ending(&fast, &word, endings).map(|(tail, _)| tail);
                prop_assert_eq!(ending, Ok(0), "{:?}", word);
            }
        }
    }

    // Asking for a yes or no must give the same answer as looking at the parts.
    #[test]
    fn forms_are_words_with_one_affixed_part(
        directives in WORD_FORMATION,
        cleaning in "(FORBIDDENWORD B\n)?(IGNORE 1\n|ICONV 1\nICONV 1 b\n)?",
        rules in affix_rules(),
        entries in prop::collection::vec("([aAb]{1,4}|[ab1]{1,3}|[a.]{1,3})/[A-D]{1,4}", 1..5),
        other in "[aAb]{1,3}",
        letters in prop::sample::select(vec![['a', 'b'], ['A', 'b'], ['b', '1'], ['a', '.']]),
    ) {
        let dictionary = load_dictionary(&(directives + &cleaning + &rules), &entries);
        let cache = SuggesterCache::prepared(&dictionary, false);
        let mut derivations = Derivations::new(&dictionary, cache.compound_starts());
        let accepts = |stem: &[char]| !stem.starts_with(&crate::to_chars(&other));
        for word in all_words(letters) {
            let word: String = word.into_iter().collect();
            let expected = matches!(
                derivations.parts(&word),
                [part] if !part.root.affixes.is_empty() && accepts(&part.root.word)
            );
            prop_assert_eq!(derivations.is_form(&word, accepts), expected, "{}", word);
        }
    }

    // Noting how a word was found reads the same roots in another way.
    #[test]
    fn findings_do_not_change_the_answer(
        directives in WORD_FORMATION,
        restrictions in "(FORBIDDENWORD B\n)?(KEEPCASE C\n)?(ONLYINCOMPOUND D\n)?",
        rules in affix_rules(),
        entries in prop::collection::vec("([aAb]{1,4}|[ab1]{1,3}|[a-]{1,3})/[A-D]{1,4}", 1..5),
        letters in prop::sample::select(vec![['a', 'b'], ['A', 'b'], ['b', '1'], ['a', '-']]),
    ) {
        let dictionary = load_dictionary(&(directives + &restrictions + &rules), &entries);
        let hunspell = Hunspell::new(&dictionary);
        let recording = Hunspell::new(&dictionary).recording();
        for word in all_words(letters) {
            prop_assert_eq!(hunspell.spell(&word), recording.spell(&word), "{:?}", word);
        }
    }

    // Entries can be restricted, and their spelling can change before they are looked up.
    #[test]
    fn plain_entries_are_correct(
        directives in "(NEEDAFFIX A\n)?(ONLYINCOMPOUND B\n)?(FORBIDDENWORD C\n)?(KEEPCASE D\n)?\
            (IGNORE b\n|ICONV 2\nICONV a b\nICONV b 1\n|CHECKSHARPS\n)?",
        entries in prop::collection::vec("[abABß.1-]{1,3}(/[A-E]{1,2})?", 1..8),
    ) {
        let dictionary = load_dictionary(&format!("SET UTF-8\n{directives}"), &entries);
        let hunspell = Hunspell::new(&dictionary);
        for entry in &entries {
            let entry = crate::to_chars(entry.split('/').next().unwrap_or(entry));
            for word in [
                dictionary.to_lower_case(&entry),
                dictionary.to_title_case(&entry),
                [&entry[..], &['.']].concat(),
                entry,
            ] {
                if hunspell.is_plain_entry(&word) {
                    prop_assert_eq!(hunspell.spell(&word), Ok(true), "{:?}", word);
                }
            }
        }
    }

    // What is known about the text around an edit must not reject a correct word either.
    #[test]
    fn edits_to_correct_words_are_possible(
        directives in WORD_FORMATION,
        map in "(MAP 1\nMAP ab\n)?",
        rules in affix_rules(),
        letters in prop::sample::select(vec![['a', 'b'], ['a', '1']]),
        entries in prop::collection::vec("[ab]{1,4}/[A-D]{1,4}", 1..5),
        words in prop::collection::vec("[ab]{1,7}", 4),
    ) {
        let with_letters = |text: &String| text.replace('b', &letters[1].to_string());
        let entries: Vec<_> = entries.iter().map(with_letters).collect();
        let dictionary = load_dictionary(&(map + &directives + &rules), &entries);
        let cache = SuggesterCache::prepared(&dictionary, false);
        let speller = Hunspell::for_batch(&dictionary, cache.compound_starts());
        for word in words {
            let word = crate::to_chars(&with_letters(&word));
            let filter = EditFilter::new(&speller, Some(&cache), &word).unwrap();
            for candidate in all_words(letters) {
                if !speller.check_word(&candidate).unwrap() {
                    continue;
                }
                let longest = word.len().min(candidate.len());
                for start in 0..=common_prefix(&word, &candidate) {
                    let endings = word.iter().rev().zip(candidate.iter().rev());
                    let same = endings.take_while(|(a, b)| a == b).count();
                    for rest in 0..=same.min(longest - start) {
                        let changed = start..candidate.len() - rest;
                        prop_assert!(word.len() - rest >= filter.tail);
                        prop_assert_eq!(
                            filter.might_accept(&candidate, changed.clone()),
                            Ok(true),
                            "{:?} in {:?} from {:?}", changed, candidate, word
                        );
                    }
                    if let Some(&next) = candidate.get(start) {
                        prop_assert_eq!(filter.might_follow(start, next), Ok(true));
                    }
                }
            }
        }
    }

    // Reading the text around an edit only once must lead to the same roots.
    #[test]
    fn roots_around_edits_are_the_same(
        directives in WORD_FORMATION,
        rules in affix_rules(),
        entries in prop::collection::vec("[ab]{1,4}/[A-D]{1,4}", 1..5),
        word in "[ab]{4,7}",
        changed in "[abc]{0,2}",
    ) {
        let dictionary = load_dictionary(&(directives + &rules), &entries);
        prop_assume!(!dictionary.directives.complex_prefixes);
        let parts = PartRoots::new(&dictionary);
        let (word, changed) = (crate::to_chars(&word), crate::to_chars(&changed));
        let (starts, rests) = ([0, 2], [0, 1]);
        let roots = RootsAround::new(&dictionary, None, &word, &starts, &rests);
        let all_starts = starts.iter().enumerate().map(|(index, &start)| (Some(index), start));
        for (first, start) in all_starts {
            for (last, rest) in rests.iter().enumerate().map(|(index, &rest)| (Some(index), rest)) {
                for before in 0..=word.len() - start - rest {
                    for after in 0..=word.len() - start - rest - before {
                        let (left, right) = (&word[start..][..before], &word[..word.len() - rest]);
                        let right = &right[right.len() - after..];
                        // The text can also begin or end between the changed characters.
                        for (text, part, sides) in [
                            ([left, &changed, right].concat(), (first, last), (before, after)),
                            ([&changed, right].concat(), (None, last), (0, after)),
                            ([left, &changed].concat(), (first, None), (before, 0)),
                        ] {
                            let is_first = part.0.is_some() && start == 0;
                            let is_last = part.1.is_some() && rest == 0;
                            let context = match (is_first, is_last) {
                                (true, true) => WordContext::SimpleWord,
                                (true, false) => WordContext::CompoundBegin,
                                (false, false) => WordContext::CompoundMiddle,
                                (false, true) => WordContext::CompoundEnd,
                            };
                            let place = Place::new(&dictionary, parts.as_ref(), context);
                            prop_assert_eq!(
                                roots.might_have_root(place, &text, part, sides),
                                place.might_have_root(&text),
                                "{:?} as {:?}", text, context
                            );
                        }
                    }
                }
            }
        }
    }

    // Without homonyms: if there are too many similar entries, the order in which they
    // are visited decides which homonyms are left out. In Lucene, it also depends on
    // the cache.
    #[test]
    fn caches_do_not_change_suggestions(
        compound in WORD_FORMATION,
        rules in affix_rules(),
        map in "([abc]|\\([abc]{1,3}\\)){2,3}",
        entries in prop::collection::btree_map("[ABCabc][abc]{0,6}", "(/[A-D]{1,2})?", 1..300),
        words in prop::collection::vec("[abcd]{1,7}|[ABC][abcd]{1,6}", 4),
    ) {
        let affix = format!("TRY abc\nKEY abc\nMAP 1\nMAP {map}\n{compound}{rules}");
        let entries: Vec<_> = entries.iter().map(|(word, flags)| format!("{word}{flags}")).collect();
        let dictionary = load_dictionary(&affix, &entries);
        let caches = [
            SuggesterCache::default(),
            SuggesterCache::prepared_with_small_index(&dictionary),
        ];
        let is_extended = [false, true];
        for (word, is_extended) in words.iter().flat_map(|word| is_extended.map(|e| (word, e))) {
            let word: Vec<char> = word.chars().collect();
            let suggester = || {
                let suggester = Suggester::new(&dictionary);
                if is_extended { suggester.proceeding_past_rep() } else { suggester }
            };
            let expected = suggester().suggest(&word, None);
            for cache in &caches {
                let actual = suggester().with_cache(cache).suggest(&word, None);
                prop_assert_eq!(&actual, &expected, "{:?}", word);
            }
        }
    }

    // The index has to keep the same homonyms as a visit in the order of the dictionary.
    #[test]
    fn index_does_not_change_suggestions_with_homonyms(
        rules in affix_rules(),
        entries in prop::collection::vec("[Aab][ab]{0,5}/[A-D]{1,2}", 100..400),
        words in prop::collection::vec("[abc]{1,6}", 4),
    ) {
        let dictionary = load_dictionary(&rules, &entries);
        let scanned = SuggesterCache::default();
        let indexed = SuggesterCache::prepared_with_small_index(&dictionary);
        for word in words {
            let word: Vec<char> = word.chars().collect();
            let [expected, actual] = [&scanned, &indexed]
                .map(|cache| Suggester::new(&dictionary).with_cache(cache).suggest(&word, None));
            prop_assert_eq!(actual, expected, "{:?}", word);
        }
    }
}

#[test]
fn map_preserves_compounds_with_multiple_boundaries() {
    let dictionary = load_dictionary(
        "MAP 1\nMAP xy\nCOMPOUNDMIN 2\nCOMPOUNDBEGIN B\nCOMPOUNDMIDDLE M\nCOMPOUNDEND E\n",
        &["ab/B".into(), "cd/M".into(), "ey/E".into()],
    );
    let cache = SuggesterCache::default();
    let word: Vec<_> = "abcdex".chars().collect();
    let expected = Suggester::new(&dictionary).suggest(&word, None);
    assert!(expected.words.iter().any(|word| word == "abcdey"));
    assert_eq!(
        Suggester::new(&dictionary)
            .with_cache(&cache)
            .suggest(&word, None),
        expected
    );
}

#[test]
fn map_prunes_impossible_compound_parts_before_the_work_limit() {
    // Eight alternatives per letter would exhaust the budget before the final
    // swap. None of the accented letters starts a dictionary entry.
    let dictionary = load_dictionary(
        "MAP 1\nMAP aáàâäãāă\nCOMPOUNDMIN 2\nCOMPOUNDFLAG C\n",
        &["aa/C".into(), "bc/C".into()],
    );
    let word: Vec<_> = "aaaaaacb".chars().collect();
    let budget = || crate::timeout::TimeLimit::after_work(1_000_000);
    let suggester = Suggester::new(&dictionary);
    assert!(suggester.suggest_within(&word, &budget()).is_stopped);
    let cache = SuggesterCache::default();
    let result = suggester
        .with_cache(&cache)
        .suggest_within(&word, &budget());
    assert!(!result.is_stopped);
    assert!(result.words.iter().any(|word| word == "aaaaaabc"));
}
