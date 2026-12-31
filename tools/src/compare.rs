//! Compare the first suggestions of two builds on several samples at once.
use crate::{Command, Result, corpus};
use std::{collections::BTreeMap, io::Write, path::Path, process::Stdio, thread};

/// Typos with their intended words, by locale and sample.
type Samples = BTreeMap<String, BTreeMap<String, Vec<[String; 2]>>>;

/// Rows have a locale, a typo and a target. Without the locale, the path needs to be
/// `<locale>/tests/typos.tsv`, as in ferrolex-words.
fn read(path: &str, samples: &mut Samples) -> Result {
    let file = Path::new(path);
    let folder = file.parent().filter(|folder| folder.ends_with("tests"));
    let folder = folder.and_then(Path::parent).and_then(Path::file_name);
    let folder = folder.and_then(|name| name.to_str());
    let name = file
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("bad name")?;
    for row in corpus::rows(file)? {
        let (locale, typo, target) = match (&row[..], folder) {
            ([locale, typo, target], _) => (&locale[..], typo, target),
            ([typo, target], Some(locale)) => (locale, typo, target),
            _ => return Err(format!("{path}: expected locale, typo and target").into()),
        };
        let locale = samples.entry(locale.into()).or_default();
        let sample = locale.entry(name.into()).or_default();
        sample.push([typo.clone(), target.clone()]);
    }
    Ok(())
}

/// One list of suggestions per typo, in the format of `measure_bundle`.
fn suggest(program: &str, bundles: &str, locale: &str, typos: &[&str]) -> Result<Vec<String>> {
    let mut input = tempfile::Builder::new().suffix(".tsv").tempfile()?;
    for typo in typos {
        writeln!(input, "{locale}\t{typo}")?;
    }
    input.flush()?;
    let affixes = Path::new(bundles)
        .join(locale)
        .join(format!("{locale}.aff"));
    let output = Command::new(program)
        .args([&affixes, input.path()])
        .stderr(Stdio::inherit())
        .output()?;
    let lists: Vec<_> = String::from_utf8(output.stdout)?
        .lines()
        .map(String::from)
        .collect();
    if !output.status.success() || lists.len() != typos.len() {
        return Err(format!("{program}: invalid results for {locale}").into());
    }
    Ok(lists)
}

#[derive(Debug, Default, PartialEq)]
struct Score {
    first: [usize; 2],
    listed: [usize; 2],
    won: usize,
    lost: Vec<String>,
}

fn score(pairs: &[[String; 2]], old: &[String], new: &[String]) -> Score {
    let mut score = Score::default();
    for ([typo, target], lists) in pairs.iter().zip(old.iter().zip(new)) {
        let target = format!("{target:?}");
        let lists = [lists.0, lists.1];
        let first = lists.map(|list| list[1..].starts_with(&target));
        for i in 0..2 {
            score.first[i] += usize::from(first[i]);
            score.listed[i] += usize::from(lists[i].contains(&target));
        }
        match first {
            [false, true] => score.won += 1,
            [true, false] => {
                let list: Vec<_> = lists[1].split(", ").take(3).collect();
                score
                    .lost
                    .push(format!("{typo} {target}: {}", list.join(", ")));
            }
            _ => {}
        }
    }
    score
}

pub fn run(old: &str, new: &str, bundles: &str, files: &[&str]) -> Result {
    let mut samples = Samples::new();
    for file in files {
        read(file, &mut samples)?;
    }
    samples.retain(|locale, _| Path::new(bundles).join(locale).is_dir());
    if samples.is_empty() {
        return Err("no pairs for these bundles".into());
    }
    let mut table = String::from(
        "| Locale | Sample | Pairs | First before | First now | Won | Lost | Listed before | Listed now |\n| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n",
    );
    let mut lost = String::new();
    for (locale, samples) in &samples {
        let typos: Vec<_> = samples.values().flatten().map(|p| &p[0][..]).collect();
        let lists = thread::scope(|scope| {
            [old, new]
                .map(|program| {
                    let typos = &typos;
                    // The error type cannot be sent to another thread.
                    scope.spawn(move || {
                        suggest(program, bundles, locale, typos).map_err(|e| e.to_string())
                    })
                })
                .map(|run| run.join().expect("the thread does not panic"))
        });
        let [old, new] = lists;
        let (old, new) = (old?, new?);
        let mut start = 0;
        for (name, pairs) in samples {
            let range = start..start + pairs.len();
            start = range.end;
            let s = score(pairs, &old[range.clone()], &new[range]);
            let [a, b] = s.first;
            let [c, d] = s.listed;
            table += &format!(
                "| {locale} | {name} | {} | {a} | {b} | {} | {} | {c} | {d} |\n",
                pairs.len(),
                s.won,
                s.lost.len()
            );
            // Nobody should tune the ranking on these cases, so do not show them.
            if !name.contains("blind") && !name.contains("independent") {
                for line in s.lost {
                    lost += &format!("- {locale} {name}: {line}\n");
                }
            }
        }
    }
    println!("{table}");
    if !lost.is_empty() {
        println!("No longer first:\n\n{lost}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn read_locales_from_rows_or_from_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("de_AT/tests");
        fs::create_dir_all(&folder).unwrap();
        let [typos, phrases, bad] = ["typos", "phrases", "bad"].map(|name| {
            folder
                .join(name)
                .with_extension("tsv")
                .display()
                .to_string()
        });
        fs::write(&typos, "# typos\nPickrel\tPickerl\n").unwrap();
        fs::write(&phrases, "de_AT\tamLand\tam Land\nen_US\talot\ta lot\n").unwrap();
        fs::write(&bad, "word\n").unwrap();
        let mut samples = Samples::new();
        read(&typos, &mut samples).unwrap();
        read(&phrases, &mut samples).unwrap();
        assert_eq!(samples["de_AT"]["typos"], [["Pickrel", "Pickerl"]]);
        assert_eq!(samples["de_AT"]["phrases"], [["amLand", "am Land"]]);
        assert_eq!(samples["en_US"]["phrases"], [["alot", "a lot"]]);
        assert!(read(&bad, &mut samples).is_err());
        let elsewhere = dir.path().join("typos.tsv");
        fs::write(&elsewhere, "Pickrel\tPickerl\n").unwrap();
        assert!(read(elsewhere.to_str().unwrap(), &mut samples).is_err());
    }

    #[test]
    fn count_exact_words_that_moved() {
        let pairs = [
            ("alot", "a lot"),
            ("teh", "the"),
            ("ab", "abc"),
            ("x", "xy"),
        ]
        .map(|(a, b)| [a.to_string(), b.to_string()]);
        let old = [r#"["lot", "a lot"]"#, r#"["the"]"#, r#"["abcd"]"#, "[]"];
        let new = [
            r#"["a lot", "lot"]"#,
            r#"["tea", "the", "to", "ten"]"#,
            r#"["abcd", "abc"]"#,
            "[]",
        ];
        let [old, new] = [old, new].map(|lists| lists.map(String::from));
        let expected = Score {
            first: [1, 1],
            listed: [2, 3],
            won: 1,
            lost: vec![r#"teh "the": ["tea", "the", "to""#.into()],
        };
        assert_eq!(score(&pairs, &old, &new), expected);
    }
}
