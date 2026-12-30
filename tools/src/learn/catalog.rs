//! Group related locales before fitting or accepting a catalog model.
use super::{
    BTreeMap, BTreeSet, Case, Model, Path, Result, Signal, edits, export, fit, fold, fs, read,
    scores,
};
use std::io::{BufWriter, Write};

#[derive(Default, Copy, Clone)]
struct Hits {
    n: usize,
    first: usize,
    ranked: usize,
    three: usize,
    ranked_three: usize,
}
impl Hits {
    fn clean(self) -> bool {
        self.n > 0 && self.ranked >= self.first && self.ranked_three >= self.three
    }
}
fn passes(rows: &BTreeMap<&str, Hits>, fresh: bool) -> bool {
    if !["test", "synthetic", "office"]
        .iter()
        .all(|k| rows.get(k).is_some_and(|r| r.clean()))
    {
        return false;
    }
    let office = rows["office"];
    if office.n < 100 || office.first >= office.ranked {
        return false;
    }
    if !fresh {
        return true;
    }
    let mut total = 0;
    let mut gain = false;
    for r in ["reserve", "rules"].iter().filter_map(|s| rows.get(s)) {
        if r.ranked < r.first || r.ranked_three < r.three {
            return false;
        }
        gain |= r.ranked > r.first;
        total += r.n;
    }
    total >= 50 && gain
}

fn adjust(base: &Model, rank: f64, unseen: f64, freq: f64) -> Model {
    let mut m = base.clone();
    *m.entry(Signal(0)).or_default() += rank;
    *m.entry(Signal(5)).or_default() *= unseen;
    *m.entry(Signal(1)).or_default() += freq;
    m
}
fn load(dir: &Path, code: &str) -> Result<Model> {
    let data = fs::read_to_string(dir.join(format!("models/{code}.errors-v2.tsv")))?;
    let mut lines = data.lines();
    if lines.next() != Some(&format!("ferrolex-errors-v2\t{code}")) {
        return Err("wrong catalog model".into());
    }
    let mut m = Model::new();
    for (i, x) in lines
        .next()
        .ok_or("missing weights")?
        .split_whitespace()
        .enumerate()
    {
        m.insert(Signal(i), x.parse()?);
    }
    if m.len() != 13 {
        return Err("expected 13 weights".into());
    }
    for line in lines {
        let fields: Vec<_> = line.split('\t').collect();
        let [a, b, v] = fields.as_slice() else {
            return Err("invalid edit".into());
        };
        let changes = edits(
            &a.to_lowercase().chars().collect::<Vec<_>>(),
            &b.to_lowercase().chars().collect::<Vec<_>>(),
        );
        let [key] = changes.as_slice() else {
            return Err("expected one edit".into());
        };
        m.insert(key.clone(), v.parse()?);
    }
    Ok(m)
}

fn order(c: &Case, m: &Model) -> Vec<usize> {
    let scores = scores(c, m, 2, false);
    let mut ids: Vec<_> = (0..scores.len()).collect();
    ids.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
    ids
}

fn grid(dir: &Path) -> Result {
    let mut choices = Vec::new();
    for rank in [0, 2, 4, 6, 8, 12] {
        for unseen in [0., 0.25, 0.5, 1.] {
            for freq in [0, 1, 2, 4] {
                choices.push((rank, unseen, freq, 0usize));
            }
        }
    }
    for item in fs::read_dir(dir)? {
        let path = item?.path();
        let file = path.file_name().unwrap().to_string_lossy();
        if !file.ends_with(".office.out") {
            continue;
        }
        let m = load(dir, &file[..2])?;
        let cases = read(path.to_str().ok_or("invalid path")?)?;
        for (r, u, f, hits) in &mut choices {
            let model = adjust(&m, f64::from(*r), *u, f64::from(*f));
            *hits += cases
                .iter()
                .filter(|c| {
                    c.correct
                        .is_some_and(|i| order(c, &model).first() == Some(&i))
                })
                .count();
        }
    }
    let (a, b, c, _) = choices.into_iter().rev().max_by_key(|item| item.3).unwrap();
    println!("({a}, {b}, {c})");
    Ok(())
}

pub fn run(root: &str, mode: &str) -> Result {
    let dir = Path::new(root);
    if mode == "grid" {
        return grid(dir);
    }
    let calibrate = mode == "calibrate";
    let out = if calibrate {
        dir.join("calibrated")
    } else {
        dir.to_owned()
    };
    let models = if calibrate {
        out.clone()
    } else {
        out.join("models")
    };
    fs::create_dir_all(&models)?;
    let mut records = BufWriter::new(fs::File::create(out.join("cases"))?);
    let mut reference = BufWriter::new(fs::File::create(out.join("order"))?);
    let mut groups = BTreeMap::<String, BTreeSet<String>>::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|s| s == "train") {
            let name = path.file_stem().unwrap().to_str().ok_or("invalid locale")?;
            if !name.bytes().all(|c| c.is_ascii_alphabetic() || c == b'_') || name.len() < 2 {
                return Err("invalid locale".into());
            }
            groups
                .entry(name[..2].to_owned())
                .or_default()
                .insert(name.to_owned());
        }
    }
    if calibrate {
        println!(
            "locale suite n plain original calibrated plain3 original3 calibrated3 wins losses"
        );
    } else {
        println!("locale suite cases plain1 model1 plain3 model3");
    }
    for (code, locales) in groups {
        let mut seen = BTreeSet::new();
        let original = if calibrate {
            load(dir, &code)?
        } else {
            let mut rows = Vec::new();
            for locale in &locales {
                rows.extend(
                    read(&format!("{root}/{locale}.train.out"))?
                        .into_iter()
                        .filter(|c| c.group != 0 && c.locale == *locale),
                );
            }
            seen.extend(rows.iter().flat_map(|c| [fold(&c.typo), fold(&c.target)]));
            let usable = rows
                .iter()
                .filter(|c| c.correct.is_some_and(|i| i < 10) && c.candidates.len() > 1)
                .count();
            if usable == 0 {
                return Err(format!("no competitive lists for {code}").into());
            }
            println!("{code} fit {} {usable}", rows.len());
            fit(&rows.iter().collect::<Vec<_>>(), 2, &[])
        };
        let model = if calibrate {
            adjust(&original, 8., 1., 4.)
        } else {
            original.clone()
        };
        export(models.to_str().ok_or("invalid path")?, &code, &model, 2)?;
        let mut accepted = true;
        for locale in locales {
            if !calibrate {
                let path = format!("{root}/{locale}.train.out");
                let lines = fs::read_to_string(&path)?;
                let mut sample = BufWriter::new(fs::File::create(
                    dir.join(format!("{locale}.synthetic.out")),
                )?);
                for (line, c) in lines.lines().zip(read(&path)?) {
                    if c.group == 0 && !seen.contains(&fold(&c.typo)) {
                        writeln!(sample, "{line}")?;
                    }
                }
                sample.flush()?;
            }
            let suites: &[_] = if calibrate {
                &["office", "test", "synthetic", "reserve", "rules"]
            } else {
                &["test", "synthetic", "office"]
            };
            let mut results = BTreeMap::new();
            for &suite in suites {
                let path = format!("{root}/{locale}.{suite}.out");
                if !Path::new(&path).exists() && (suite == "office" || calibrate) {
                    continue;
                }
                let cases = read(&path)?;
                if cases.is_empty() && !calibrate && suite != "office" {
                    return Err(format!("empty {path}").into());
                }
                let mut hits = Hits::default();
                let (mut old, mut old3, mut wins, mut losses) = (0, 0, 0, 0);
                for (c, line) in cases.iter().zip(fs::read_to_string(&path)?.lines()) {
                    if c.locale != locale
                        || seen.contains(&fold(&c.typo))
                        || seen.contains(&fold(&c.target))
                    {
                        return Err(format!("mixed or overlapping {path}").into());
                    }
                    let ranked = order(c, &model);
                    let before = c.correct == Some(0);
                    let hit = c.correct.is_some_and(|i| ranked.first() == Some(&i));
                    hits.n += 1;
                    hits.first += usize::from(before);
                    hits.ranked += usize::from(hit);
                    hits.three += usize::from(c.correct.is_some_and(|i| i < 3));
                    hits.ranked_three +=
                        usize::from(ranked.iter().take(3).any(|&i| Some(i) == c.correct));
                    if calibrate {
                        let prev = order(c, &original);
                        old += usize::from(c.correct.is_some_and(|i| prev.first() == Some(&i)));
                        old3 += usize::from(prev.iter().take(3).any(|&i| Some(i) == c.correct));
                        wins += usize::from(hit && !before);
                        losses += usize::from(!hit && before);
                    }
                    writeln!(records, "{line}")?;
                    writeln!(
                        reference,
                        "{}",
                        ranked
                            .iter()
                            .map(|&i| c.candidates[i].word.as_str())
                            .collect::<Vec<_>>()
                            .join("\t")
                    )?;
                }
                let Hits {
                    n,
                    first,
                    ranked,
                    three,
                    ranked_three,
                } = hits;
                if calibrate {
                    println!(
                        "{locale} {suite} {n} {first} {old} {ranked} {three} {old3} {ranked_three} {wins} {losses}"
                    );
                } else {
                    println!("{locale} {suite} {n} {first} {ranked} {three} {ranked_three}");
                }
                results.insert(suite, hits);
            }
            accepted &= passes(&results, calibrate);
        }
        println!(
            "{code} {}",
            if !accepted {
                "hold"
            } else if calibrate {
                "pass"
            } else {
                "pilot"
            }
        );
    }
    records.flush()?;
    reference.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn require_evidence_per_suite() {
        let clean = Hits {
            n: 100,
            first: 70,
            ranked: 75,
            three: 90,
            ranked_three: 90,
        };
        let mut groups = BTreeMap::from([("test", clean), ("synthetic", clean), ("office", clean)]);
        assert!(passes(&groups, false));
        assert!(!passes(&groups, true));
        groups.insert("rules", Hits { n: 49, ..clean });
        assert!(!passes(&groups, true));
        groups.insert("reserve", clean);
        assert!(passes(&groups, true));
        groups.get_mut("reserve").unwrap().ranked_three = 89;
        assert!(!passes(&groups, true));
        for bad in [
            Hits { n: 99, ..clean },
            Hits {
                ranked: 70,
                ..clean
            },
            Hits {
                ranked_three: 89,
                ..clean
            },
        ] {
            groups.insert("office", bad);
            assert!(!passes(&groups, false));
        }
        groups.remove("office");
        assert!(!passes(&groups, false));
    }
    #[test]
    fn adjustment_preserves_original() {
        let model = Model::from([(Signal(0), 1.), (Signal(5), -2.), (Signal(1), 0.)]);
        let adjusted = adjust(&model, 8., 1., 4.);
        assert_eq!(adjusted[&Signal(0)], 9.);
        assert_eq!(adjusted[&Signal(1)], 4.);
        assert_eq!(model[&Signal(0)], 1.);
    }
}
