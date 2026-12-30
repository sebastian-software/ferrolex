//! Quick rejection of dictionary entries that cannot be at a place in a compound.

use std::convert::Infallible;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::dictionary::Dictionary;
use crate::flag_enumerator::FlagSetId;
use crate::flags::Flag;
use crate::hash_filter::HashFilter;
use crate::word_context::WordContext;
use crate::word_storage::WordHash;

/// Knows which entries the first, middle and last parts of compounds with
/// `COMPOUNDFLAG` and the like can be derived from.
///
/// It accepts some entries that are not possible there, but never rejects one that is.
/// Lucene has nothing like it and checks the flags of every entry that it finds.
#[derive(Debug)]
pub(crate) struct PartRoots {
    /// The entries for each of the [`CONTEXTS`].
    entries: [HashFilter; 3],
}

const CONTEXTS: [WordContext; 3] = [
    WordContext::CompoundBegin,
    WordContext::CompoundMiddle,
    WordContext::CompoundEnd,
];

impl PartRoots {
    /// Returns nothing if there are no such compounds.
    pub(crate) fn new(dictionary: &Dictionary) -> Option<Self> {
        if !dictionary.directives.have_compound_flags() {
            return None;
        }
        let flags = CONTEXTS.map(|context| root_flags(dictionary, context));
        let mut known: FxHashMap<FlagSetId, [bool; 3]> = FxHashMap::default();
        let mut hashes = [const { Vec::new() }; 3];
        let Ok(()) = dictionary
            .words
            .process_words(1, usize::MAX, false, |entry| {
                let mut is_possible = [false; 3];
                for form in entry.forms.iter() {
                    let form = known.entry(form.flag_set).or_insert_with(|| {
                        let own = dictionary.flag_lookup.flags(form.flag_set);
                        let is_enough = |flags: &Option<FxHashSet<Flag>>| match flags {
                            Some(flags) => own.iter().any(|flag| flags.contains(flag)),
                            None => true,
                        };
                        flags.each_ref().map(is_enough)
                    });
                    for (all, form) in is_possible.iter_mut().zip(form) {
                        *all |= *form;
                    }
                }
                let hash = WordHash::of(entry.root);
                for (hashes, is_possible) in hashes.iter_mut().zip(is_possible) {
                    if is_possible {
                        hashes.push(hash);
                    }
                }
                Ok::<_, Infallible>(())
            });
        Some(Self {
            entries: hashes.map(|hashes| HashFilter::new(hashes.into_iter())),
        })
    }

    /// The entries that can be at this place, if it is one in a compound with flags.
    pub(crate) fn at(&self, context: WordContext) -> Option<&HashFilter> {
        let index = CONTEXTS.iter().position(|&known| known == context)?;
        Some(&self.entries[index])
    }
}

/// The flags of which an entry needs at least one to be at this place, or nothing if
/// it may do without them.
fn root_flags(dictionary: &Dictionary, context: WordContext) -> Option<FxHashSet<Flag>> {
    let mut permits: FxHashSet<Flag> = FxHashSet::default();
    permits.extend(context.required_flag(dictionary));
    permits.extend(dictionary.directives.compound_flag);
    // The last affix that was removed can bring the flag along.
    let appended = |append| dictionary.flag_lookup.flags(append).iter();
    let licensed: FxHashSet<Flag> = dictionary
        .affixes
        .iter()
        .filter(|affix| appended(affix.append).any(|flag| permits.contains(flag)))
        .map(|affix| affix.flag)
        .collect();
    // If a prefix has the flag of that affix, the entry does not need it.
    let mut is_licensed_by_prefix = false;
    dictionary.prefixes.for_each(|_, prefixes| {
        is_licensed_by_prefix |= prefixes.iter().any(|&prefix| {
            appended(dictionary.affix(prefix).append).any(|flag| licensed.contains(flag))
        });
    });
    permits.extend(licensed);
    (!is_licensed_by_prefix).then_some(permits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loading::{ImportOptions, load};

    /// Which of the first, middle and last parts the entries can be, as `BME`.
    fn possible_places<const N: usize>(affix: &str, entries: [&str; N]) -> [String; N] {
        let words = format!("9\n{}\n", entries.join("\n"));
        let options = ImportOptions::default();
        let dictionary = load(affix.as_bytes(), &[words.as_bytes()], options).unwrap();
        let roots = PartRoots::new(&dictionary).expect("there are compounds");
        assert!(roots.at(WordContext::SimpleWord).is_none());
        entries.map(|entry| {
            let root = crate::to_chars(entry.split('/').next().unwrap_or(entry));
            let places = "BME".chars().zip(CONTEXTS);
            let is_possible = |context| {
                let entries = roots.at(context).expect("it is a part");
                entries.might_contain(WordHash::of(&root))
            };
            let possible = places.filter(|&(_, context)| is_possible(context));
            possible.map(|(place, _)| place).collect()
        })
    }

    #[test]
    fn entries_need_a_flag_for_their_place() {
        let affix = "COMPOUNDBEGIN B\nCOMPOUNDMIDDLE M\nCOMPOUNDEND E\nCOMPOUNDFLAG F\n\
                     SFX S Y 1\nSFX S y ies/BX y\nSFX T Y 1\nSFX T 0 s/X .\n";
        assert_eq!(
            possible_places(
                affix,
                [
                    "sun/B", "beam/M", "light/E", "day/BE", "all/F", "berry/S", "cat/T", "dog"
                ]
            ),
            ["B", "M", "E", "BE", "BME", "B", "", ""],
        );
    }

    #[test]
    fn a_prefix_can_replace_the_flag_of_an_entry() {
        let affix = "COMPOUNDBEGIN B\nCOMPOUNDEND E\n\
                     PFX P Y 1\nPFX P 0 re/S .\nSFX S Y 1\nSFX S 0 s/B .\n";
        assert_eq!(
            possible_places(affix, ["play/P", "light/E", "dog"]),
            ["B", "BE", "B"],
        );
    }

    #[test]
    fn nothing_is_known_without_such_compounds() {
        let affix = b"COMPOUNDRULE 1\nCOMPOUNDRULE AB\n";
        let dictionary = load(affix, &[b"1\nsun/A\n"], ImportOptions::default()).unwrap();
        assert!(PartRoots::new(&dictionary).is_none());
    }
}
