//! Prepare fixed spelling probes without distributing the original documents.
#[cfg(feature = "datasets")]
pub mod datasets;
pub mod reserve;
use super::{Command, Result, Value, fs};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Stdio,
};
type Pairs = Vec<(String, String)>;
type Words = BTreeSet<String>;

pub(crate) fn verify(path: &Path, digest: &str) -> Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    if format!("{:x}", Sha256::digest(&bytes)) != digest {
        return Err(format!("changed snapshot: {}", path.display()).into());
    }
    Ok(bytes)
}
pub(crate) fn fold(s: &str) -> String {
    s.to_lowercase().replace('ß', "ss").replace('ς', "σ")
}

fn merlin(path: &Path, language: &str, label: &str) -> Result<Pairs> {
    let bytes = verify(
        path,
        "9113f045f28c07420c09e39ae8e3f4cf02ad27f22c57640e7a421cefb4476b8b",
    )?;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let mut pairs = Vec::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        if !file.name()?.contains(&format!("/{language}/")) || !file.name()?.ends_with(".exb") {
            continue;
        }
        let mut xml = String::new();
        file.read_to_string(&mut xml)?;
        let xml = xml.replace(">&</event>", ">&amp;</event>");
        let doc = roxmltree::Document::parse(&xml)?;
        let mut spans = BTreeMap::new();
        for tier in doc.descendants().filter(|n| n.has_tag_name("tier")) {
            let column = match tier.attribute("category") {
                Some("tok") => 0,
                Some("TH1") => 1,
                Some("markable_scheme") => 2,
                _ => continue,
            };
            for event in tier.children().filter(|n| n.has_tag_name("event")) {
                let key = (event.attribute("start"), event.attribute("end"));
                let values = spans
                    .entry(key)
                    .or_insert_with(|| [Words::new(), Words::new(), Words::new()]);
                values[column].insert(event.text().unwrap_or("").into());
            }
        }
        for [a, b, labels] in spans.into_values() {
            if a.len() == 1 && b.len() == 1 && labels.contains(label) {
                pairs.push((a.into_iter().next().unwrap(), b.into_iter().next().unwrap()));
            }
        }
    }
    Ok(pairs)
}

fn native(dir: &Path, locale: &str, mode: &str, words: &[String]) -> Result<Vec<String>> {
    let mut input = tempfile::tempfile()?;
    for w in words {
        writeln!(input, "{w}")?;
    }
    std::io::Seek::rewind(&mut input)?;
    let checker = if dir.ends_with("all35") {
        dir.with_file_name("hunspell").join("check")
    } else {
        PathBuf::from("target/hunspell/check")
    };
    let result = Command::new(checker)
        .arg(mode)
        .arg(dir.join(format!("{locale}.aff")))
        .arg(dir.join(format!("{locale}.dic")))
        .stdin(input)
        .stderr(Stdio::inherit())
        .output()?;
    let rows: Vec<_> = String::from_utf8(result.stdout)?
        .lines()
        .map(String::from)
        .collect();
    if !result.status.success() || rows.len() != words.len() {
        return Err(format!("{locale}: invalid Hunspell results").into());
    }
    Ok(rows)
}

fn extract(rows: Pairs, excluded: &Words, dir: &Path, locale: &str) -> Result<Pairs> {
    let mut changes = BTreeMap::<String, Words>::new();
    for (a, b) in rows {
        if !a.is_empty()
            && !b.is_empty()
            && a.chars().chain(b.chars()).all(char::is_alphabetic)
            && fold(&a) != fold(&b)
        {
            changes.entry(a).or_default().insert(b);
        }
    }
    let pairs: Pairs = changes
        .into_iter()
        .filter(|(_, v)| v.len() == 1)
        .map(|(a, v)| (a, v.into_iter().next().unwrap()))
        .collect();
    let n = pairs.len();
    let fresh: Pairs = pairs
        .into_iter()
        .filter(|(a, b)| !excluded.contains(&fold(a)) && !excluded.contains(&fold(b)))
        .collect();
    let words: Vec<_> = fresh
        .iter()
        .flat_map(|(a, b)| [a.clone(), b.clone()])
        .collect::<Words>()
        .into_iter()
        .collect();
    let results = native(dir, locale, "spell", &words)?;
    let accepted: BTreeMap<_, _> = words.into_iter().zip(results).collect();
    let len = fresh.len();
    let eligible: Pairs = fresh
        .into_iter()
        .filter(|(a, b)| accepted[a] == "0" && accepted[b] == "1")
        .collect();
    println!(
        "{locale} unambiguous {n} fresh {len} eligible {}",
        eligible.len()
    );
    if eligible.is_empty() {
        return Err("empty sample".into());
    }
    Ok(eligible)
}

pub(crate) fn rows(path: impl AsRef<Path>) -> Result<Vec<Vec<String>>> {
    Ok(fs::read_to_string(path)?
        .lines()
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .map(|l| l.split('\t').map(String::from).collect())
        .collect())
}

pub(crate) fn excluded_words() -> Result<Words> {
    let mut excluded = Words::new();
    for entry in fs::read_dir("tests/data")? {
        let path = entry?.path();
        if path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("misspellings")
            && path.extension().is_some_and(|s| s == "tsv")
        {
            for row in rows(path)? {
                excluded.extend(row[1..].iter().map(|w| fold(w)));
            }
        }
    }
    Ok(excluded)
}

pub fn observed(toefl: &str, archive: &str, dir: &str, score: bool) -> Result {
    let excluded = excluded_words()?;
    let raw = verify(
        Path::new(toefl),
        "5c10e36886fdba25e4c78ace49c0ade6a97fe87ac1f1d9f7d50efac784eccb05",
    )?;
    let english = std::str::from_utf8(&raw)?
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<_> = line.split('\t').collect();
            (fields.get(3) == Some(&"M") && fields.len() >= 5)
                .then(|| (fields[2].into(), fields[4].into()))
        })
        .collect();
    let mut text = String::from(
        "# Adapted error pairs, CC BY-SA 4.0 https://creativecommons.org/licenses/by-sa/4.0/\n# Flor, Fried and Rozovskaya, TOEFL-Spell https://github.com/EducationalTestingService/TOEFL-Spell\n# Wisniewski et al., MERLIN v1.2 https://hdl.handle.net/20.500.12124/59\n",
    );
    for (locale, items) in [
        ("en_US", english),
        ("de_DE", merlin(Path::new(archive), "german", "O_Graph")?),
    ] {
        let pairs = extract(items, &excluded, Path::new(dir), locale)?;
        for (x, y) in &pairs {
            text += &format!("{locale}\t{x}\t{y}\n");
        }
        if score {
            let suggestions = native(
                Path::new(dir),
                locale,
                "all",
                &pairs.iter().map(|p| p.0.clone()).collect::<Vec<_>>(),
            )?;
            let hits = [1, 3, usize::MAX].map(|n| {
                pairs
                    .iter()
                    .zip(&suggestions)
                    .filter(|((_, goal), line)| line.split('\t').take(n).any(|s| s == goal))
                    .count()
            });
            println!(
                "{locale} Hunspell {} {} {} {}",
                pairs.len(),
                hits[0],
                hits[1],
                hits[2]
            );
        }
    }
    println!("target/observed.tsv {:x}", Sha256::digest(&text));
    fs::write("target/observed.tsv", text)?;
    Ok(())
}

pub fn pilot(archive: &str, dir: &str, words: &str) -> Result {
    let mut text = String::from(
        "# Wisniewski et al., MERLIN v1.2 https://hdl.handle.net/20.500.12124/59\n# Adapted error pairs, CC BY-SA 4.0 https://creativecommons.org/licenses/by-sa/4.0/\n",
    );
    for (locale, language) in [("it_IT", "italian"), ("cs_CZ", "czech")] {
        let excluded = rows(Path::new(words).join(format!("languages/{locale}/tests/typos.tsv")))?
            .into_iter()
            .flatten()
            .map(|w| fold(&w))
            .collect();
        for (a, b) in extract(
            merlin(Path::new(archive), language, "O_Graph")?,
            &excluded,
            Path::new(dir),
            locale,
        )? {
            text += &format!("{locale}\t{a}\t{b}\n");
        }
    }
    fs::write("target/pilot.tsv", text)?;
    Ok(())
}

fn folder(root: &Path, kind: &str) -> Result<PathBuf> {
    let base = root.join(kind);
    let inputs = base.join("core/input");
    fs::create_dir_all(&inputs)?;
    for item in ["all35", "bench39", "ud39", "wf39", "hunspell"] {
        let target = std::path::absolute(root.join(item))?;
        let link = base.join(item);
        if fs::read_link(&link).is_ok_and(|p| p == target) {
            continue;
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link)?;
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(target, link)?;
    }
    Ok(inputs)
}

fn save(inputs: &Path, locale: &str, kind: &str, pairs: Pairs) -> Result {
    let base = inputs.join(locale);
    fs::write(
        base.with_extension("sources"),
        format!("{kind}\n").repeat(pairs.len()),
    )?;
    fs::write(
        base.with_extension("cases"),
        pairs
            .into_iter()
            .map(|(x, y)| format!("{x}\t{y}\n"))
            .collect::<String>(),
    )?;
    for suffix in ["dev", "devtest"] {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(base.with_extension(suffix))?;
    }
    Ok(())
}

pub fn prepare(root: &str, kind: &str) -> Result {
    let root = Path::new(root);
    if kind == "reserve-run" {
        let mut groups = BTreeMap::<String, Pairs>::new();
        let mut seen = BTreeSet::new();
        for line in include_str!("../../scripts/reserve_expected.txt").lines() {
            let fields: Vec<_> = line.split_whitespace().collect();
            let data = verify(&root.join("external-reserve").join(fields[0]), fields[3])?;
            let lines = std::str::from_utf8(&data)?.lines();
            if lines.clone().count() != fields[1].parse::<usize>()? {
                return Err("reserve size mismatch".into());
            }
            for line in lines {
                let row: Value = serde_json::from_str(line)?;
                let field = |k: &str| row[k].as_str().ok_or("missing field").map(String::from);
                let locale = field("locale")?;
                let x = field("typo")?;
                if !seen.insert((locale.clone(), x.clone())) {
                    return Err("duplicate reserve input".into());
                }
                groups
                    .entry(locale)
                    .or_default()
                    .push((x, field("target")?));
            }
        }
        let inputs = folder(root, kind)?;
        for (locale, pairs) in groups {
            save(&inputs, &locale, "external", pairs)?;
        }
        return Ok(());
    }
    let inputs = folder(root, kind)?;
    let inflect = kind == "inflection";
    for locale in if inflect {
        ["de_DE", "it_IT"]
    } else {
        ["en_US", "de_DE"]
    } {
        let mut excluded = Words::new();
        for other in ["de_DE", "de_AT", "de_CH", "it_IT", "en_US", "en_GB"]
            .into_iter()
            .filter(|s| s[..2] == locale[..2])
        {
            for file in [
                "core/input/{}.cases",
                "bench39/{}.dev.out",
                "bench39/{}.devtest.out",
                "bench39/{}.cases.out",
            ] {
                for row in rows(root.join(file.replace("{}", other)))? {
                    excluded.extend(row[..2].iter().map(|w| fold(w)));
                }
            }
        }
        let selected = if inflect {
            for file in ["observed.tsv", "pilot.candidates"] {
                for row in rows(root.join(file))? {
                    if row[0].starts_with(&locale[..2]) {
                        excluded.extend(row[1..3].iter().map(|w| fold(w)));
                    }
                }
            }
            let language = if locale == "de_DE" {
                "german"
            } else {
                "italian"
            };
            extract(
                merlin(&root.join("merlin.zip"), language, "G_Inflect_Inexist")?,
                &excluded,
                &root.join("all35"),
                locale,
            )?
        } else {
            rows(root.join("observed.tsv"))?
                .into_iter()
                .filter(|r| {
                    r[0] == locale
                        && !excluded.contains(&fold(&r[1]))
                        && !excluded.contains(&fold(&r[2]))
                })
                .map(|r| (r[1].clone(), r[2].clone()))
                .collect()
        };
        save(
            &inputs,
            locale,
            if inflect { "inflection" } else { "holdout" },
            selected,
        )?;
    }
    Ok(())
}

const LOCALES: [&str; 14] = [
    "de_AT", "de_CH", "de_DE", "en_GB", "en_US", "es_ES", "fr_FR", "it_IT", "nl_NL", "pl_PL",
    "pt_BR", "pt_PT", "ru_RU", "sv_SE",
];

pub(crate) fn close(x: &str, y: &str) -> bool {
    let a: Vec<_> = x.to_lowercase().chars().collect();
    let b: Vec<_> = y.to_lowercase().chars().collect();
    if a.len().abs_diff(b.len()) > 2 {
        return false;
    }
    let mut prev: Vec<_> = (0..=b.len()).collect();
    let mut older = prev.clone();
    for (i, &c) in a.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, &d) in b.iter().enumerate() {
            let mut cost = (1 + row[j].min(prev[j + 1])).min(prev[j] + usize::from(c != d));
            if i > 0 && j > 0 && c == b[j - 1] && a[i - 1] == d {
                cost = cost.min(older[j - 1] + 1);
            }
            row.push(cost);
        }
        older = prev;
        prev = row;
    }
    prev[b.len()] <= 2
}

pub fn core(root: &str, prior: &str) -> Result {
    let root = Path::new(root);
    let prior = Path::new(prior);
    let inputs = root.join("core/input");
    fs::create_dir_all(&inputs)?;
    let pilot = rows(root.join("pilot.candidates"))?;
    let learners = rows(root.join("observed.tsv"))?;
    let github = rows(root.join("core/github.tsv"))?;
    for locale in LOCALES {
        let code = &locale[..2];
        let mut excluded = Words::new();
        for (dir, skip, suffixes) in [
            (
                root.join("bench39").as_path(),
                0,
                [".cases", ".dev.out", ".devtest.out"],
            ),
            (prior, 1, [".office.out", ".rules.out", ".reserve.out"]),
        ] {
            for entry in fs::read_dir(dir)? {
                let path = entry?.path();
                let file = path.file_name().unwrap().to_string_lossy();
                if file.starts_with(code) && suffixes.iter().any(|s| file.ends_with(s)) {
                    for row in rows(path)? {
                        excluded.extend(row[skip..skip + 2].iter().map(|w| fold(w)));
                    }
                }
            }
        }
        for r in pilot.iter().filter(|r| r[0] == locale) {
            excluded.extend(r[1..3].iter().map(|w| fold(w)));
        }
        let mut cases = String::new();
        let mut sources = String::new();
        for (source, data) in [("learner", &learners), ("github", &github)] {
            let mut changes = BTreeMap::<&str, BTreeSet<&str>>::new();
            for row in data.iter().filter(|r| r[0] == locale || r[0] == code) {
                changes.entry(&row[1]).or_default().insert(&row[2]);
            }
            let mut pairs = Vec::new();
            for (x, targets) in changes {
                if targets.len() != 1 {
                    continue;
                }
                let y = targets.first().unwrap();
                if !excluded.contains(&fold(x))
                    && !excluded.contains(&fold(y))
                    && (source != "github" || close(x, y))
                {
                    pairs.push((x, *y));
                }
            }
            if pairs.is_empty() {
                continue;
            }
            let words: Vec<_> = pairs
                .iter()
                .flat_map(|&(x, y)| [x.to_string(), y.to_string()])
                .collect();
            excluded.extend(words.iter().map(|w| fold(w)));
            let valid = native(&root.join("all35"), locale, "spell", &words)?;
            let mut selected: Vec<_> = pairs
                .into_iter()
                .zip(valid.as_chunks::<2>().0)
                .filter(|(_, r)| r[0] == "0" && r[1] == "1")
                .map(|((x, y), _)| format!("{x}\t{y}"))
                .collect();
            selected.sort_by_cached_key(|line| Sha256::digest(line));
            println!("{locale} {source} {}", selected.len());
            for line in selected.iter().take(500) {
                cases += line;
                cases += "\n";
                sources += source;
                sources += "\n";
            }
        }
        for kind in ["office", "rules", "reserve", "merlin"] {
            let file = if kind == "merlin" {
                root.join("pilot.candidates")
            } else {
                prior.join(format!("{locale}.{kind}.out"))
            };
            if file.exists() {
                for r in rows(file)?.iter().filter(|r| r[0] == locale) {
                    cases += &format!("{}\t{}\n", r[1], r[2]);
                    sources += kind;
                    sources += "\n";
                }
            }
        }
        let base = inputs.join(locale);
        fs::write(base.with_extension("cases"), cases)?;
        fs::write(base.with_extension("sources"), sources)?;
        for suffix in ["dev", "devtest"] {
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(base.with_extension(suffix))?;
        }
    }
    Ok(())
}

pub fn english(root: &str, kind: &str) -> Result {
    let root = Path::new(root);
    let mut excluded = Words::new();
    for l in ["en_US", "en_GB"] {
        let mut files = vec![root.join(format!("core/input/{l}.cases"))];
        files
            .extend(["dev", "devtest", "cases"].map(|k| root.join(format!("bench39/{l}.{k}.out"))));
        for f in files {
            for r in rows(f)? {
                excluded.extend(r.iter().take(2).map(|w| fold(w)))
            }
        }
    }
    for r in rows(root.join("observed.tsv"))? {
        if r[0] == "en_US" {
            excluded.extend(r[1..].iter().map(|w| fold(w)))
        }
    }
    let second = kind == "domain-test";
    if second {
        for r in rows(root.join("choice-test/core/input/en_US.cases"))? {
            excluded.extend(r.iter().map(|w| fold(w)))
        }
    }
    let mut pairs = BTreeMap::<String, Words>::new();
    for r in rows(root.join("core/github.tsv"))? {
        if let [code, x, y] = &r[..]
            && code == "en"
        {
            pairs.entry(x.clone()).or_default().insert(y.clone());
        }
    }
    let mut eligible = Pairs::new();
    for (x, targets) in pairs {
        if targets.len() == 1 {
            let y = targets.into_iter().next().unwrap();
            if !excluded.contains(&fold(&x)) && !excluded.contains(&fold(&y)) && close(&x, &y) {
                eligible.push((x, y))
            }
        }
    }
    let accepted = reserve::valid(
        root,
        "en_US",
        eligible
            .iter()
            .flat_map(|(x, y)| [x.clone(), y.clone()])
            .collect(),
    )?;
    eligible.retain(|(x, y)| !accepted.contains(x) && accepted.contains(y));
    eligible.sort_by_cached_key(|(x, y)| Sha256::digest(format!("{x}\t{y}")));
    if eligible.len() < 2000 {
        return Err("incomplete English reserve".into());
    }
    let mut rest = eligible.split_off(2000);
    let inputs = folder(root, kind)?;
    if second {
        let seen: Words = eligible
            .iter()
            .flat_map(|(x, y)| [fold(x), fold(y)])
            .collect();
        rest.retain(|(x, y)| !seen.contains(&fold(x)) && !seen.contains(&fold(y)));
        if rest.is_empty() {
            return Err("empty final sample".into());
        }
        fs::write(
            root.join(kind).join("final.txt"),
            rest.iter()
                .map(|(x, _)| format!("{x}\n"))
                .collect::<String>(),
        )?;
        eligible.extend(rest);
    }
    save(&inputs, "en_US", "fresh", eligible)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distances_include_adjacent_swaps() {
        assert!(close("Übermut", "übremut"));
        assert!(close("abdcfe", "abcdef"));
        assert!(!close("abdcfe", "xbcdef"));
    }
    #[test]
    fn reject_changed_inputs() {
        let file = tempfile::NamedTempFile::new().unwrap();
        assert!(verify(file.path(), "wrong").is_err());
    }
}
