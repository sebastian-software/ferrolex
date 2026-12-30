//! Rebuild the external reserve, keeping audited words and documents out.
use super::*;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
type Group = (&'static str, &'static str);
type Doc = Vec<String>;
const LANGS: [&str; 2] = ["de_DE", "it_IT"];
pub(super) fn tokens(s: &str) -> Doc {
    static TOKEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[\p{L}\p{N}_]+|[^\s\p{L}\p{N}_]").unwrap());
    TOKEN
        .find_iter(&s.nfc().collect::<String>())
        .map(|m| m.as_str().into())
        .collect()
}
// Recurse around the earliest longest common block, as in the original
// SequenceMatcher alignment with autojunk disabled. Only take 1:1 gaps, and
// words that were written as one.
pub(super) fn changes(a: &[String], b: &[String], out: &mut Pairs) {
    if a.is_empty() || b.is_empty() {
        return;
    }
    if a.len() == 1 && b.len() == 1 {
        if fold(&a[0]) != fold(&b[0]) && a[0].chars().chain(b[0].chars()).all(char::is_alphabetic) {
            out.push((a[0].clone(), b[0].clone()))
        }
        return;
    }
    if let ([x], [y, z]) = (a, b)
        && ![y, z].contains(&x)
        && [x, y, z].iter().all(|w| w.chars().all(char::is_alphabetic))
    {
        out.push((x.clone(), format!("{y} {z}")));
        return;
    }
    let (mut x, mut y, mut n) = (0, 0, 0);
    let mut runs = vec![0; b.len() + 1];
    for (i, u) in a.iter().enumerate() {
        let mut last = 0;
        for (j, v) in b.iter().enumerate() {
            let k = if u == v { last + 1 } else { 0 };
            last = std::mem::replace(&mut runs[j + 1], k);
            if k > n {
                (x, y, n) = (i + 1 - k, j + 1 - k, k)
            }
        }
    }
    if n > 0 {
        changes(&a[..x], &b[..y], out);
        changes(&a[x + n..], &b[y + n..], out)
    }
}
fn aligned(text: &str) -> (Doc, Pairs) {
    let pairs: Pairs = text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|s| s.split_once('\t'))
        .filter(|(_, y)| !y.contains('\t'))
        .map(|(x, y)| (x.into(), y.into()))
        .collect();
    (
        pairs
            .iter()
            .filter(|(x, _)| x != "^")
            .map(|(x, _)| x.clone())
            .collect(),
        pairs,
    )
}
fn sentences(path: PathBuf) -> Result<Vec<(String, String)>> {
    let mut ids = Words::new();
    fs::read_to_string(path)?
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|line| {
            let (id, s) = line.split_once('#').ok_or("missing sentence id")?;
            if !ids.insert(id.into()) {
                return Err("duplicate VALICO sentence".into());
            }
            Ok((id.into(), s.into()))
        })
        .collect()
}
fn records(
    root: &Path,
    langs: &[&str],
    context: bool,
    mut emit: impl FnMut(Group, Doc, Pairs),
) -> Result {
    for row in include_str!("../../../scripts/reserve_sources.tsv").lines() {
        let mut fields = row.split('\t');
        let digest = fields.next().unwrap();
        verify(&root.join(fields.next().ok_or("missing snapshot")?), digest)?;
    }
    let mut zip = zip::ZipArchive::new(fs::File::open(root.join("litkey.zip"))?)?;
    let mut names = Vec::new();
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        let name = f.name()?;
        if name.starts_with("litkey-csv/") && name.ends_with(".csv") {
            names.push((name.to_string(), i))
        }
    }
    names.sort();
    for (_, i) in names {
        let mut s = String::new();
        zip.by_index(i)?.read_to_string(&mut s)?;
        let (d, p) = aligned(&s);
        emit(("litkey", "de_DE"), d, p)
    }
    let latin: String = fs::read(root.join("dys.csv"))?
        .into_iter()
        .map(char::from)
        .collect();
    for r in csv::ReaderBuilder::new()
        .delimiter(b';')
        .flexible(true)
        .from_reader(latin.as_bytes())
        .records()
    {
        let r = r?;
        emit(
            ("dyslist", "de_DE"),
            vec![],
            vec![(r[2].into(), r[1].into())],
        )
    }
    let re = Regex::new(r"<i>([^<]*)</i><c>([^<]*)</c>")?;
    let mut doc = Doc::new();
    for line in fs::read_to_string(root.join("valico.conllu"))?.lines() {
        if let Some(s) = line.strip_prefix("# text = ") {
            doc = tokens(s)
        }
        if line.starts_with("# err = ") {
            emit(
                ("valico", "it_IT"),
                doc.clone(),
                re.captures_iter(line)
                    .map(|c| (c[1].into(), c[2].into()))
                    .collect(),
            )
        }
    }
    for l in LANGS {
        for part in ["test", "train"] {
            for block in fs::read_to_string(root.join(format!("{}-{part}.norm", &l[..2])))?
                .replace("\r\n", "\n")
                .split("\n\n")
            {
                let (d, p) = aligned(block);
                emit(("multilex", l), d, p)
            }
        }
    }
    let mut compare = |g, a: &str, b: &str| {
        let a = tokens(a);
        let mut p = Pairs::new();
        if !context {
            changes(&a, &tokens(b), &mut p)
        }
        emit(g, a, p)
    };
    for r in csv::Reader::from_path(root.join("reddit_multi_gec.csv"))?.records() {
        let r = r?;
        let l = match &r[0] {
            "german" => "de_DE",
            "italian" => "it_IT",
            "english" => "en_US",
            _ => continue,
        };
        if langs.contains(&l) && r[1].chars().count().max(r[2].chars().count()) <= 2000 {
            compare(("reddit", l), &r[1], &r[2])
        }
    }
    let mut corrected: BTreeMap<_, _> = sentences(root.join("TH.txt"))?.into_iter().collect();
    for (id, s) in sentences(root.join("LS.txt"))? {
        compare(
            ("valico-silver", "it_IT"),
            &s,
            &corrected.remove(&id).ok_or("unpaired sentence")?,
        )
    }
    if !corrected.is_empty() {
        return Err("extra corrected sentences".into());
    }
    Ok(())
}
fn eligible(x: &str, y: &str) -> bool {
    for s in [x, y] {
        if !(3..=24).contains(&s.chars().count())
            || !s.chars().all(char::is_alphabetic)
            || s.chars().all(char::is_uppercase)
        {
            return false;
        }
    }
    let lower = x.to_lowercase();
    fold(x) != fold(y)
        && !lower
            .chars()
            .collect::<Vec<_>>()
            .windows(3)
            .any(|w| w[0] == w[1] && w[1] == w[2])
        && strsim::damerau_levenshtein(&lower, &y.to_lowercase()) <= 2
}
pub(super) fn exclusions(root: &Path) -> Result<Words> {
    let mut seen = Words::new();
    let mut add = |p: PathBuf, start: usize| -> Result {
        for row in rows(p)? {
            seen.extend(row.iter().skip(start).take(2).map(|s| fold(s)))
        }
        Ok(())
    };
    for l in LOCALES {
        add(root.join(format!("core/input/{l}.cases")), 0)?;
        for k in ["dev", "devtest", "cases"] {
            add(root.join(format!("bench39/{l}.{k}.out")), 0)?
        }
    }
    for n in ["pilot.candidates", "observed.tsv"] {
        add(root.join(n), 1)?
    }
    for (folder, locales) in [
        ("first-holdout", &["de_DE", "en_US"][..]),
        ("choice-test", &["en_US"]),
        ("domain-test", &["en_US"]),
        ("inflection", &LANGS),
    ] {
        let dir = root.join(folder).join("core/input");
        for l in locales {
            if dir.join(format!("{l}.cases")).metadata()?.len() == 0 {
                return Err("missing prior cases".into());
            }
        }
        for f in fs::read_dir(dir)? {
            let path = f?.path();
            if path.extension().is_some_and(|e| e == "cases") {
                add(path, 0)?
            }
        }
    }
    Ok(seen)
}
pub(super) fn valid(root: &Path, l: &str, vocab: Words) -> Result<Words> {
    let words: Doc = vocab.into_iter().collect();
    let flags = native(&root.join("all35"), l, "spell", &words)?;
    Ok(words
        .into_iter()
        .zip(flags)
        .filter(|(_, v)| v == "1")
        .map(|(w, _)| w)
        .collect())
}
fn array(words: &[String]) -> String {
    format!(
        "[{}]",
        words
            .iter()
            .map(|w| serde_json::to_string(w).unwrap())
            .collect::<Doc>()
            .join(", ")
    )
}
fn digest(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
struct Item {
    x: String,
    y: String,
    doc: Option<String>,
    left: Doc,
    right: Doc,
}
impl Item {
    fn new(x: String, y: String, d: &[String]) -> Option<Self> {
        let i = if d.is_empty() {
            0
        } else {
            let mut found = d.iter().enumerate().filter(|(_, s)| **s == x);
            let i = found.next()?.0;
            if found.next().is_some() {
                return None;
            }
            i
        };
        Some(Self {
            x,
            y,
            doc: (!d.is_empty()).then(|| digest(&d.join(" "))),
            left: d[i.saturating_sub(2)..i].to_vec(),
            right: d.iter().skip(i + 1).take(2).cloned().collect(),
        })
    }
    fn line(&self, (s, l): Group) -> String {
        format!(
            "{{\"source\": \"{s}\", \"locale\": \"{l}\", \"typo\": \"{}\", \"target\": \"{}\", \"document\": {}, \"left\": {}, \"right\": {}}}\n",
            self.x,
            self.y,
            serde_json::to_string(&self.doc).unwrap(),
            array(&self.left),
            array(&self.right)
        )
    }
    fn keys(&self) -> [String; 2] {
        [fold(&self.x), fold(&self.y)]
    }
}
fn holdout(group: Group, items: &[Item], blocked: &Words) -> (String, usize) {
    let mut order: Vec<_> = items.iter().collect();
    order.sort_by_cached_key(|i| digest(&i.line(group)));
    let mut words = blocked.clone();
    let mut docs = Words::new();
    for i in order.into_iter().take(18) {
        words.extend(i.keys());
        docs.extend(i.doc.clone())
    }
    let mut text = String::new();
    let mut targets = Words::new();
    for i in items {
        if i.doc.as_ref().is_some_and(|d| docs.contains(d))
            || i.keys().iter().any(|k| words.contains(k))
        {
            continue;
        }
        text += &i.line(group);
        targets.insert(fold(&i.y));
    }
    (text, targets.len())
}
fn context(root: &Path, tables: &Path) -> Result {
    let mut texts = BTreeMap::<Group, BTreeSet<Doc>>::new();
    records(root, &LANGS, true, |g, d, _| {
        if !d.is_empty() {
            texts.entry(g).or_default().insert(d);
        }
    })?;
    let out = root.join("reserve-run");
    fs::create_dir_all(&out)?;
    for l in LANGS {
        let code = &l[..2];
        let mut vocab = Words::new();
        for r in rows(tables.join(format!("{code}.freq.tsv")))? {
            vocab.insert(r[0].clone());
        }
        let ud = root.join(format!("ud39/{code}.conllu"));
        if ud.exists() {
            for r in rows(ud)? {
                if r[0].parse::<usize>().is_ok() {
                    vocab.insert(r[1].to_lowercase());
                }
            }
        }
        let wf = root.join(format!("wf39/{code}.txt"));
        if wf.exists() {
            vocab.extend(
                fs::read_to_string(wf)?
                    .lines()
                    .map(|s| s.nfc().collect::<String>()),
            )
        }
        for (&(s, lang), docs) in &texts {
            if l != lang {
                continue;
            }
            let mut file =
                std::io::BufWriter::new(fs::File::create(out.join(format!("{s}-{l}.jsonl")))?);
            for d in docs {
                vocab.extend(d.iter().map(|w| w.to_lowercase()));
                writeln!(file, "{}", array(d))?
            }
            file.flush()?;
        }
        vocab.retain(|w| {
            (2..=24).contains(&w.chars().count()) && w.chars().all(char::is_alphabetic)
        });
        let caps: Doc = vocab
            .iter()
            .map(|w| {
                let mut c = w.chars();
                let first = c.next().unwrap();
                let title = if first == 'ß' {
                    "Ss".into()
                } else {
                    first.to_uppercase().collect::<String>()
                };
                title + &c.as_str().to_lowercase()
            })
            .collect();
        vocab.extend(caps);
        let mut file = std::io::BufWriter::new(fs::File::create(out.join(format!("{l}.valid")))?);
        for w in valid(root, l, vocab)? {
            writeln!(file, "{w}")?
        }
        file.flush()?;
    }
    Ok(())
}
pub fn run(root: &str, dir: &str, documents: bool) -> Result {
    let root = Path::new(root);
    let dir = Path::new(dir);
    if documents {
        return context(root, dir);
    }
    let mut seen = exclusions(root)?;
    let mut blocked = Words::new();
    for l in LANGS {
        for r in rows(dir.join(format!("languages/{l}/tests/typos.tsv")))? {
            blocked.extend(r.iter().map(|w| fold(w)))
        }
        for r in rows(root.join(format!("wiki/core/input/{l}.cases")))? {
            seen.extend(r.iter().map(|w| fold(w)))
        }
    }
    let mut groups = BTreeMap::<Group, BTreeMap<String, BTreeMap<String, Item>>>::new();
    let mut order = Vec::new();
    records(root, &LANGS, false, |g, d, pairs| {
        for (a, b) in pairs {
            let x: String = a.nfc().collect();
            let y: String = b.nfc().collect();
            if !eligible(&x, &y) || seen.contains(&fold(&x)) || seen.contains(&fold(&y)) {
                continue;
            }
            if let Some(i) = Item::new(x, y, &d) {
                groups
                    .entry(g)
                    .or_insert_with(|| {
                        order.push(g);
                        BTreeMap::new()
                    })
                    .entry(fold(&i.x))
                    .or_default()
                    .entry(i.y.clone())
                    .or_insert(i);
            }
        }
    })?;
    let out = root.join("external-reserve");
    fs::create_dir_all(&out)?;
    let mut used = Words::new();
    for g @ (s, l) in order {
        let mut items: Vec<_> = groups
            .remove(&g)
            .unwrap()
            .into_values()
            .filter(|v| v.len() == 1)
            .flat_map(BTreeMap::into_values)
            .collect();
        let accepted = valid(
            root,
            l,
            items
                .iter()
                .flat_map(|i| [i.x.clone(), i.y.clone()])
                .collect(),
        )?;
        items.retain(|i| {
            !accepted.contains(&i.x)
                && accepted.contains(&i.y)
                && !i.keys().iter().any(|k| used.contains(k))
        });
        items.sort_by(|a, b| a.x.cmp(&b.x));
        used.extend(items.iter().flat_map(Item::keys));
        let (text, n) = holdout(g, &items, &blocked);
        if text.is_empty() {
            return Err(format!("empty {s}-{l}").into());
        }
        let name = format!("{s}-{l}.jsonl");
        fs::write(out.join(&name), &text)?;
        println!("{name} {} {n} {}", text.lines().count(), digest(&text));
    }
    Ok(())
}
/// Whether a phrase differs from the typo by its space and at most two other edits.
fn joined(x: &str, y: &str) -> bool {
    let word = y.replace(' ', "");
    let same = fold(x) == fold(&word) && x.chars().all(char::is_alphabetic);
    same && (3..=24).contains(&x.chars().count()) || eligible(x, &word)
}
/// Write all pairs for `compare-ranking`, without the words of the training lists.
pub fn pairs(root: &str, bundles: &str, out: &str, training: &[&str]) -> Result {
    let mut seen = Words::new();
    for list in training {
        for row in rows(list)? {
            seen.extend(row.iter().skip(1).map(|w| fold(w)))
        }
    }
    let mut groups = BTreeMap::<(Group, bool), BTreeMap<String, Words>>::new();
    let langs = ["de_DE", "en_US", "it_IT"].map(|l| (l, Path::new(bundles).join(l)));
    let available: Vec<_> = langs.iter().filter(|(_, p)| p.is_dir()).collect();
    let names: Vec<_> = available.iter().map(|(l, _)| *l).collect();
    records(Path::new(root), &names, false, |g, _, pairs| {
        for (a, b) in pairs {
            let x: String = a.nfc().collect();
            let y: String = b.nfc().collect();
            let phrase = y.split(' ').count() == 2;
            let close = if phrase {
                joined(&x, &y)
            } else {
                eligible(&x, &y)
            };
            if close && !seen.contains(&fold(&x)) && !seen.contains(&fold(&y)) {
                let group = groups.entry((g, phrase)).or_default();
                group.entry(x).or_default().insert(y);
            }
        }
    })?;
    let mut files = BTreeMap::<String, String>::new();
    for (locale, bundle) in available {
        let own = |((_, l), _): &(Group, bool)| l == locale;
        let words: Words = groups
            .iter()
            .filter(|(g, _)| own(g))
            .flat_map(|(_, g)| g.iter())
            .flat_map(|(x, y)| y.iter().flat_map(|y| y.split(' ')).chain([&x[..]]))
            .map(String::from)
            .collect();
        let words: Vec<_> = words.into_iter().collect();
        let flags = native(bundle, locale, "spell", &words)?;
        let correct: BTreeMap<_, _> = words.iter().zip(&flags).collect();
        let correct = |word: &str| correct[&word.to_string()] == "1";
        for (((source, _), phrase), group) in groups.iter().filter(|(g, _)| own(g)) {
            let kind = if *phrase { "-phrases" } else { "" };
            let text = files.entry(format!("{source}{kind}.tsv")).or_default();
            for (x, targets) in group {
                let y = targets.first().expect("every typo has a target");
                if targets.len() == 1 && !correct(x) && y.split(' ').all(correct) {
                    *text += &format!("{locale}\t{x}\t{y}\n");
                }
            }
        }
    }
    fs::create_dir_all(out)?;
    for (name, text) in files {
        println!("{name} {}", text.lines().count());
        fs::write(Path::new(out).join(name), text)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_written_as_one() {
        let mut p = Pairs::new();
        changes(
            &tokens("I like it alot ."),
            &tokens("I like it a lot ."),
            &mut p,
        );
        changes(&tokens("no lot here"), &tokens("no a lot here"), &mut p);
        changes(&tokens("no more"), &tokens("no , more"), &mut p);
        assert_eq!(p, [("alot".into(), "a lot".into())]);
        for (x, y, expected) in [
            ("alot", "a lot", true),
            ("Alto", "a lot", true),
            ("isnt", "is not", true),
            ("dont", "we do", false),
            ("ab", "a b", false),
            ("10km", "10 km", false),
        ] {
            assert_eq!(joined(x, y), expected, "{x}");
        }
    }
    #[test]
    fn align() {
        let (d, p) = aligned("eins\teins\n^\t\nzwie\tzwei");
        assert_eq!(d, ["eins", "zwie"]);
        assert_eq!(p[2].1, "zwei");
        let mut p = Pairs::new();
        changes(&tokens("uno due tre."), &tokens("uno duè tre."), &mut p);
        assert_eq!(p, vec![("due".into(), "duè".into())]);
    }
    #[test]
    fn wiki_edits() {
        assert_eq!(tokens("caffe\u{300}!"), ["caffè", "!"]);
        let mut edits = Pairs::new();
        changes(
            &tokens("ciao, qui sta."),
            &tokens("Ciao, lui vive."),
            &mut edits,
        );
        assert!(edits.is_empty());
        changes(
            &tokens("Die Blume blüt. Sie ist rot."),
            &tokens("Die Blume blüht. Sie ist rosa."),
            &mut edits,
        );
        assert_eq!(
            edits,
            vec![
                ("blüt".into(), "blüht".into()),
                ("rot".into(), "rosa".into())
            ]
        );
    }
    #[test]
    fn filtering() {
        for (x, y) in [
            ("CIAO", "ciao"),
            ("Wort", "wort"),
            ("ciaooo", "ciao"),
            ("abc", "def"),
            ("foo", "foo bar"),
        ] {
            assert!(!eligible(x, y))
        }
        let i = Item::new("qesto".into(), "questo".into(), &tokens("a b c qesto d")).unwrap();
        assert_eq!(i.left, ["b", "c"]);
        assert_eq!(i.right, ["d"]);
    }
    #[test]
    fn audit() {
        let g = ("test", "it_IT");
        let mut items: Vec<_> = (0..25)
            .map(|i| Item::new(i.to_string(), i.to_string(), &[]).unwrap())
            .collect();
        assert_eq!(holdout(g, &items, &Words::new()).1, 7);
        assert_eq!(
            holdout(g, &items, &items.iter().map(|i| i.x.clone()).collect()).1,
            0
        );
        for i in &mut items {
            i.y = "shared".into()
        }
        assert_eq!(holdout(g, &items, &Words::new()).1, 0);
    }
}
