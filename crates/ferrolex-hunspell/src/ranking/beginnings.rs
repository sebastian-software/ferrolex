//! An index of the beginnings of dictionary entries and their inflected forms.
use super::Result;
use super::common::{Matcher, State, code};
use std::ops::Range;

/// The length of the indexed beginnings of words.
pub(super) const PREFIX: usize = 7;

/// The first [`PREFIX`] letters of a word, or all of them if there are fewer. Each byte
/// holds the [`code`] of a letter, starting with the most significant one. The last byte
/// holds the length of the beginning in UTF-8.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Beginning(u64);

impl Beginning {
    pub(super) fn of(text: impl Iterator<Item = char>) -> Self {
        let mut bytes = [0; 8];
        let mut size = 0;
        for (byte, c) in bytes.iter_mut().zip(text.take(PREFIX)) {
            *byte = code(c);
            size += c.len_utf8();
        }
        bytes[PREFIX] = u8::try_from(size).expect("a few letters are short");
        Self(u64::from_be_bytes(bytes))
    }

    /// The length in UTF-8.
    pub(super) fn size(self) -> usize {
        usize::from(self.0.to_be_bytes()[PREFIX])
    }

    /// The codes of the letters, followed by zeros.
    pub(super) fn codes(self) -> [u8; PREFIX] {
        let [codes @ .., _] = self.0.to_be_bytes();
        codes
    }

    /// The same with an uppercase first letter.
    pub(super) fn in_title_case(self) -> Self {
        let mut bytes = self.0.to_be_bytes();
        let mut upper = char::from(bytes[0]).to_uppercase();
        if let (Some(c), None) = (upper.next(), upper.next()) {
            bytes[0] = code(c);
        }
        Self(u64::from_be_bytes(bytes))
    }

    /// The number of letters.
    fn len(self) -> usize {
        let missing = (self.0 >> 8).trailing_zeros() as usize / 8;
        PREFIX - missing.min(PREFIX)
    }

    /// How many letters at the start have the same codes in both.
    fn shared(self, other: Self) -> usize {
        // They can have the same codes, but not the same size.
        let same = (self.0 ^ other.0).leading_zeros() as usize / 8;
        same.min(self.len())
    }
}

/// Finds the words that can be within two edits of another word by their beginnings.
pub(super) struct Beginnings {
    // One more than there are beginnings, so that every range has an end.
    entries: Vec<Entry>,
    signatures: Signatures,
}

/// The entries and forms with the same beginning. Both are sorted by their beginnings,
/// so the ranges end where those of the next beginning start.
struct Entry {
    beginning: Beginning,
    roots: u32,
    stems: u32,
}

/// Words that begin alike and have an alignment within two edits so far.
pub(super) struct Match {
    pub(super) beginning: Beginning,
    pub(super) state: State,
    pub(super) roots: Range<usize>,
    pub(super) stems: Range<usize>,
}

impl Beginnings {
    /// Indexes the sorted beginnings of the roots and of the forms.
    pub(super) fn new(roots: &[Beginning], stems: &[Beginning]) -> Result<Self> {
        let mut entries = Vec::with_capacity(roots.len().max(stems.len()));
        let (mut root, mut stem) = (0, 0);
        let end_of = |list: &[Beginning], start: usize, beginning| {
            let same = list[start..]
                .iter()
                .take_while(|&&other| other == beginning);
            start + same.count()
        };
        loop {
            let next = [roots.get(root), stems.get(stem)];
            let beginning = next.into_iter().flatten().min().copied();
            entries.push(Entry {
                beginning: beginning.unwrap_or_default(),
                roots: u32::try_from(root)?,
                stems: u32::try_from(stem)?,
            });
            let Some(beginning) = beginning else {
                break;
            };
            root = end_of(roots, root, beginning);
            stem = end_of(stems, stem, beginning);
        }
        entries.shrink_to_fit();
        let signatures = Signatures::new(&entries[..entries.len() - 1])?;
        Ok(Self {
            entries,
            signatures,
        })
    }

    /// Visits the beginnings from which a word within two edits can go on, in order.
    pub(super) fn near(&self, matcher: &Matcher<'_>, mut visit: impl FnMut(Match)) {
        // Neighbors often begin alike, so keep the states after each letter.
        let mut states = [State::new(); PREFIX + 1];
        let mut previous = Beginning::default();
        let mut aligned = 0;
        for id in self.signatures.near(Beginning::of(matcher.letters())) {
            let id = id as usize;
            let (entry, next) = (&self.entries[id], &self.entries[id + 1]);
            let shared = entry.beginning.shared(previous);
            previous = entry.beginning;
            if shared > aligned {
                // The letter that was too much is one of the shared ones.
                continue;
            }
            aligned = shared;
            let mut state = states[shared];
            let codes = entry.beginning.codes();
            let mut is_near = true;
            for &code in &codes[shared..entry.beginning.len()] {
                is_near = matcher.advance_by_code::<2>(&mut state, code);
                if !is_near {
                    break;
                }
                aligned += 1;
                states[aligned] = state;
            }
            if is_near {
                visit(Match {
                    beginning: entry.beginning,
                    state,
                    roots: entry.roots as usize..next.roots as usize,
                    stems: entry.stems as usize..next.stems as usize,
                });
            }
        }
    }
}

/// Finds the beginnings that have the same letters after leaving out up to two of them.
struct Signatures {
    // Bucket offsets into a flat array of beginnings. Hash collisions
    // only add candidates to the final distance check.
    offsets: Vec<u32>,
    ids: Vec<[u8; 3]>,
}

// For two edits, both beginnings can reach a common subsequence by dropping
// at most two characters each. Use a short prefix to bound index size.
fn signatures(beginning: Beginning, mask: usize, mut visit: impl FnMut(usize)) {
    let n = beginning.len();
    let codes = beginning.codes().map(u32::from);
    let chars = &codes[..n];
    // Cache the hash before each deletion. Deleting any one character
    // in a run of equal letters gives the same subsequence.
    let hash = |key: u32, ch| key.wrapping_mul(16_777_619) ^ ch;
    let mut emit = |key: u32| visit((key ^ (key >> 16)) as usize & mask);
    let mut prefix = 1;
    for i in 0..n {
        if i == 0 || chars[i] != chars[i - 1] {
            let mut middle = prefix;
            for j in i + 1..n {
                if j == i + 1 || chars[j] != chars[j - 1] {
                    emit(chars[j + 1..n].iter().copied().fold(middle, hash));
                }
                middle = hash(middle, chars[j]);
            }
            if n < PREFIX {
                emit(middle);
            }
        }
        prefix = hash(prefix, chars[i]);
    }
    if n <= PREFIX - 2 {
        emit(prefix);
    }
}

impl Signatures {
    fn new(entries: &[Entry]) -> Result<Self> {
        // Count first, then fill backwards so the same offsets double as
        // write cursors. No global sort or temporary array of (key, id) pairs.
        // At most (PREFIX + 1) * (PREFIX + 2) / 2 pairs per beginning,
        // even when all signatures collide in one bucket.
        let count = entries.len();
        let max_keys = (PREFIX + 1) * (PREFIX + 2) / 2;
        if count > (u32::MAX as usize / max_keys).min(1 << 24) {
            return Err("too many beginnings".into());
        }
        let buckets = count.next_power_of_two().min(1 << 19) * 4;
        let mask = buckets - 1;
        let mut offsets = vec![0_u32; buckets + 1];
        for entry in entries {
            signatures(entry.beginning, mask, |bucket| offsets[bucket] += 1);
        }
        let mut size = 0;
        for offset in &mut offsets {
            size += *offset;
            *offset = size;
        }
        let mut ids = vec![[0; 3]; size as usize];
        for (id, entry) in entries.iter().enumerate() {
            let [a, b, c, _] = u32::try_from(id)?.to_le_bytes();
            signatures(entry.beginning, mask, |bucket| {
                offsets[bucket] -= 1;
                ids[offsets[bucket] as usize] = [a, b, c];
            });
        }
        Ok(Self { offsets, ids })
    }

    /// The IDs in ascending order. Some of them are too different.
    fn near(&self, beginning: Beginning) -> Vec<u32> {
        let mut near = Vec::with_capacity(512);
        signatures(beginning, self.offsets.len() - 2, |bucket| {
            let range = self.offsets[bucket] as usize..self.offsets[bucket + 1] as usize;
            near.extend(
                self.ids[range]
                    .iter()
                    .map(|&[a, b, c]| u32::from_le_bytes([a, b, c, 0])),
            );
        });
        near.sort_unstable();
        near.dedup();
        near
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn signatures_match_all_deletions_including_repeated_letters() {
        for len in 0..=PREFIX {
            for pattern in 0..1 << len {
                let word: String = (0..len)
                    .map(|i| if pattern & (1 << i) == 0 { 'a' } else { 'ü' })
                    .collect();
                let mut expected = HashSet::new();
                for removed in 0_usize..1 << len {
                    if removed.count_ones() > 2 || len - removed.count_ones() as usize > PREFIX - 2
                    {
                        continue;
                    }
                    let key = word
                        .chars()
                        .enumerate()
                        .filter(|(i, _)| removed & (1 << i) == 0)
                        .fold(1_u32, |hash, (_, ch)| {
                            hash.wrapping_mul(16_777_619) ^ u32::from(ch)
                        });
                    expected.insert((key ^ (key >> 16)) as usize);
                }
                let mut actual = HashSet::new();
                signatures(Beginning::of(word.chars()), usize::MAX, |key| {
                    actual.insert(key);
                });
                assert_eq!(actual, expected, "{word}");
            }
        }
    }
}
