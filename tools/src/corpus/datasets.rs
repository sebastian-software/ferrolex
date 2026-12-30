//! Single-word edits from pinned GitHub and WikiEdits snapshots.
use super::*;
use lingua::LanguageDetectorBuilder;
use parquet::{
    file::reader::{FileReader, SerializedFileReader},
    record::Field,
};
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

fn read(path: &Path, hash: &str, mut emit: impl FnMut(&str, &str, &str) -> Result) -> Result {
    verify(path, hash)?;
    let file = SerializedFileReader::new(fs::File::open(path)?)?;
    for row in file.get_row_iter(None)? {
        let row = row?;
        let get = |name: &str| {
            row.get_column_iter()
                .find(|(k, _)| k.as_str() == name)
                .and_then(|(_, v)| match v {
                    Field::Str(s) => Some(s.as_str()),
                    _ => None,
                })
        };
        if let (Some(a), Some(b)) = (get("text"), get("correction"))
            && !a.is_empty()
            && !b.is_empty()
        {
            emit(a, b, get("language").unwrap_or(""))?
        }
    }
    Ok(())
}

fn single(before: &str, after: &str) -> Option<(String, String)> {
    static PART: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[\p{L}\p{N}_]+|[^\p{L}\p{N}_]+").unwrap());
    if before.chars().count().max(after.chars().count()) > 500
        || before.contains(['{', '}', '<', '>', '=', '_', '/', '\\'])
    {
        return None;
    }
    let [a, b] = [before, after].map(|s| s.nfc().collect::<String>());
    let [a, b] = [&a, &b].map(|s| PART.find_iter(s).map(|m| m.as_str()).collect::<Vec<_>>());
    if a.len() != b.len()
        || a.len() < 13
        || a.iter()
            .filter(|w| w.chars().all(char::is_alphabetic))
            .count()
            < 7
    {
        return None;
    }
    let mut changes = a.into_iter().zip(b).filter(|(x, y)| x != y);
    let (x, y) = changes.next()?;
    if changes.next().is_some()
        || ![x, y].iter().all(|w| {
            w.chars().all(char::is_alphabetic)
                && w.chars().any(char::is_lowercase)
                && w.to_lowercase() == *w
        })
        || !(3..=18).contains(&x.chars().count())
        || x.chars().count().abs_diff(y.chars().count()) > 2
    {
        return None;
    }
    Some((x.into(), y.into()))
}

pub fn github(path: &str) -> Result {
    let detector = LanguageDetectorBuilder::from_all_languages()
        .with_low_accuracy_mode()
        .with_minimum_relative_distance(0.25)
        .build();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    read(
        Path::new(path),
        "4ff2fccd363f519a11447e079513b4c51b6275a6a17b6b483f81e078c6f0a9fe",
        |a, b, _| {
            if let Some((x, y)) = single(a, b)
                && let Some(lang) = detector.detect_language_of(b)
            {
                let code = lang.iso_code_639_1().to_string();
                if LOCALES.iter().any(|l| l.starts_with(&code)) {
                    writeln!(out, "{code}\t{x}\t{y}")?
                }
            }
            Ok(())
        },
    )?;
    out.flush()?;
    Ok(())
}

pub fn wiki(root: &str) -> Result {
    let root = Path::new(root);
    let seen = reserve::exclusions(root)?;
    let mut groups = BTreeMap::<(&str, String), Words>::new();
    read(
        &root.join("wikiedits.parquet"),
        "eddfa760c48d4c248709a6e7e842eb87d1fee426956c50baf4c56912be10029b",
        |a, b, lang| {
            let l = match lang {
                "german" => "de_DE",
                "italian" => "it_IT",
                _ => return Ok(()),
            };
            let mut pairs = Pairs::new();
            reserve::changes(&reserve::tokens(a), &reserve::tokens(b), &mut pairs);
            for (x, y) in pairs.into_iter().filter(|(_, y)| !y.contains(' ')) {
                groups.entry((l, x)).or_default().insert(y);
            }
            Ok(())
        },
    )?;
    let inputs = folder(root, "wiki")?;
    for l in ["de_DE", "it_IT"] {
        let mut eligible = Pairs::new();
        for ((loc, x), targets) in &groups {
            if *loc == l && targets.len() == 1 {
                let y = targets.first().unwrap();
                if !seen.contains(&fold(x)) && !seen.contains(&fold(y)) {
                    eligible.push((x.clone(), y.clone()))
                }
            }
        }
        let valid = reserve::valid(
            root,
            l,
            eligible
                .iter()
                .flat_map(|(x, y)| [x.clone(), y.clone()])
                .collect(),
        )?;
        eligible.retain(|(x, y)| !valid.contains(x) && valid.contains(y));
        if eligible.is_empty() {
            return Err("empty WikiEdits sample".into());
        }
        save(&inputs, l, "wiki", eligible)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_single_word_edits() {
        let a = "Here is an exampel in this very long sentence.";
        let b = a.replace("exampel", "example");
        assert_eq!(single(a, &b), Some(("exampel".into(), "example".into())));
        assert_eq!(single(a, &b.replace("very", "quite")), None);
        assert_eq!(single("exampel", "example"), None);
        assert_eq!(single(&format!("{a} = x"), &format!("{b} = x")), None);
    }
}
