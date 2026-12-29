//! Keep the sorted TSV and a four-byte offset per pair.
pub(super) struct Pairs {
    text: String,
    offsets: Vec<u32>,
}

fn source(text: &str) -> Option<&str> {
    let digest = text
        .lines()
        .take_while(|line| line.starts_with('#'))
        .find_map(|line| line.strip_prefix("# Source SHA-256: "))?;
    (digest.len() == 64 && digest.bytes().all(|c| c.is_ascii_hexdigit())).then_some(digest)
}

impl Pairs {
    pub(super) fn load(text: String, frequencies: &str, language: &str) -> Option<Self> {
        if text.lines().next()? != format!("# ferrolex-pairs-v1 {language}")
            || source(&text)? != source(frequencies)?
        {
            return None;
        }
        let mut offsets = Vec::new();
        let mut previous = ("", "");
        let mut offset = 0;
        for row in text.split_inclusive('\n') {
            if !row.starts_with('#') {
                let (left, rest) = row.trim_end_matches(['\r', '\n']).split_once('\t')?;
                let (right, count) = rest.split_once('\t')?;
                if left.is_empty()
                    || right.is_empty()
                    || (left, right) <= previous
                    || count.parse::<u32>().ok()? == 0
                {
                    return None;
                }
                offsets.push(u32::try_from(offset).ok()?);
                previous = (left, right);
            }
            offset += row.len();
        }
        if offsets.is_empty() {
            return None;
        }
        Some(Self { text, offsets })
    }

    pub(super) fn count(&self, left: &str, right: &str) -> u32 {
        let row = |offset: u32| self.text[offset as usize..].split('\t');
        let Ok(i) = self.offsets.binary_search_by(|&offset| {
            let mut fields = row(offset);
            (
                fields.next().unwrap_or_default(),
                fields.next().unwrap_or_default(),
            )
                .cmp(&(left, right))
        }) else {
            return 0;
        };
        self.text[self.offsets[i] as usize..]
            .lines()
            .next()
            .and_then(|line| line.rsplit_once('\t'))
            .and_then(|(_, count)| count.parse().ok())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::Pairs;

    #[test]
    fn pairs_require_the_same_snapshot_and_sorted_unique_entries() {
        let header = format!(
            "# ferrolex-pairs-v1 de\n# Source SHA-256: {}\n",
            "a".repeat(64)
        );
        let freq = header.replace("pairs", "frequency");
        let text = format!("{header}ein\tbaum\t4\r\nim\thaus\t7\nüber\tuns\t10");
        let pairs = Pairs::load(text.clone(), &freq, "de").expect("matching table");
        assert_eq!(pairs.count("ein", "baum"), 4);
        assert_eq!(pairs.count("im", "haus"), 7);
        assert_eq!(pairs.count("über", "uns"), 10);
        assert_eq!(pairs.count("haus", "im"), 0);
        assert!(Pairs::load(text.clone(), &freq, "en").is_none());
        assert!(Pairs::load(text.clone(), &freq.replace('a', "b"), "de").is_none());
        assert!(Pairs::load(text, "", "de").is_none());
        for rows in [
            "",
            "broken",
            "a\tb\t0",
            "a\tb\t-1",
            "a\tb\t1\na\tb\t2",
            "b\tc\t1\na\tb\t2",
        ] {
            assert!(Pairs::load(format!("{header}{rows}"), &freq, "de").is_none());
        }
    }
}
