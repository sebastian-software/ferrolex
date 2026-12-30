//! Replay exactly the inputs selected by `catalog_probes`, with bundle data enabled.
use ferrolex_hunspell::{ImportOptions, import_with_options};
use std::{
    env, fs,
    io::{BufWriter, Write},
    path::Path,
    time::Duration,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [dist, dir, locale] = args.as_slice() else {
        return Err("expected dist, probe directory and locale".into());
    };
    let path = Path::new(dist).join(locale).join(locale);
    let aff = fs::read(path.with_extension("aff"))?;
    let dic = fs::read(path.with_extension("dic"))?;
    let options = if locale == "bn_BD" {
        ImportOptions::tolerant()
    } else {
        ImportOptions::default()
    };
    let dictionary = import_with_options(&aff, &dic, options)?.with_bundle(
        &path.with_extension("aff"),
        &aff,
        &dic,
    );
    let base = Path::new(dir).join(locale);
    for split in ["cases", "devtest"] {
        let rows = fs::read_to_string(base.with_extension(format!("{split}.out")))?;
        let mut out = BufWriter::new(fs::File::create(
            base.with_extension(format!("{split}.bundle")),
        )?);
        for line in rows.lines() {
            let mut parts = line.split('\t');
            let input = parts.next().ok_or("missing input")?;
            let target = parts.next().ok_or("missing target")?;
            let timeout = (split == "devtest").then_some(Duration::from_millis(100));
            let result = dictionary.suggest_within(input, timeout);
            write!(out, "{input}\t{target}\t\t\t{:?}", result.completeness)?;
            for word in result.words.iter().take(24) {
                write!(out, "\t{word}")?;
            }
            writeln!(out)?;
        }
        out.flush()?;
    }
    Ok(())
}
