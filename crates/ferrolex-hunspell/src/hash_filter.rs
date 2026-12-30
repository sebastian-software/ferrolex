//! Quick rejection of words that are not in a set.

use crate::word_storage::WordHash;

/// A set of hashes that may contain more than was added (a Bloom filter).
#[derive(Debug)]
pub(crate) struct HashFilter {
    blocks: Box<[u64]>,
}

impl HashFilter {
    const HASHES_PER_BLOCK: usize = 4;

    pub(crate) fn new(hashes: impl ExactSizeIterator<Item = WordHash>) -> Self {
        let mut filter = Self::with_capacity(hashes.len());
        for hash in hashes {
            filter.add(hash);
        }
        filter
    }

    /// An empty filter for the given number of hashes.
    pub(crate) fn with_capacity(count: usize) -> Self {
        Self {
            blocks: vec![0; count / Self::HASHES_PER_BLOCK + 1].into_boxed_slice(),
        }
    }

    pub(crate) fn add(&mut self, hash: WordHash) {
        let (block, bits) = self.place(hash);
        self.blocks[block] |= bits;
    }

    pub(crate) fn might_contain(&self, hash: WordHash) -> bool {
        let (block, bits) = self.place(hash);
        self.blocks[block] & bits == bits
    }

    /// The block for a hash and its bits there, up to four of them.
    fn place(&self, hash: WordHash) -> (usize, u64) {
        let mixed = hash.mixed();
        let block = ((mixed >> 32) * self.blocks.len() as u64) >> 32;
        let bits = (0..4).fold(0, |bits, i| bits | 1 << (mixed >> (6 * i) & 63));
        (block as usize, bits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contains_everything_that_was_added_and_little_else() {
        let hash = |number: u32| WordHash::of(&crate::to_chars(&format!("word{number}")));
        let filter = HashFilter::new((0..1000).map(hash).collect::<Vec<_>>().into_iter());
        assert!((0..1000).all(|number| filter.might_contain(hash(number))));
        let others = (1000..11_000).filter(|&number| filter.might_contain(hash(number)));
        assert!(others.count() < 200);
        assert!(!HashFilter::with_capacity(0).might_contain(hash(0)));
    }
}
