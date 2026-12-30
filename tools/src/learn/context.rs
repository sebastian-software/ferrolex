//! Leave the document containing the spelling error out of local pair counts.
use super::{BTreeMap, BTreeSet, Result, fit, fs, read, scores};
use std::io::Read;
type Pair = (String, String);
type Counts = BTreeMap<Pair, u64>;

pub fn run(archive: &str, input: &str, options: &[&str]) -> Result {
    let mut locale = "de_DE";
    let mut table = None;
    let mut extra = Vec::new();
    let mut args = options.iter().copied();
    while let Some(arg) = args.next() {
        match arg {
            "--locale" => locale = args.next().ok_or("missing locale")?,
            "--pairs" => table = Some(args.next().ok_or("missing pairs")?),
            path if !path.starts_with('-') => extra = read(path)?,
            _ => return Err("unknown context option".into()),
        }
    }
    let language = match locale {
        "de_DE" => "german",
        "it_IT" => "italian",
        "cs_CZ" => "czech",
        _ => return Err("unknown locale".into()),
    };
    let mut cases = read(input)?;
    cases.retain(|c| c.locale == locale);
    if cases.is_empty() {
        return Err("empty context sample".into());
    }
    let more: Vec<_> = extra.iter().filter(|c| c.locale == locale).collect();
    let wanted: BTreeSet<_> = cases
        .iter()
        .map(|c| (c.typo.clone(), c.target.clone()))
        .collect();
    let mut total = Counts::new();
    let mut docs = Vec::new();
    let mut contexts = BTreeMap::new();
    let mut archive = zip::ZipArchive::new(fs::File::open(archive)?)?;
    let mut names = Vec::new();
    for i in 0..archive.len() {
        let name = archive.by_index(i)?.name()?.into_owned();
        if name.contains(&format!("/{language}/")) && name.ends_with(".exb") {
            names.push(name);
        }
    }
    names.sort();
    for name in names {
        let mut xml = String::new();
        archive.by_name(&name)?.read_to_string(&mut xml)?;
        let xml = xml.replace(">&</event>", ">&amp;</event>");
        let doc = roxmltree::Document::parse(&xml)?;
        let mut marks = BTreeSet::new();
        let mut targets = BTreeMap::new();
        let mut tokens = Vec::new();
        for tier in doc.descendants().filter(|n| n.has_tag_name("tier")) {
            for e in tier.children().filter(|n| n.has_tag_name("event")) {
                let span = (e.attribute("start"), e.attribute("end"));
                let text = e.text().unwrap_or("");
                match tier.attribute("category") {
                    Some("markable_scheme") if text == "O_Graph" => {
                        marks.insert(span);
                    }
                    Some("TH1") => {
                        targets.insert(span, text);
                    }
                    Some("tok") => tokens.push((span, text)),
                    _ => {}
                }
            }
        }
        let mut local = Counts::new();
        for pair in tokens.windows(2) {
            if pair
                .iter()
                .all(|(_, s)| !s.is_empty() && s.chars().all(char::is_alphabetic))
            {
                let key = (pair[0].1.to_lowercase(), pair[1].1.to_lowercase());
                *local.entry(key.clone()).or_default() += 1;
                *total.entry(key).or_default() += 1;
            }
        }
        for (i, (span, word)) in tokens.iter().enumerate() {
            if marks.contains(span)
                && let Some(target) = targets.get(span)
            {
                let key = (word.to_string(), target.to_string());
                if wanted.contains(&key) {
                    let neighbor = |i| {
                        tokens
                            .get(i)
                            .map(|t: &(_, &str)| t.1.to_lowercase())
                            .unwrap_or_default()
                    };
                    contexts.entry(key).or_insert((
                        docs.len(),
                        neighbor(i.wrapping_sub(1)),
                        neighbor(i + 1),
                    ));
                }
            }
        }
        docs.push(local);
    }
    if let Some(path) = table {
        total.clear();
        let text = fs::read_to_string(path)?;
        if text.lines().next() != Some(&format!("# ferrolex-pairs-v1 {}", &locale[..2])) {
            return Err("wrong pair table".into());
        }
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let mut fields = line.split('\t');
            let key = (
                fields.next().ok_or("left")?.into(),
                fields.next().ok_or("right")?.into(),
            );
            total.insert(key, fields.next().ok_or("count")?.parse()?);
        }
    }
    let mut hits = [[0; 3]; 3];
    for group in 0..5 {
        let train: Vec<_> = cases.iter().filter(|c| c.group != group).collect();
        let model = fit(&train, 2, &more);
        for case in cases.iter().filter(|c| c.group == group) {
            let (id, left, right) = contexts
                .get(&(case.typo.clone(), case.target.clone()))
                .ok_or("missing annotated context")?;
            let base = scores(case, &model, 2, false);
            for (mode, stats) in
                hits.iter_mut()
                    .enumerate()
                    .take(if table.is_some() { 3 } else { 2 })
            {
                let mut values = base.clone();
                if mode != 0 {
                    for (v, c) in values.iter_mut().zip(&case.candidates) {
                        for key in [
                            (left.clone(), c.word.to_lowercase()),
                            (c.word.to_lowercase(), right.clone()),
                        ] {
                            let mut count = total.get(&key).copied().unwrap_or_default();
                            if table.is_none() {
                                count -= docs[*id].get(&key).copied().unwrap_or_default();
                            }
                            let scale = if mode == 2 { 10. / (10. + c.count) } else { 1. };
                            *v += 0.75 * (1. + count as f64 * scale).log2();
                        }
                    }
                }
                let mut order: Vec<_> = (0..values.len()).collect();
                order.sort_by(|&i, &j| values[j].total_cmp(&values[i]));
                for (n, k) in stats.iter_mut().zip([1, 3, 10]) {
                    *n += usize::from(order.iter().take(k).any(|&i| Some(i) == case.correct));
                }
            }
        }
    }
    println!("mode cases top1 top3 top10");
    for (name, [a, b, c]) in ["baseline", "context", "calibrated"]
        .into_iter()
        .zip(hits)
        .take(if table.is_some() { 3 } else { 2 })
    {
        println!("{name} {} {a} {b} {c}", cases.len());
    }
    Ok(())
}
