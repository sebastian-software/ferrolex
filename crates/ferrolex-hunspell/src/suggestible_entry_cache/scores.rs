//! Fast arithmetic with one small score for each word of a section.
//!
//! The arrays have fixed sizes, so that the compiler uses vector instructions.

/// How many words are next to each other in a [`Block`].
pub(super) const BLOCK: usize = 64;

/// The scores of some words.
pub(super) type Block = [u8; BLOCK];

/// How many words have a bit in [`Bits`].
pub(super) const GROUP: usize = 8 * BLOCK;

/// Tells for the words of eight blocks whether they contain a text. The first bits of
/// all bytes belong to the first block, the second bits to the second one, and so on.
/// Thereby a shift and a mask are enough to turn the bits of a block into numbers.
pub(super) type Bits = [u8; BLOCK];

/// Sets the bit of a word.
pub(super) fn set_bit(row: &mut [Bits], word: usize) {
    row[word / GROUP][word % BLOCK] |= 1 << (word % GROUP / BLOCK);
}

/// Adds to the score of each word how many of the rows contain it. The number of blocks
/// has to be a multiple of eight.
pub(super) fn add_rows(blocks: &mut [Block], rows: &[&[Bits]]) {
    debug_assert_eq!(blocks.len() % 8, 0);
    let (groups, _) = blocks.as_chunks_mut::<8>();
    for (group, blocks) in groups.iter_mut().enumerate() {
        // Two bits can count three rows, and four bits can count 15 of them.
        for rows in rows.chunks(15) {
            let mut fours = [[0; BLOCK]; 4];
            for rows in rows.chunks(3) {
                let mut twos = [[0; BLOCK]; 2];
                for row in rows {
                    let bits = &row[group];
                    for i in 0..BLOCK {
                        twos[0][i] += bits[i] & 0b0101_0101;
                        twos[1][i] += (bits[i] >> 1) & 0b0101_0101;
                    }
                }
                for i in 0..BLOCK {
                    fours[0][i] += twos[0][i] & 0b0011_0011;
                    fours[1][i] += twos[1][i] & 0b0011_0011;
                    fours[2][i] += (twos[0][i] >> 2) & 0b0011_0011;
                    fours[3][i] += (twos[1][i] >> 2) & 0b0011_0011;
                }
            }
            for (block, fours) in fours.iter().enumerate() {
                for i in 0..BLOCK {
                    blocks[block][i] += fours[i] & 0b0000_1111;
                    blocks[block + 4][i] += fours[i] >> 4;
                }
            }
        }
    }
}

/// The scores of the words in a section.
pub(super) struct Scores {
    pub(super) blocks: Vec<Block>,
    /// The best score in each block. Most blocks have none that is good enough.
    pub(super) best: Vec<u8>,
}

impl Scores {
    pub(super) fn new(blocks: Vec<Block>) -> Self {
        let best_of = |block: &Block| block.iter().fold(0, |best: u8, &score| best.max(score));
        let best = blocks.iter().map(best_of).collect();
        Self { blocks, best }
    }

    /// How many of the scores are at least the minimum.
    pub(super) fn count_reaching(&self, minimum: u8) -> usize {
        let blocks = self.best.iter().zip(&self.blocks);
        blocks
            .filter(|&(&best, _)| best >= minimum)
            .map(|(_, block)| {
                let count: u8 = block.iter().map(|&score| u8::from(score >= minimum)).sum();
                usize::from(count)
            })
            .sum()
    }
}

// Compare eight upper bounds in parallel. Setting each high bit before
// subtracting prevents borrows between bytes. Always retain bounds >= 128
// and round larger cutoffs down. The processor checks survivors exactly.
pub(super) fn survivors(bounds: [u8; 8], minimum: i32) -> u64 {
    const HIGH: u64 = 0x8080_8080_8080_8080;
    let cutoff = u8::try_from(minimum.clamp(0, 127)).expect("seven bits");
    let values = u64::from_le_bytes(bounds);
    let diff = (values | HIGH) - u64::from_le_bytes([cutoff; 8]);
    (diff | values) & HIGH
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_comparison_preserves_ties_and_never_skips_a_competitor() {
        for minimum in -2..=215 {
            for n in 0..=u8::MAX {
                let bounds = [n, 0, 127, 128, 255, 1, n, 0];
                let mask = survivors(bounds, minimum);
                for (i, bound) in bounds.into_iter().enumerate() {
                    assert_eq!(
                        mask & (128 << (8 * i)) != 0,
                        i32::from(bound) >= minimum.min(127)
                    );
                }
            }
        }
    }

    #[test]
    fn rows_are_counted_for_each_word() {
        // The first word is in all rows, and the others in fewer and fewer of them.
        const WORDS: usize = 2 * GROUP;
        let contains = |row: usize, word: usize| (row * 7 + word * 13) % 101 >= word / 11;
        let rows: Vec<Vec<Bits>> = (0..189)
            .map(|row| {
                let mut bits = vec![[0; BLOCK]; 2];
                for word in (0..WORDS).filter(|&word| contains(row, word)) {
                    set_bit(&mut bits, word);
                }
                bits
            })
            .collect();
        let rows: Vec<&[Bits]> = rows.iter().map(Vec::as_slice).collect();
        for count in [0, 1, 2, 3, 4, 14, 15, 16, 45, 46, 189] {
            let mut blocks = vec![[2; BLOCK]; 16];
            add_rows(&mut blocks, &rows[..count]);
            let expected: Vec<usize> = (0..WORDS)
                .map(|word| 2 + (0..count).filter(|&row| contains(row, word)).count())
                .collect();
            let actual: Vec<usize> = blocks.as_flattened().iter().map(|&n| n.into()).collect();
            assert_eq!(actual, expected);

            let scores = Scores::new(blocks);
            for minimum in 0..=u8::MAX {
                let reaching = expected.iter().filter(|&&n| n >= minimum.into());
                assert_eq!(scores.count_reaching(minimum), reaching.count());
            }
        }
    }
}
