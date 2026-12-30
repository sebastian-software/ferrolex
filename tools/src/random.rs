//! Reproduce the original Lucene fixture stream, including its string seed,
//! 53-bit draws and rejection sampling. Only intended for test data.
use super::{Result, fs};
use sha2::{Digest, Sha512};
use std::path::Path;

pub(crate) struct Stream {
    state: [u32; 624],
    index: usize,
}
impl Stream {
    fn new(name: &str) -> Self {
        let mut bytes = name.as_bytes().to_vec();
        bytes.extend(Sha512::digest(name));
        bytes.reverse();
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        let keys: Vec<_> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u32::from_le_bytes(*p))
            .collect();
        Self::seed(&keys)
    }
    pub(crate) fn seed(keys: &[u32]) -> Self {
        let mut state = [0u32; 624];
        state[0] = 19650218;
        let mix = |n: u32, m: u32| (n ^ (n >> 30)).wrapping_mul(m);
        for i in 1..624 {
            state[i] = mix(state[i - 1], 1812433253).wrapping_add(i as u32);
        }
        let mut i = 1;
        for step in 0..1247 {
            let j = step % keys.len();
            state[i] = if step < 624 {
                (state[i] ^ mix(state[i - 1], 1664525))
                    .wrapping_add(keys[j])
                    .wrapping_add(j as u32)
            } else {
                (state[i] ^ mix(state[i - 1], 1566083941)).wrapping_sub(i as u32)
            };
            i += 1;
            if i == 624 {
                state[0] = state[623];
                i = 1;
            }
        }
        state[0] = 1 << 31;
        Self { state, index: 624 }
    }
    fn next(&mut self) -> u32 {
        if self.index == 624 {
            for i in 0..624 {
                let bits = (self.state[i] & 0x80000000) | (self.state[(i + 1) % 624] & 0x7fffffff);
                self.state[i] = self.state[(i + 397) % 624]
                    ^ (bits >> 1)
                    ^ if bits & 1 == 0 { 0 } else { 0x9908b0df };
            }
            self.index = 0;
        }
        let mut x = self.state[self.index];
        self.index += 1;
        x ^= x >> 11;
        x ^= (x << 7) & 0x9d2c5680;
        x ^= (x << 15) & 0xefc60000;
        x ^ (x >> 18)
    }
    fn draw(&mut self) -> f64 {
        let bits = (u64::from(self.next() >> 5) << 26) | u64::from(self.next() >> 6);
        bits as f64 / 9007199254740992.
    }
    fn chance(&mut self, p: f64) -> bool {
        self.draw() < p
    }
    pub(crate) fn below(&mut self, n: usize) -> usize {
        loop {
            let x = (self.next() >> (n as u32).leading_zeros()) as usize;
            if x < n {
                return x;
            }
        }
    }
    fn pick<T>(&mut self, values: &[T]) -> T
    where
        T: Clone,
    {
        values[self.below(values.len())].clone()
    }
    fn word(&mut self, chars: &[char], min: usize, max: usize) -> String {
        (0..min + self.below(max - min + 1))
            .map(|_| self.pick(chars))
            .collect()
    }
    fn flags(&mut self, flags: &[String], sep: &str, max: usize) -> String {
        (0..=self.below(max))
            .map(|_| self.pick(flags))
            .collect::<Vec<_>>()
            .join(sep)
    }
}

fn table(lines: &mut Vec<String>, name: &str, rows: Vec<String>) {
    lines.push(format!("{name} {}", rows.len()));
    lines.extend(rows.into_iter().map(|r| format!("{name} {r}")));
}

fn generate(name: &str) -> (String, String) {
    let mut r = Stream::new(name);
    let alphabet = r.pick(&[
        "ab", "abc", "abs", "aeis", "absß", "abcdefg", "aöü", "iıab", "ab'", "ab-",
    ]);
    let letters: Vec<_> = alphabet.chars().collect();
    let first = letters[0];
    let last = *letters.last().unwrap();
    let kind = r.pick(&["", "", "long", "num", "UTF-8"]);
    let compounds = r.chance(0.45);
    let flag = |n: u8| match kind {
        "num" => n.to_string(),
        "long" => format!("{}x", char::from(b'A' + n)),
        _ => char::from(b'A' + n).to_string(),
    };
    let sep = if kind == "num" { "," } else { "" };
    let mut flags: Vec<_> = (0..6).map(flag).collect();
    let mut lines = vec!["SET UTF-8".to_owned()];
    if !kind.is_empty() {
        lines.push(format!("FLAG {kind}"));
    }
    if r.chance(0.15) {
        lines.push(format!(
            "LANG {}",
            r.pick(&["de_DE", "tr_TR", "hu_HU", "en_US"])
        ));
    }
    for (i, key) in [
        "NEEDAFFIX",
        "ONLYINCOMPOUND",
        "CIRCUMFIX",
        "KEEPCASE",
        "FORBIDDENWORD",
        "NOSUGGEST",
        "SUBSTANDARD",
        "FORCEUCASE",
        "COMPOUNDFLAG",
        "COMPOUNDBEGIN",
        "COMPOUNDMIDDLE",
        "COMPOUNDEND",
        "COMPOUNDPERMITFLAG",
        "COMPOUNDFORBIDFLAG",
    ]
    .iter()
    .enumerate()
    {
        if (compounds || !key.contains("COMPOUND"))
            && r.chance(if *key == "COMPOUNDFLAG" { 0.7 } else { 0.4 })
        {
            let f = flag(10 + i as u8);
            lines.push(format!("{key} {f}"));
            flags.push(f);
        }
    }
    for (key, p) in [
        ("COMPLEXPREFIXES", 0.1),
        ("FULLSTRIP", 0.3),
        ("CHECKSHARPS", if alphabet.contains('ß') { 0.2 } else { 0. }),
    ] {
        if r.chance(p) {
            lines.push(key.into());
        }
    }
    if compounds {
        for key in [
            "CHECKCOMPOUNDDUP",
            "CHECKCOMPOUNDCASE",
            "CHECKCOMPOUNDTRIPLE",
            "SIMPLIFIEDTRIPLE",
            "CHECKCOMPOUNDREP",
        ] {
            if r.chance(0.2) {
                lines.push(key.into());
            }
        }
        if r.chance(0.7) {
            lines.push(format!("COMPOUNDMIN {}", 1 + r.below(3)));
        }
        if r.chance(0.2) {
            lines.push(format!("COMPOUNDWORDMAX {}", 1 + r.below(4)));
        }
        if r.chance(0.3) {
            table(
                &mut lines,
                "COMPOUNDRULE",
                (0..=r.below(3))
                    .map(|_| {
                        (0..=r.below(4))
                            .map(|_| format!("({}){}", flags[r.below(6)], r.pick(&["", "*", "?"])))
                            .collect()
                    })
                    .collect(),
            );
        }
        if r.chance(0.3) {
            table(
                &mut lines,
                "CHECKCOMPOUNDPATTERN",
                (0..=r.below(3))
                    .map(|_| {
                        let end = r.word(&letters, 1, 2)
                            + &r.pick(&[String::new(), format!("/{}", flags[0])]);
                        let options = [
                            r.word(&letters, 1, 2),
                            format!("{}/{}", r.word(&letters, 0, 1), flags[1]),
                        ];
                        let begin = r.pick(&options);
                        let extra = format!(" {}", r.word(&letters, 1, 2));
                        format!("{end} {begin}{}", r.pick(&["", &extra]))
                    })
                    .collect(),
            );
        }
    }
    let plain = alphabet.trim_matches(['-', '\'']);
    let keys: Vec<_> = plain.chars().collect();
    if r.chance(0.7) {
        lines.push(format!("TRY {plain}{}", r.pick(&["", "xy", "A"])));
    }
    if r.chance(0.2) {
        lines.push(format!("KEY {}{}|{plain}", r.pick(&keys), r.pick(&keys)));
    }
    if r.chance(0.4) {
        table(
            &mut lines,
            "REP",
            (0..=r.below(4))
                .map(|_| {
                    let part = format!(
                        "{}{}{} {}",
                        r.pick(&["", "^"]),
                        r.word(&letters, 1, 3),
                        r.pick(&["", "$"]),
                        r.word(&letters, 1, 3)
                    );
                    let extra = format!("_{}", r.word(&letters, 1, 2));
                    part + r.pick(&["", &extra])
                })
                .collect(),
        );
    }
    if r.chance(0.4) {
        table(
            &mut lines,
            "MAP",
            (0..=r.below(2))
                .map(|_| {
                    let options = [
                        alphabet.to_owned(),
                        format!("{first}({})", r.word(&letters, 1, 2)),
                        format!(
                            "({})({}){last}",
                            r.word(&letters, 1, 2),
                            r.word(&letters, 1, 2)
                        ),
                    ];
                    r.pick(&options)
                })
                .collect(),
        );
    }
    if r.chance(0.2) {
        let end = keys.last().unwrap();
        let mut breaks = vec![
            "-".into(),
            "'".into(),
            first.to_string(),
            format!("^{first}"),
            format!("{end}$"),
            plain.to_owned(),
        ];
        table(
            &mut lines,
            "BREAK",
            (0..=r.below(3))
                .map(|_| breaks.swap_remove(r.below(breaks.len())))
                .collect(),
        );
    }
    if r.chance(0.2) {
        lines.push(format!("MAXNGRAMSUGS {}", r.below(7)));
    }
    if r.chance(0.1) {
        lines.push(format!("MAXDIFF {}", r.below(11)));
    }
    for key in ["ONLYMAXDIFF", "NOSPLITSUGS"] {
        if r.chance(0.1) {
            lines.push(key.into());
        }
    }
    if r.chance(0.1) {
        lines.push(format!("IGNORE {}", r.pick(&['\'', '-', last])));
    }
    for key in ["ICONV", "OCONV"] {
        if r.chance(0.12) {
            let sources: std::collections::BTreeSet<_> =
                (0..=r.below(3)).map(|_| r.word(&letters, 1, 2)).collect();
            table(
                &mut lines,
                key,
                sources
                    .into_iter()
                    .map(|s| format!("{s} {}", r.word(&letters, 1, 2)))
                    .collect(),
            );
        }
    }
    for f in &flags[..6] {
        let kind = r.pick(&["PFX", "SFX", "SFX"]);
        let mut rules = Vec::new();
        for _ in 0..=r.below(4) {
            let alt = r.word(&letters, 1, 2);
            let strip = r.pick(&["0", "0", &alt]);
            let options = [
                "0".into(),
                r.word(&letters, 1, 3),
                r.word(&letters, 1, 2),
                r.word(&letters, 1, 1),
            ];
            let mut text = r.pick(&options);
            if r.chance(0.4) {
                text.push('/');
                text += &r.flags(&flags, sep, 3);
            }
            let mut cond = r.pick(&[
                ".".into(),
                ".".into(),
                format!("[{first}]"),
                format!("[^{first}]"),
                last.to_string(),
                format!("[{alphabet}]{first}"),
            ]);
            if strip != "0" && cond != "." && r.chance(0.7) {
                cond = strip.into();
            }
            rules.push(format!("{kind} {f} {strip} {text} {cond}"));
        }
        lines.push(format!(
            "{kind} {f} {} {}",
            r.pick(&["Y", "Y", "N"]),
            rules.len()
        ));
        lines.extend(rules);
    }
    let morph = r.chance(0.25);
    let longest = r.pick(&[3, 5, 9]);
    let most = r.pick(&[60, 60, 60, 400]);
    let count = 1 + r.below(most);
    let mut entries = vec![count.to_string()];
    for _ in 0..count {
        let mut word = r.word(&letters, 1, longest);
        let case = r.draw();
        if case < 0.15 || (0.2..0.24).contains(&case) {
            let i = if case < 0.15 { 0 } else { 2 };
            if let Some((at, ch)) = word.char_indices().nth(i) {
                let title = if ch == 'ß' {
                    "Ss".into()
                } else {
                    ch.to_uppercase().collect::<String>()
                };
                word.replace_range(at..at + ch.len_utf8(), &title);
            }
        } else if case < 0.2 {
            word = word.to_uppercase();
        } else if case < 0.27 {
            word.push(' ');
            word += &r.word(&letters, 1, 3);
        }
        if r.chance(0.7) {
            word.push('/');
            word += &r.flags(&flags, sep, 4);
        }
        if morph && r.chance(0.5) {
            let fields = [
                "po:noun".into(),
                format!("st:{}", r.word(&letters, 1, 3)),
                format!("ph:{}", r.word(&letters, 2, 4)),
            ];
            word.push(' ');
            word += &r.pick(&fields);
        }
        entries.push(word);
    }
    (lines.join("\n") + "\n", entries.join("\n") + "\n")
}
pub fn write(dir: &str, count: &str, seed: i64) -> Result {
    let dir = Path::new(dir);
    fs::create_dir_all(dir)?;
    for i in 0..count.parse::<usize>()? {
        let name = format!("random_{seed}_{i:04}");
        let (aff, dic) = generate(&name);
        fs::write(dir.join(format!("{name}.aff")), aff)?;
        fs::write(dir.join(format!("{name}.dic")), dic)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::Sha256;

    #[test]
    fn original_seed_fixture() {
        let (aff, dic) = generate("random_1_0000");
        assert_eq!(
            format!("{:x}", Sha256::digest(aff)),
            "dbb711fe0c9a894881148c4c778fc623d21db0636810de5b1e417116e936ba3a"
        );
        assert_eq!(
            format!("{:x}", Sha256::digest(dic)),
            "d0ef18eca91a1831ce04614a72e37a33291c02744ea5378060096bc443ee071e"
        );
    }
}
