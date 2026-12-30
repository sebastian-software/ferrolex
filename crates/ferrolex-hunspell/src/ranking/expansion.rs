//! Spellings from the dictionary that the ordinary search can miss.
use super::beginnings::{Beginning, Beginnings};
use super::common::Matcher;
use super::engine::HunspellDictionary;
use super::{Result, affix, multi::Multi, search::Index};
use affix::Affixes;
use std::ops::Range;

pub(super) struct Expansion<'a> {
    pub(super) roots: Index<'a>,
    pub(super) forms: Affixes<'a>,
    pub(super) multiple: Multi<'a>,
    beginnings: Beginnings,
}

impl<'a> Expansion<'a> {
    /// Indexes the roots and the forms, which come with their beginnings.
    pub(super) fn new(
        (roots, root_beginnings): (Index<'a>, Vec<Beginning>),
        (forms, form_beginnings): (Affixes<'a>, Vec<Beginning>),
        multiple: Multi<'a>,
    ) -> Result<Self> {
        Ok(Self {
            roots,
            forms,
            multiple,
            beginnings: Beginnings::new(&root_beginnings, &form_beginnings)?,
        })
    }

    /// The roots within two edits, and the other spellings that one affix gives. Both are
    /// sorted. Hunspell still has to check the forms.
    pub(super) fn near(&self, matcher: &Matcher<'_>) -> (Vec<&'a str>, Vec<String>) {
        let (mut roots, mut forms, mut states) = (Vec::new(), Vec::new(), Vec::new());
        self.beginnings.near(matcher, |near| {
            let size = near.beginning.size();
            let candidates = self.roots.roots[near.roots.clone()].iter().copied();
            roots.extend(
                candidates.filter(|root| matcher.goes_on::<2>(near.state, root[size..].chars())),
            );
            self.forms.find(matcher, &near, &mut states, &mut forms);
        });
        if !matcher.has_unique_codes() {
            roots.retain(|root| matcher.bounded::<2>(root) <= 2);
            forms.retain(|form| matcher.bounded::<2>(form) <= 2);
        }
        // Only roots with letters that share a code can be in another order.
        roots.sort_unstable();
        forms.sort_unstable();
        forms.dedup();
        forms.retain(|form| roots.binary_search(&&form[..]).is_err());
        (roots, forms)
    }

    /// Adds the roots from [`Self::near`].
    pub(super) fn add_roots(mut roots: Vec<&str>, words: &mut Vec<String>) {
        for word in &*words {
            if let Ok(index) = roots.binary_search(&&word[..]) {
                roots.remove(index);
            }
        }
        words.extend(roots.into_iter().map(str::to_owned));
    }

    /// Adds those of the forms from [`Self::near`] that are correct. They differ from all
    /// `roots`, the part of the words that [`Self::add_roots`] has added.
    pub(super) fn add_forms(
        &self,
        dictionary: &HunspellDictionary,
        mut forms: Vec<String>,
        roots: Range<usize>,
        words: &mut Vec<String>,
    ) {
        let others = [&words[..roots.start], &words[roots.end..]];
        forms.retain(|form| !others.iter().any(|words| words.contains(form)));
        affix::retain_derived(dictionary, &self.roots.restricted, &mut forms);
        words.append(&mut forms);
    }
}

#[cfg(test)]
mod tests {
    use super::super::affix::retain_derived;
    use super::super::common::distance;
    use super::super::engine::{AcceptedPiece, Explanation, import};
    use super::*;
    use proptest::prelude::*;
    use std::collections::BTreeSet;

    fn expansion<'a>(aff: &'a str, dic: &'a str) -> Expansion<'a> {
        let roots = Index::new(aff, dic, |roots| vec![true; roots.len()]).expect("fixture");
        let forms = Affixes::new(aff, dic).expect("fixture");
        let multiple = Multi::new(&roots.0, std::iter::empty());
        Expansion::new(roots, forms, multiple).expect("fixture")
    }

    fn near<'a>(expansion: &Expansion<'a>, typo: &str) -> (Vec<&'a str>, Vec<String>) {
        expansion.near(&Matcher::new(&typo.chars().collect::<Vec<_>>()))
    }

    fn is_near(typo: &str, word: &str) -> bool {
        let [typo, word] = [typo, word].map(|word| word.chars().collect::<Vec<_>>());
        distance(&typo, &word) <= 2
    }

    fn words(alphabet: [char; 2], length: usize) -> impl Iterator<Item = String> {
        (0..1_usize << length).map(move |bits| {
            let letters = (0..length).map(|i| alphabet[bits >> i & 1]);
            letters.collect()
        })
    }

    /// The same as [`near`] without an index. The rules are prefixes or suffixes, with the
    /// letters that they strip and add.
    fn all_near<'a>(
        stems: &'a [String],
        rules: &[(bool, String, String)],
        typo: &str,
    ) -> (Vec<&'a str>, Vec<String>) {
        let roots: BTreeSet<_> = stems.iter().map(|stem| &stem[..]).collect();
        let forms: BTreeSet<_> = roots
            .iter()
            .flat_map(|stem| {
                rules.iter().filter_map(move |(is_prefix, strip, add)| {
                    Some(if *is_prefix {
                        [add, stem.strip_prefix(&strip[..])?].concat()
                    } else {
                        [stem.strip_suffix(&strip[..])?, add].concat()
                    })
                })
            })
            .filter(|form| is_near(typo, form) && !roots.contains(&form[..]))
            .collect();
        let roots = roots.into_iter().filter(|root| is_near(typo, root));
        (roots.collect(), forms.into_iter().collect())
    }

    proptest! {
        // The index does not distinguish the last three letters. They have two sizes.
        #[test]
        fn finds_the_same_in_random_dictionaries(
            stems in prop::collection::vec("[abüłжḿ]{1,9}", 1..30),
            typo in "[abüłжḿ]{4,11}",
        ) {
            let aff = "SFX S Y 3\nSFX S 0 ł .\nSFX S a bḿ a\nSFX S жb 0 жb\n\
                       PFX P Y 1\nPFX P a жü a\n";
            let rules = [
                (false, "", "ł"), (false, "a", "bḿ"), (false, "жb", ""), (true, "a", "жü"),
            ];
            let rules = rules.map(|(kind, strip, add)| (kind, strip.into(), add.into()));
            let dic = format!("{}\n{}/SP\n", stems.len(), stems.join("/SP\n"));
            let index = expansion(aff, &dic);
            prop_assert_eq!(near(&index, &typo), all_near(&stems, &rules, &typo));
        }
    }

    proptest! {
        // The index leaves out most of the forms that are not correct, but no others.
        #[test]
        fn finds_all_words_with_one_affix(
            stems in prop::collection::vec("[ab]{2,5}/[STPQXC]{1,4}", 1..6),
            rules in prop::collection::vec(
                (
                    "(0|a|b|ab|ba)",
                    "(0|a|b|ab|bb)",
                    prop::sample::select(vec![".", "a", "b", "ab", "[^a]b", "[ab]", "a[^b]"]),
                ),
                8,
            ),
        ) {
            let mut aff = vec!["SET UTF-8\nONLYINCOMPOUND X\nCOMPOUNDFLAG C\nCOMPOUNDMIN 2".to_owned()];
            let flags = ["SFX S", "SFX T", "PFX P", "PFX Q"];
            for (flag, rules) in flags.into_iter().zip(rules.chunks(2)) {
                aff.push(format!("{flag} Y 2"));
                for (strip, add, condition) in rules {
                    aff.push(format!("{flag} {strip} {add} {condition}"));
                }
            }
            let aff = aff.join("\n");
            let dic = format!("{}\n{}\n", stems.len(), stems.join("\n"));
            let dictionary = import(aff.as_bytes(), dic.as_bytes()).expect("fixture");
            let index = expansion(&aff, &dic);
            for word in (4..=7).flat_map(|length| words(['a', 'b'], length)) {
                if let Explanation::Accepted(pieces) = dictionary.explain(&word)
                    && let [AcceptedPiece::Word(derivation)] = &pieces[..]
                    && derivation.affixes.len() == 1
                {
                    let (roots, forms) = near(&index, &word);
                    let is_found = roots.contains(&&word[..]) || forms.contains(&word);
                    prop_assert!(is_found, "{word} from {derivation:?}");
                }
            }
        }
    }

    #[test]
    fn rejects_forms_of_restricted_entries() {
        let aff = "SET UTF-8\nNOSUGGEST !\nSFX S Y 1\nSFX S 0 s .\n";
        let dic = "2\nplant/S\nplanet/S!\n";
        let dictionary = import(aff.as_bytes(), dic.as_bytes()).expect("fixture");
        let index = expansion(aff, dic);
        let mut forms = ["plants", "planet", "planets"].map(String::from).to_vec();
        retain_derived(&dictionary, &index.roots.restricted, &mut forms);
        assert_eq!(forms, ["plants"]);
    }

    #[test]
    fn finds_forms_of_other_entries_with_a_prefix() {
        // The entry "klar" is only part of compounds, and "unklar" takes no suffix.
        let aff = "SET UTF-8\nONLYINCOMPOUND X\nSFX S Y 2\nSFX S 0 es [^e]\nSFX S 0 s e\n\
                   PFX U Y 1\nPFX U 0 un .\n";
        let dic = "4\nunklar/SX\nklar/SU\nrar/SX\nunwahr/S\n";
        let dictionary = import(aff.as_bytes(), dic.as_bytes()).expect("fixture");
        let index = expansion(aff, dic);
        for (typo, proposed, correct) in [
            ("unklraes", &["unklares", "unklars"][..], &["unklares"][..]),
            (
                "unklrs",
                &["unklar", "unklares", "unklars"],
                &["unklar", "unklares"],
            ),
            ("rarse", &[], &[]),
            ("unwahrse", &["unwahres", "unwahrs"], &["unwahres"]),
        ] {
            let mut forms = near(&index, typo).1;
            assert_eq!(forms, proposed, "{typo}");
            retain_derived(&dictionary, &index.roots.restricted, &mut forms);
            assert_eq!(forms, correct, "{typo}");
        }
    }

    #[test]
    fn finds_the_same_as_an_exhaustive_search() {
        // The index does not distinguish the letters of the last two alphabets.
        for ([a, b], typos) in [
            (
                ['a', 'ü'],
                ["aaaa", "buaaüa", "xaüaüaü", "aüaüaüaüa", "aaaüaüaaüüab"],
            ),
            (
                ['λ', 'ж'],
                ["λλλλ", "жλλλжλ", "xλжλжλж", "λжλжλжλжλ", "λλλжλжλλжжλb"],
            ),
            (
                ['a', 'ł'],
                ["aaaa", "błaałaś", "bałaśał", "ałałałała", "aaałałaałłab"],
            ),
        ] {
            let rules = [
                (false, a.to_string(), format!("{b}{a}{a}")),
                (false, String::new(), format!("{a}{b}{a}{b}{a}")),
                (false, format!("{b}{a}"), String::new()),
                (true, a.to_string(), format!("b{b}")),
            ];
            let aff = format!(
                "SFX S Y 2\nSFX S {} {} {a}\nSFX S 0 {} .\n\
                 SFX T Y 1\nSFX T {} 0 {b}{a}\nPFX P Y 1\nPFX P {} {} {a}\n",
                rules[0].1, rules[0].2, rules[1].2, rules[2].1, rules[3].1, rules[3].2,
            );
            let stems: Vec<_> = (3..=8).flat_map(|n| words([a, b], n)).collect();
            let dic = format!("{}\n{}/SPT\n", stems.len(), stems.join("/SPT\n"));
            let index = expansion(&aff, &dic);
            for typo in typos {
                let expected = all_near(&stems, &rules, typo);
                assert!(!expected.1.is_empty(), "{typo}");
                assert_eq!(near(&index, typo), expected, "{typo}");
            }
        }
    }

    #[test]
    fn rules_can_remove_the_letters_that_do_not_match() {
        // The same rules apply to entries that are as short as the indexed beginnings.
        let aff = "SFX S Y 2\nSFX S xyz 0 z\nSFX S z w z\n";
        let index = expansion(aff, "3\nabcdefghixyz/S\nabcdefxyz/S\nabcxyz/S\n");
        for (typo, expected) in [
            ("abcdefg", &["abcdef", "abcdefghi"][..]),
            ("bacdefghi", &["abcdefghi"]),
            ("abcdefghixyw", &["abcdefghixyw"]),
            ("abdefyw", &["abcdefxyw"]),
            ("abxyw", &["abcxyw"]),
        ] {
            assert_eq!(near(&index, typo).1, expected, "{typo}");
        }
    }

    #[test]
    fn finds_roots_with_repeated_and_unicode_letters() {
        let dic =
            "12\na\nää\nääa\naaa\naaaa\naaaaaaa\naaaaaaaa\nääabcde\nääabcdef\nzebra\nŁódź\nŻółć";
        let index = expansion("", dic);
        for typo in [
            "",
            "a",
            "ää",
            "ääa",
            "aaaaaa",
            "äaäbcde",
            "aaaaaaa",
            "zeber",
            "Lodz",
            "Łodź",
            "żółć",
        ] {
            let mut expected: Vec<_> = dic.lines().skip(1).filter(|w| is_near(typo, w)).collect();
            expected.sort_unstable();
            assert_eq!(near(&index, typo).0, expected, "{typo}");
        }
    }

    #[test]
    fn finds_roots_that_only_differ_in_the_size_of_their_letters() {
        // The index does not distinguish letters after Latin-1, but knows their sizes.
        let dic = "6\nał\naḿ\nałb\naḿb\nabcdeał\nabcdeaḿ";
        let index = expansion("", dic);
        for typo in ["ax", "axb", "ab", "aḿx", "abcdeax", "abcdex"] {
            let mut expected: Vec<_> = dic.lines().skip(1).filter(|w| is_near(typo, w)).collect();
            expected.sort_unstable();
            assert_eq!(near(&index, typo).0, expected, "{typo}");
        }
    }

    #[test]
    fn beginnings_retain_all_matching_roots() {
        let index = expansion("", "3\nabcdefgh\nabcdefghi\nabcdefghij");
        assert_eq!(
            near(&index, "abcdefgh").0,
            ["abcdefgh", "abcdefghi", "abcdefghij"]
        );
    }

    #[test]
    fn checks_full_words_and_blocks_flagged_homonyms() {
        let index = expansion(
            "NOSUGGEST !\nNEEDAFFIX h",
            "5\nSchüler\nSchülermann\nSchülern\nSchülern/!\nSchülerin/h",
        );
        assert_eq!(near(&index, "Shülre").0, ["Schüler"]);
        assert_eq!(near(&index, "Schüler").0, ["Schüler"]);
    }

    #[test]
    fn handles_edits_at_the_end_of_the_beginning() {
        let index = expansion("", "1\nabcdefghij");
        for typo in [
            "abcdefhgi",
            "abdefgihj",
            "bacdefghji",
            "xxcdefghij",
            "abcdefghiZZZZ",
        ] {
            let expected = is_near(typo, "abcdefghij");
            assert_eq!(!near(&index, typo).0.is_empty(), expected);
        }
    }

    #[test]
    fn forms_need_a_matching_condition_and_no_restriction() {
        let aff = "SET UTF-8\nNOSUGGEST !\nSFX S Y 2\nSFX S y ies [^aeiou]y\nSFX S 0 s [^y]\nPFX R Y 1\nPFX R 0 re .\n";
        let dic = "6\nstory/S\nplay/S\nbad/S!\nlock/R\nTür/S\nblock/R!\n";
        let dictionary = import(aff.as_bytes(), dic.as_bytes()).expect("fixture");
        let index = expansion(aff, dic);
        for (typo, expected) in [
            ("stareis", &["stories"][..]),
            ("relokc", &["relock"]),
            ("Turs", &["Türs"]),
            ("plais", &[]),
            ("bads", &[]),
            ("reblok", &["relock"]),
        ] {
            let mut forms = near(&index, typo).1;
            retain_derived(&dictionary, &index.roots.restricted, &mut forms);
            assert_eq!(forms, expected, "{typo}");
        }
    }
}
