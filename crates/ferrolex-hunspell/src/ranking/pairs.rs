//! Sorted blocks of right-hand words share their left-hand word.
//! One offset pair per block bounds the linear scan after binary search.
const BLOCK_SIZE: usize = 8;

pub(super) struct Pairs {
    left: String,
    rows: String,
    ends: Box<[(u32, u32)]>,
}

fn source(text: &str) -> Option<&str> {
    let digest = text
        .lines()
        .take_while(|line| line.starts_with('#'))
        .find_map(|line| line.strip_prefix("# Source SHA-256: "))?;
    (digest.len() == 64 && digest.bytes().all(|c| c.is_ascii_hexdigit())).then_some(digest)
}

impl Pairs {
    pub(super) fn load(
        mut input: impl std::io::BufRead,
        frequencies: &str,
        language: &str,
    ) -> Option<Self> {
        let digest = source(frequencies)?;
        let mut line = String::new();
        input.read_line(&mut line).ok()?;
        if line.lines().next()? != format!("# ferrolex-pairs-v1 {language}") {
            return None;
        }
        let mut matched = false;
        let mut keys = String::new();
        let mut rows = String::new();
        let mut ends = Vec::new();
        // Refer back into the compact output to validate sort order
        // without keeping a second line buffer or copying either word.
        let mut previous_key = 0;
        let mut previous_word = 0..0;
        let mut length = 0;
        loop {
            line.clear();
            if input.read_line(&mut line).ok()? == 0 {
                break;
            }
            let row = line.strip_suffix('\n').unwrap_or(&line);
            let row = row.strip_suffix('\r').unwrap_or(row);
            if row.starts_with('#') {
                if !matched && let Some(value) = row.strip_prefix("# Source SHA-256: ") {
                    if value != digest {
                        return None;
                    }
                    matched = true;
                }
                continue;
            }
            if !matched {
                return None;
            }
            let (left, rest) = row.split_once('\t')?;
            let (right, count) = rest.split_once('\t')?;
            let previous = (&keys[previous_key..], &rows[previous_word]);
            if left.is_empty()
                || right.is_empty()
                || (left, right) <= previous
                || count.parse::<u32>().ok()? == 0
            {
                return None;
            }
            if length == BLOCK_SIZE || previous.0 != left {
                ends.push((
                    u32::try_from(keys.len()).ok()?,
                    u32::try_from(rows.len()).ok()?,
                ));
                previous_key = keys.len();
                keys.push_str(left);
                length = 0;
            }
            previous_word = rows.len()..rows.len() + right.len();
            rows.push_str(rest);
            rows.push('\n');
            length += 1;
        }
        if ends.is_empty() {
            return None;
        }
        ends.push((
            u32::try_from(keys.len()).ok()?,
            u32::try_from(rows.len()).ok()?,
        ));
        keys.shrink_to_fit();
        rows.shrink_to_fit();
        Some(Self {
            left: keys,
            rows,
            ends: ends.into_boxed_slice(),
        })
    }

    fn block(&self, index: usize) -> (&str, &str) {
        let (a, b) = self.ends[index];
        let (c, d) = self.ends[index + 1];
        (
            &self.left[a as usize..c as usize],
            &self.rows[b as usize..d as usize],
        )
    }

    pub(super) fn count(&self, left: &str, right: &str) -> u32 {
        // Find the last block whose first pair is at most the query.
        let mut low = 0;
        let mut high = self.ends.len() - 1;
        while low < high {
            let mid = low + (high - low) / 2;
            let (key, rows) = self.block(mid);
            if key < left
                || (key == left
                    && rows
                        .split_once('\t')
                        .is_some_and(|(first, _)| first <= right))
            {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        let (key, rows) = self.block(low.saturating_sub(1));
        if key != left {
            return 0;
        }
        for row in rows.lines() {
            if let Some((word, count)) = row.split_once('\t')
                && word == right
            {
                return count.parse().unwrap_or_default();
            }
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::Pairs;

    #[test]
    fn repeated_left_words_span_blocks_without_crossing_into_the_next_group() {
        use std::fmt::Write as _;
        let mut text = format!(
            "# ferrolex-pairs-v1 en\n# Source SHA-256: {}\n",
            "a".repeat(64)
        );
        let freq = text.replace("pairs", "frequency");
        for i in 1..=19 {
            writeln!(text, "a\tword{i:02}\t{i}").expect("write fixture");
        }
        text.push_str("an\tapple\t4294967295");
        let pairs = Pairs::load(text.as_bytes(), &freq, "en").expect("valid blocks");
        for i in 1..=19 {
            assert_eq!(pairs.count("a", &format!("word{i:02}")), i);
        }
        assert_eq!(pairs.count("an", "apple"), u32::MAX);
        for (left, right) in [
            ("", "word01"),
            ("a", "apple"),
            ("a", "word08z"),
            ("a", "word20"),
            ("an", "word19"),
            ("z", "apple"),
        ] {
            assert_eq!(pairs.count(left, right), 0);
        }
    }

    #[test]
    fn pairs_require_the_same_snapshot_and_sorted_unique_entries() {
        let header = format!(
            "# ferrolex-pairs-v1 de\n# Source SHA-256: {}\n",
            "a".repeat(64)
        );
        let freq = header.replace("pairs", "frequency");
        let text = format!("{header}ein\tbaum\t4\r\nim\thaus\t7\nüber\tuns\t10");
        let pairs = Pairs::load(text.as_bytes(), &freq, "de").expect("matching table");
        assert_eq!(pairs.count("ein", "baum"), 4);
        assert_eq!(pairs.count("im", "haus"), 7);
        assert_eq!(pairs.count("über", "uns"), 10);
        assert_eq!(pairs.count("haus", "im"), 0);
        assert!(Pairs::load(text.as_bytes(), &freq, "en").is_none());
        assert!(Pairs::load(text.as_bytes(), &freq.replace('a', "b"), "de").is_none());
        assert!(Pairs::load(text.as_bytes(), "", "de").is_none());
        for rows in [
            "",
            "broken",
            "a\tb\t0",
            "a\tb\t-1",
            "a\tb\t1\na\tb\t2",
            "b\tc\t1\na\tb\t2",
        ] {
            assert!(Pairs::load(format!("{header}{rows}").as_bytes(), &freq, "de").is_none());
        }
    }
}
