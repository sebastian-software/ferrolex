//! Count exact matches from aligned exports. Never drop misses or timeouts.
use crate::{Result, fs};

pub fn coverage(dir: &str) -> Result {
    let mut files = Vec::new();
    for f in fs::read_dir(dir)? {
        let p = f?.path();
        if p.extension().is_some_and(|s| s == "cases") {
            files.push(p)
        }
    }
    files.sort();
    if files.is_empty() {
        return Err("no input cases".into());
    }
    let mut table = String::from(
        "| Locale | Cases | First | Top 3 | Top 10 | Retrieved (24) |\n| --- | ---: | ---: | ---: | ---: | ---: |\n",
    );
    for f in files {
        let name = f
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("invalid locale")?;
        let inputs = fs::read_to_string(&f)?;
        let pairs = inputs
            .lines()
            .map(|line| line.split_once('\t').ok_or("missing target"))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let data = fs::read_to_string(f.with_extension("cases.out"))?;
        let [a, b, c] = score(&data, &pairs, false)?.hits;
        let found = data
            .lines()
            .zip(&pairs)
            .filter(|(row, (_, y))| row.split('\t').skip(5).take(24).any(|s| s == *y))
            .count();
        table += &format!("| {name} | {} | {a} | {b} | {c} | {found} |\n", pairs.len());
    }
    print!("{table}");
    Ok(())
}
#[derive(Default, Copy, Clone, Debug, PartialEq)]
struct Score {
    hits: [usize; 3],
    timeouts: usize,
}
impl Score {
    fn add(&mut self, target: &str, words: &[&str], timed: bool) {
        self.timeouts += usize::from(timed);
        for (n, k) in self.hits.iter_mut().zip([1, 3, 10]) {
            *n += usize::from(words.iter().take(k).any(|w| *w == target));
        }
    }
    fn cell(self) -> String {
        let [a, b, c] = self.hits;
        format!("{a} / {b} / {c} ({})", self.timeouts)
    }
}
fn score(data: &str, targets: &[(&str, &str)], reference: bool) -> Result<Score> {
    if data.lines().count() != targets.len() {
        return Err("mismatched result count".into());
    }
    let mut s = Score::default();
    for (line, &(x, y)) in data.lines().zip(targets) {
        let fields: Vec<_> = line.split('\t').collect();
        if reference {
            s.add(y, &fields, line == "#timeout")
        } else {
            if fields.len() < 5 || fields[..2] != [x, y] {
                return Err(format!("unaligned probe for {x}").into());
            }
            match fields[4] {
                "Complete" | "TimeLimitReached" => {
                    s.add(y, &fields[5..], fields[4] == "TimeLimitReached")
                }
                "AcceptedInput" | "RejectedTarget" if fields.len() == 5 => (),
                _ => return Err(format!("invalid status for {x}").into()),
            }
        }
    }
    Ok(s)
}
pub fn report(dir: &str) -> Result {
    let mut bases = Vec::new();
    for file in fs::read_dir(dir)? {
        let path = file?.path();
        if path.extension().is_some_and(|s| s == "cases") {
            bases.push(path)
        }
    }
    bases.sort();
    if bases.len() != 39 {
        return Err("expected 39 dictionary pairs".into());
    }
    let mut output = String::from(
        "# Dictionary comparison\n\nExact first / top 3 / top 10 hits (timeouts). Each timeout retains any returned suggestions. Synthetic probes use a 100 ms Ferrolex budget. Regression probes use untimed Ferrolex, native Hunspell defaults and Lucene's one-second budget. Bundle scores use isolated words. Totals count cases, including regional variants.\n",
    );
    for (split, title, engines) in [
        (
            "cases",
            "Regression pairs",
            &["Plain", "Bundle", "Hunspell", "Lucene"][..],
        ),
        ("devtest", "Synthetic errors", &["Plain", "Bundle"][..]),
    ] {
        output += &format!(
            "\n## {title}\n\n| Locale | Cases | {} |\n| --- | ---: |{}\n",
            engines.join(" | "),
            " ---: |".repeat(engines.len())
        );
        let mut sums = [Score::default(); 4];
        let mut total = 0;
        for base in &bases {
            let name = base
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or("invalid locale")?;
            let plain = fs::read_to_string(base.with_extension(format!("{split}.out")))?;
            let cases = if split == "cases" {
                fs::read_to_string(base)?
            } else {
                plain.clone()
            };
            let targets: Vec<_> = cases
                .lines()
                .map(|line| {
                    let (x, rest) = line.split_once('\t').ok_or("missing target")?;
                    Ok((x, rest.split('\t').next().unwrap()))
                })
                .collect::<Result<_>>()?;
            if targets.is_empty() || split == "devtest" && targets.len() != 1000 {
                return Err(format!("incomplete {split} for {name}").into());
            }
            total += targets.len();
            output += &format!("| {name} | {} |", targets.len());
            for (i, suffix) in [
                format!("{split}.out"),
                format!("{split}.bundle"),
                "hunspell".into(),
                "lucene".into(),
            ]
            .iter()
            .take(engines.len())
            .enumerate()
            {
                let s = score(
                    &fs::read_to_string(base.with_extension(suffix))?,
                    &targets,
                    i >= 2,
                )?;
                for (n, v) in sums[i].hits.iter_mut().zip(s.hits) {
                    *n += v
                }
                sums[i].timeouts += s.timeouts;
                output += &format!(" {} |", s.cell());
            }
            output.push('\n');
        }
        output += &format!("| Total | {total} |");
        for s in &sums[..engines.len()] {
            output += &format!(" {} |", s.cell())
        }
        output.push('\n');
    }
    print!("{output}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audited_misses_are_not_timeouts() {
        let targets = [("word", "words")];
        assert_eq!(
            score("word\twords\t\t\tAcceptedInput", &targets, false).unwrap(),
            Score::default()
        );
        assert!(score("word\twords\t\t\tUnknown", &targets, false).is_err());
    }
    #[test]
    fn paired_counts() {
        let targets = [("bad", "good"), ("foo", "bar")];
        let s = score(
            "bad\tgood\t\t\tTimeLimitReached\tother\tgood\nfoo\tbar\t\t\tComplete\tBar\n",
            &targets,
            false,
        )
        .unwrap();
        assert_eq!(s.hits, [0, 1, 1]);
        assert_eq!(s.timeouts, 1);
        assert!(
            score(
                "wrong\tgood\t\t\tComplete\nfoo\tbar\t\t\tComplete",
                &targets,
                false
            )
            .is_err()
        );
        assert!(score("good", &targets, true).is_err());
        assert_eq!(
            score("good\n#timeout\n", &targets, true).unwrap().timeouts,
            1
        );
    }
}
