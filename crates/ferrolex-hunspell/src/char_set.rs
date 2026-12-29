//! Approximate sets of characters.

/// A set with one of 64 bits for every character of a text. Different characters can
/// have the same bit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CharSet(u64);

impl CharSet {
    pub(crate) const BITS: usize = u64::BITS as usize;

    pub(crate) fn of(text: impl IntoIterator<Item = char>) -> Self {
        Self(
            text.into_iter()
                .fold(0, |set, c| set | 1 << Self::bit_of(c)),
        )
    }

    pub(crate) fn bit_of(c: char) -> usize {
        c as usize % Self::BITS
    }

    /// Whether the set may have all characters of the other one. If not, a text with
    /// these characters cannot contain a text with the other ones.
    pub(crate) fn might_contain_all(self, other: Self) -> bool {
        other.0 & !self.0 == 0
    }

    pub(crate) fn bytes(self) -> [u8; 8] {
        self.0.to_le_bytes()
    }

    /// The bits that both sets have.
    pub(crate) fn shared_bits(self, other: Self) -> impl Iterator<Item = usize> {
        let mut rest = self.0 & other.0;
        std::iter::from_fn(move || {
            let bit = rest.trailing_zeros() as usize;
            rest &= rest.wrapping_sub(1);
            (bit < Self::BITS).then_some(bit)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_sets() {
        let set = |text: &str| CharSet::of(text.chars());
        assert!(set("abc").might_contain_all(set("cab")));
        assert!(set("abc").might_contain_all(set("")));
        assert!(!set("abc").might_contain_all(set("abd")));
        let shared: Vec<usize> = set("abc").shared_bits(set("xcb")).collect();
        assert_eq!(shared, [CharSet::bit_of('b'), CharSet::bit_of('c')]);
        assert_eq!(set("\u{3f}").shared_bits(set("\u{7f}")).count(), 1);
    }
}
