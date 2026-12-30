//! Deterministic catalog data, with each language's held-out words excluded.
use crate::{
    Result,
    corpus::{close, fold, rows, verify},
};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
use unicode_script::{Script, UnicodeScript};
type Words = BTreeSet<String>;
fn mutate(locale: &str, word: &str) -> String {
    let seed = Sha256::digest(format!("{locale}{word}"));
    let mut units: Vec<String> = Vec::new();
    for c in word.chars() {
        if is_combining_mark(c)
            && let Some(last) = units.last_mut()
        {
            last.push(c);
        } else {
            units.push(c.to_string());
        }
    }
    if units.len() < 3 {
        return String::new();
    }
    if seed[0] % 4 == 0 {
        for u in &mut units {
            let base = u.nfd().next().unwrap();
            if base.to_string() != *u && matches!(base.script(), Script::Latin | Script::Greek) {
                *u = base.to_string();
                return units.concat();
            }
        }
    }
    let i = usize::from(seed[1]) % units.len();
    match seed[2] % 3 {
        0 => {
            units.remove(i);
        }
        1 => units.insert(i, units[i].clone()),
        _ => {
            let i = i.min(units.len() - 2);
            units.swap(i, i + 1);
        }
    }
    units.concat()
}
fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut entries = fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    entries.sort();
    Ok(entries)
}
fn office(path: &Path) -> Result<Vec<(String, String)>> {
    if !path.exists() {
        return Ok(vec![]);
    }
    let xml = fs::read_to_string(path)?;
    let doc = roxmltree::Document::parse(&xml)?;
    Ok(doc
        .root_element()
        .children()
        .filter(|n| n.is_element())
        .map(|n| {
            let get = |key| {
                n.attribute(("http://openoffice.org/2001/block-list", key))
                    .unwrap_or("")
                    .to_string()
            };
            (get("abbreviated-name"), get("name"))
        })
        .collect())
}
fn rules(dir: &Path, code: &str) -> Result<Vec<(String, String)>> {
    let mut pairs = Vec::new();
    let path = dir.join(format!("{code}.grammar.xml"));
    if path.exists() {
        let text = fs::read_to_string(path)?;
        let text = Regex::new(r"(?s)<!--.*?-->")?.replace_all(&text, "");
        let correction = Regex::new(r#"\bcorrection=(?:"([^"]*)"|'([^']*)')"#)?;
        let marker = Regex::new(r"<marker>([^<]+)</marker>")?;
        for m in Regex::new(r"(?s)<example\b([^>]*)>(.*?)</example>")?.captures_iter(&text) {
            let mut markers = marker.captures_iter(&m[2]);
            if let (Some(c), Some(x), None) =
                (correction.captures(&m[1]), markers.next(), markers.next())
            {
                pairs.push((
                    x[1].into(),
                    c.get(1).or_else(|| c.get(2)).unwrap().as_str().into(),
                ));
            }
        }
    }
    for path in files(dir)? {
        let file = path.file_name().unwrap().to_string_lossy();
        if file.starts_with(&format!("{code}.replace")) && file.ends_with(".txt") {
            for line in fs::read_to_string(path)?
                .lines()
                .filter(|l| !l.starts_with('#'))
            {
                if let Some((lhs, rhs)) = line.split('\t').next().unwrap().split_once('=') {
                    pairs.extend(lhs.split('|').map(|x| (x.to_owned(), rhs.to_owned())));
                }
            }
        }
    }
    Ok(pairs)
}
fn probes(locale: &str, pairs: Vec<(String, String)>, seen: &mut Words, kind: &str) -> String {
    let mut map = BTreeMap::<String, Words>::new();
    for (x, y) in pairs {
        if [&x, &y].iter().all(|w| {
            (3..=20).contains(&w.chars().count())
                && w.chars().all(letter)
                && !seen.contains(&fold(w))
        }) && fold(&x) != fold(&y)
            && (kind != "rules" || close(&y, &x))
        {
            map.entry(x).or_default().insert(y);
        }
    }
    let mut result = Vec::new();
    for (x, ys) in map {
        if kind == "office" || ys.len() == 1 {
            for y in ys {
                result.push(format!("{locale}\t{x}\t{y}\n"));
            }
        }
    }
    result.sort_by_cached_key(|s| Sha256::digest(s));
    result.truncate(if kind == "office" { 400 } else { 1200 });
    for line in &result {
        seen.extend(line.trim_end().split('\t').skip(1).map(fold));
    }
    result.concat()
}
fn prepare(words: &Path, dir: &Path, lo: Option<&Path>, lt: Option<&Path>) -> Result {
    let mut tests = BTreeMap::new();
    let mut excluded = BTreeMap::<String, Words>::new();
    for path in files(&words.join("languages"))? {
        let locale = path.file_name().unwrap().to_str().ok_or("locale")?;
        let file = path.join("tests/typos.tsv");
        if !file.exists() {
            continue;
        }
        let code = &locale[..2];
        if matches!(code, "en" | "de" | "it" | "cs") {
            continue;
        }
        for r in rows(file)? {
            tests
                .entry(locale.to_string())
                .or_insert_with(String::new)
                .push_str(&format!("{locale}\t{}\n", r.join("\t")));
            excluded
                .entry(code.into())
                .or_default()
                .extend(r.iter().map(|w| fold(w)));
        }
    }
    if tests.is_empty() {
        return Err("no dictionary suites".into());
    }
    let mut training = BTreeMap::<String, Words>::new();
    for (locale, text) in &tests {
        let code = &locale[..2];
        let mut tokens = rows(words.join(format!("frequencies/{code}.freq.tsv")))?;
        tokens.sort_by_cached_key(|r| Sha256::digest(format!("{code}{}", r[0])));
        let mut seen = excluded[code].clone();
        let mut samples = Vec::new();
        for r in tokens {
            let w = &r[0];
            if !(3..=12).contains(&w.chars().count()) || seen.contains(&fold(w)) {
                continue;
            }
            let x = mutate(locale, w);
            if x.is_empty() || x == *w || seen.contains(&fold(&x)) {
                continue;
            }
            let pair = [fold(w), fold(&x)];
            seen.extend(pair.clone());
            training.entry(code.into()).or_default().extend(pair);
            samples.push(format!("{locale}\t{x}\t{w}\n"));
            if samples.len() == 800 {
                break;
            }
        }
        fs::write(dir.join(format!("{locale}.train")), samples.concat())?;
        fs::write(dir.join(format!("{locale}.test")), text)?;
    }
    if let Some(lo) = lo {
        let mut pending = Vec::new();
        for locale in tests.keys() {
            let code = &locale[..2];
            let name = if matches!(code, "pt" | "lb") {
                locale.replace('_', "-")
            } else {
                code.to_string()
            };
            let pairs = office(&lo.join(format!("{name}.xml")))?;
            let mut seen = training[code].clone();
            let text = probes(locale, pairs.clone(), &mut seen, "office");
            if !text.is_empty() {
                fs::write(dir.join(format!("{locale}.office")), text)?;
            }
            excluded.get_mut(code).unwrap().extend(seen);
            pending.push((locale, pairs));
        }
        if let Some(lt) = lt {
            for (locale, pairs) in pending {
                let code = &locale[..2];
                let mut seen = excluded[code].clone();
                for (kind, data) in [("reserve", pairs), ("rules", rules(lt, code)?)] {
                    let text = probes(locale, data, &mut seen, kind);
                    if !text.is_empty() {
                        fs::write(dir.join(format!("{locale}.{kind}")), text)?;
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn catalog(words: &str, output: &str, options: &[&str]) -> Result {
    let mut office = None;
    let mut rules = None;
    let mut jobs = 2;
    let mut inputs_only = false;
    if !options.len().is_multiple_of(2) {
        return Err("missing catalog argument".into());
    }
    for &[flag, arg] in options.as_chunks::<2>().0 {
        match flag {
            "--stage" if arg == "inputs" => inputs_only = true,
            "--office" => office = Some(Path::new(arg)),
            "--rules" => rules = Some(Path::new(arg)),
            "--jobs" => jobs = arg.parse()?,
            _ => return Err("invalid catalog argument".into()),
        }
    }
    if jobs == 0 || rules.is_some() && office.is_none() {
        return Err("need positive job count and --office with --rules".into());
    }
    let words = Path::new(words);
    let dir = Path::new(output);
    if dir.exists() {
        return Err("expected new output directory".into());
    }
    fs::create_dir_all(dir)?;
    prepare(words, dir, office, rules)?;
    if inputs_only {
        return Ok(());
    }
    let dict = dir.join("dictionaries");
    fs::create_dir(&dict)?;
    let mut inputs = Vec::new();
    for path in files(dir)? {
        if path.extension().is_some_and(|s| s == "train") {
            let name = path.file_stem().unwrap();
            for ext in ["aff", "dic"] {
                let file = path.with_extension(ext);
                let file = file.file_name().unwrap();
                fs::copy(words.join("dist").join(name).join(file), dict.join(file))?;
            }
        }
        inputs.push(path);
    }
    inputs.retain(|p| p.is_file());
    let export = |path: &PathBuf| -> Result {
        let mut cmd = Command::new("target/release/examples/frequency_rank");
        cmd.env("FERROLEX_EXPORT_CANDIDATES", "1")
            .env("FERROLEX_WIDE_EXPORT", "1")
            .env_remove("FERROLEX_AUGMENT")
            .env_remove("FERROLEX_BENCH_MODE")
            .env_remove("FERROLEX_FILTER_SAMPLES");
        if path.extension().unwrap() != "test" {
            cmd.env("FERROLEX_FILTER_SAMPLES", "1");
        }
        let out = fs::File::create(format!("{}.out", path.display()))?;
        if !cmd
            .arg(&dict)
            .arg(words.join("frequencies"))
            .arg(path)
            .stdout(out)
            .status()?
            .success()
        {
            return Err("candidate export failed".into());
        }
        Ok(())
    };
    for batch in inputs.chunks(jobs) {
        std::thread::scope(|s| -> Result {
            let workers: Vec<_> = batch
                .iter()
                .map(|p| s.spawn(move || export(p).map_err(|e| e.to_string())))
                .collect();
            for worker in workers {
                worker.join().map_err(|_| "export panic")??;
            }
            Ok(())
        })?;
    }
    crate::learn::catalog::run(output, "fit")
}
fn letter(c: char) -> bool {
    use unicode_general_category::{GeneralCategory::*, get_general_category};
    matches!(
        get_general_category(c),
        LowercaseLetter | UppercaseLetter | TitlecaseLetter | OtherLetter | ModifierLetter
    )
}
fn token(text: &str) -> &str {
    if text.starts_with(letter) && text.chars().all(|c| letter(c) || is_combining_mark(c)) {
        text
    } else {
        ""
    }
}
fn samples(text: &str, locale: &str, split: &str, seen: &mut Words) -> String {
    let mut examples = BTreeMap::new();
    let normalized: String = text.nfc().collect();
    let vi = locale == "vi_VN";
    for line in normalized.lines() {
        let mut words = vec![""];
        words.extend(line.split_whitespace().map(|w| {
            if vi {
                w.trim_matches(|c| ".,;:!?“”()[]\"".contains(c))
            } else {
                w
            }
        }));
        words.push("");
        for window in words.windows(3) {
            let w = window[1];
            if ((if vi { 2 } else { 3 })..=11).contains(&w.chars().count()) && !token(w).is_empty()
            {
                examples
                    .entry(w)
                    .or_insert((token(window[0]), token(window[2])));
            }
        }
    }
    let mut words: Vec<_> = examples.into_iter().collect();
    words.sort_by_cached_key(|(w, _)| Sha256::digest(format!("{split}{w}")));
    let mut text = String::new();
    for (w, (l, r)) in words {
        let mut x = mutate(&format!("flores{}", &locale[..2]), w);
        if vi && (x == w || x.chars().count() < w.chars().count()) {
            x = format!("{w}{}", w.chars().next_back().unwrap());
        }
        if x.is_empty()
            || fold(&x) == fold(w)
            || seen.contains(&fold(w))
            || seen.contains(&fold(&x))
        {
            continue;
        }
        seen.extend([fold(&x), fold(w)]);
        text += &format!("{x}\t{w}\t{l}\t{r}\n");
    }
    text
}

pub fn flores(archive: &str, dir: &str, prior: &str) -> Result {
    let data = verify(
        Path::new(archive),
        "b8b0b76783024b85797e5cc75064eb83fc5288b41e9654dabc7be6ae944011f6",
    )?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(&data[..]));
    let codes = [
        ("ar", "arb_Arab"),
        ("bg", "bul_Cyrl"),
        ("bn", "ben_Beng"),
        ("cs", "ces_Latn"),
        ("da", "dan_Latn"),
        ("de", "deu_Latn"),
        ("el", "ell_Grek"),
        ("en", "eng_Latn"),
        ("es", "spa_Latn"),
        ("et", "est_Latn"),
        ("fa", "pes_Arab"),
        ("fi", "fin_Latn"),
        ("fr", "fra_Latn"),
        ("hi", "hin_Deva"),
        ("hr", "hrv_Latn"),
        ("hu", "hun_Latn"),
        ("id", "ind_Latn"),
        ("it", "ita_Latn"),
        ("ko", "kor_Hang"),
        ("lb", "ltz_Latn"),
        ("lt", "lit_Latn"),
        ("lv", "lvs_Latn"),
        ("nb", "nob_Latn"),
        ("nl", "nld_Latn"),
        ("nn", "nno_Latn"),
        ("pl", "pol_Latn"),
        ("pt", "por_Latn"),
        ("ro", "ron_Latn"),
        ("ru", "rus_Cyrl"),
        ("sk", "slk_Latn"),
        ("sl", "slv_Latn"),
        ("sv", "swe_Latn"),
        ("tr", "tur_Latn"),
        ("uk", "ukr_Cyrl"),
        ("vi", "vie_Latn"),
    ];
    let mut docs = BTreeMap::new();
    for item in tar.entries()? {
        let mut entry = item?;
        let path = entry
            .path()?
            .to_string_lossy()
            .trim_start_matches("./")
            .to_owned();
        if path.starts_with("flores200_dataset/")
            && codes.iter().any(|(_, key)| path.contains(key))
            && entry.header().entry_type().is_file()
        {
            let mut s = String::new();
            entry.read_to_string(&mut s)?;
            docs.insert(path, s);
        }
    }
    let paths = files(Path::new(dir))?;
    let catalog = files(Path::new(prior))?;
    for path in paths
        .iter()
        .filter(|p| p.extension().is_some_and(|s| s == "cases"))
    {
        let locale = path.file_stem().unwrap().to_str().ok_or("locale")?;
        let code = &locale[..2];
        let language = codes
            .iter()
            .find(|p| p.0 == code)
            .ok_or("unknown language")?
            .1;
        let mut seen = Words::new();
        for (pool, suffixes) in [
            (&paths, &["cases"][..]),
            (&catalog, &["train", "office", "reserve", "rules"][..]),
        ] {
            for p in pool {
                if p.file_name().unwrap().to_string_lossy().starts_with(code)
                    && p.extension()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| suffixes.contains(&s))
                {
                    for row in rows(p)? {
                        seen.extend(row.iter().rev().take(2).map(|w| fold(w)));
                    }
                }
            }
        }
        for kind in ["devtest", "dev"] {
            let text = docs
                .get(&format!("flores200_dataset/{kind}/{language}.{kind}"))
                .ok_or("missing FLORES data")?;
            fs::write(
                path.with_extension(kind),
                samples(text, locale, kind, &mut seen),
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn related_locales_share_exclusions() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (locale, row) in [("pt_BR", "palavra\tcorreto"), ("pt_PT", "outra\terrado")] {
            let path = root.join(format!("languages/{locale}/tests"));
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("typos.tsv"), row).unwrap();
        }
        fs::create_dir(root.join("frequencies")).unwrap();
        fs::write(
            root.join("frequencies/pt.freq.tsv"),
            "palavra\t2\ncorreto\t3\noutra\t4\nerrado\t5\ncasa\t6\n",
        )
        .unwrap();
        prepare(root, root, None, None).unwrap();
        for locale in ["pt_BR", "pt_PT"] {
            assert_eq!(
                fs::read_to_string(root.join(format!("{locale}.train"))).unwrap(),
                format!("{locale}\t{}\tcasa\n", mutate(locale, "casa"))
            );
        }
    }
    #[test]
    fn language_tool_uses_only_unambiguous_literals() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("fr.grammar.xml"),r#"<example correction="pain"><marker>paim</marker></example><!-- <example correction="chat"><marker>cha</marker></example> -->"#).unwrap();
        fs::write(
            dir.path().join("fr.replace.txt"),
            "testt=test\ncasx=cas\ncasx=cass\ncielx=ciel|ciels\n",
        )
        .unwrap();
        let data = rules(dir.path(), "fr").unwrap();
        assert_eq!(
            probes(
                "fr",
                data.clone(),
                &mut Words::from(["test".into()]),
                "rules"
            ),
            "fr\tpaim\tpain\n"
        );
        assert_eq!(
            probes("fr", data, &mut Words::from(["paim".into()]), "rules"),
            "fr\ttestt\ttest\n"
        );
    }
    #[test]
    fn exclude_both_sides_across_splits() {
        let mut seen = Words::from(["example".into()]);
        let text = "example each string appears once within these words";
        let result = samples(text, "en_US", "devtest", &mut seen);
        assert!(!result.is_empty());
        assert_eq!(seen.len(), 1 + result.lines().count() * 2);
        assert!(samples(text, "en_US", "dev", &mut seen).is_empty());
    }
    #[test]
    fn keep_marks_with_base() {
        for base in ["कि", "কি"] {
            let word = mutate("hi_IN", &base.repeat(3));
            assert!((2..=4).any(|n| word == base.repeat(n)));
        }
    }
}
