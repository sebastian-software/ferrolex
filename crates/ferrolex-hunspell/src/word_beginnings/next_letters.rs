//! Tables of the letters that can follow after a text.

use crate::word_storage::WordHash;

/// A set of letter classes, with a bit for each of them.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Letters(u64);

impl Letters {
    pub(super) fn contains(self, class: Class) -> bool {
        self.0 & class.0 != 0
    }

    pub(super) fn add(&mut self, class: Class) {
        self.0 |= class.0;
    }

    pub(super) fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// The bit of a class.
#[derive(Clone, Copy, Debug)]
pub(super) struct Class(u64);

/// Divides the letters into 64 classes. The most frequent ones have their own.
#[derive(Debug)]
pub(super) struct Classes {
    numbers: Box<[u8; Self::SLOTS]>,
}

impl Classes {
    const SLOTS: usize = 1024;
    /// The class of all letters without their own.
    const OTHERS: u8 = 63;

    pub(super) fn new(letters: impl Iterator<Item = char>) -> Self {
        let mut counts = [0_u32; Self::SLOTS];
        for c in letters {
            counts[Self::slot(c)] += 1;
        }
        let mut slots: Vec<usize> = (0..Self::SLOTS).filter(|&slot| counts[slot] > 0).collect();
        slots.sort_by_key(|&slot| std::cmp::Reverse(counts[slot]));
        let mut numbers = Box::new([Self::OTHERS; Self::SLOTS]);
        for (number, slot) in (0..Self::OTHERS).zip(slots) {
            numbers[slot] = number;
        }
        Self { numbers }
    }

    fn slot(c: char) -> usize {
        c as usize % Self::SLOTS
    }

    pub(super) fn of(&self, c: char) -> Class {
        Class(1 << self.numbers[Self::slot(c)])
    }
}

/// Knows for the beginnings of some texts which letters follow there. It may know more
/// letters than there are, but never less.
#[derive(Debug)]
pub(super) struct NextLetters {
    /// The letters for each beginning are in two places, which it shares with others. Its
    /// bits are rotated differently, so that the frequent letters of others rarely matter.
    places: Box<[u64]>,
}

impl NextLetters {
    /// With fewer places, too many letters seem to be possible. Twice as many did not
    /// make the search faster.
    const PAIRS_PER_PLACE: usize = 4;

    /// The pairs consist of a beginning and of a letter that can follow.
    pub(super) fn new(classes: &Classes, pairs: &[(WordHash, char)]) -> Self {
        let mut places = vec![0; pairs.len() / Self::PAIRS_PER_PLACE + 1].into_boxed_slice();
        for &(beginning, c) in pairs {
            for (index, rotation) in Self::find(beginning, places.len()) {
                places[index] |= classes.of(c).0.rotate_left(rotation);
            }
        }
        Self { places }
    }

    pub(super) fn after(&self, beginning: WordHash) -> Letters {
        let [first, second] = Self::find(beginning, self.places.len())
            .map(|(index, rotation)| self.places[index].rotate_right(rotation));
        Letters(first & second)
    }

    /// The places for a beginning, and how far its bits are rotated there.
    fn find(beginning: WordHash, length: usize) -> [(usize, u32); 2] {
        let mixed = beginning.mixed();
        [mixed >> 32, mixed & u64::from(u32::MAX)].map(|half| {
            let index = (half * length as u64) >> 32;
            (index as usize, (half % 64) as u32)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequent_letters_have_their_own_classes() {
        let letters = (0..100_u8).flat_map(|i| {
            let letter = char::from_u32(0x400 + u32::from(i)).expect("it is Cyrillic");
            std::iter::repeat_n(letter, 200 - usize::from(i))
        });
        let mut known: Vec<char> = letters.clone().collect();
        known.dedup();
        let classes = Classes::new(letters);
        let bits = |letters: &[char]| {
            let mut result = Letters::default();
            for &c in letters {
                result.add(classes.of(c));
            }
            result.0.count_ones()
        };
        assert_eq!(bits(&known[..63]), 63);
        assert_eq!(bits(&known[63..]), 1);
        assert_eq!(bits(&known), 64);
        assert_eq!(bits(&['a', '\u{10FFFF}', known[99]]), 1);
    }

    #[test]
    fn contains_everything_that_was_added_and_little_else() {
        // Three letters can follow each of the beginnings.
        let letters: Vec<char> = ('a'..='z').chain('А'..='Я').collect();
        let hash = |number: usize| WordHash::of(&crate::to_chars(&format!("word{number}")));
        let follows = |number: usize, index: usize| (number + index) % letters.len() < 3;
        let numbers_and_letters = (0..1000).flat_map(|number| {
            let letters = letters.iter().enumerate();
            letters.map(move |(index, &c)| (number, index, c))
        });
        let pairs: Vec<_> = numbers_and_letters
            .clone()
            .filter(|&(number, index, _)| follows(number, index))
            .map(|(number, _, c)| (hash(number), c))
            .collect();
        let classes = Classes::new(letters.iter().copied());
        let next = NextLetters::new(&classes, &pairs);
        let (mut unknown, mut accepted) = (0, 0);
        for (number, index, c) in numbers_and_letters {
            let is_possible = next.after(hash(number)).contains(classes.of(c));
            if follows(number, index) {
                assert!(is_possible, "{c} after {number}");
            } else {
                unknown += 1;
                accepted += u32::from(is_possible);
            }
        }
        assert!(accepted < unknown / 10, "{accepted} of {unknown}");
        let empty = NextLetters::new(&classes, &[]);
        assert_eq!(empty.after(hash(0)), Letters::default());
    }
}
