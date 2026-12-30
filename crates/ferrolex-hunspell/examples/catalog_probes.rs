//! Export unranked candidate lists for paired catalog experiments.
use ferrolex_hunspell::{ImportOptions, import_with_options};
use std::io::{BufWriter, Write};
use std::{env, fs, path::Path, time::Duration};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let audit = args.last().is_some_and(|s| s == "--audit-external");
    let [dictionaries, directory, locale] = &args[..args.len() - usize::from(audit)] else {
        return Err("expected dictionary directory, probe directory and locale".into());
    };
    let path = Path::new(dictionaries).join(locale);
    let options = if locale == "bn_BD" {
        ImportOptions::tolerant()
    } else {
        ImportOptions::default()
    };
    let dict = import_with_options(
        &fs::read(path.with_extension("aff"))?,
        &fs::read(path.with_extension("dic"))?,
        options,
    )?;
    let base = Path::new(directory).join(locale);
    for (split, limit) in [("cases", usize::MAX), ("devtest", 1000), ("dev", 300)] {
        let data = fs::read_to_string(base.with_extension(split))?;
        let file = fs::File::create(base.with_extension(format!("{split}.out")))?;
        let mut out = BufWriter::new(file);
        let mut count = 0;
        for row in data.lines() {
            let mut fields = row.split('\t');
            let input = fields.next().ok_or("missing input")?;
            let target = fields.next().ok_or("missing correction")?;
            if dict.contains(input) || !target.split_whitespace().all(|w| dict.contains(w)) {
                if split == "cases" && audit {
                    let reason = if dict.contains(input) {
                        "AcceptedInput"
                    } else {
                        "RejectedTarget"
                    };
                    writeln!(out, "{input}\t{target}\t\t\t{reason}")?;
                    continue;
                }
                if split == "cases" {
                    return Err(format!("invalid regression input {input}").into());
                }
                continue;
            }
            let left = fields.next().unwrap_or_default();
            let right = fields.next().unwrap_or_default();
            let timeout = (split != "cases").then_some(Duration::from_millis(100));
            let result = dict.suggest_within(input, timeout);
            write!(
                out,
                "{input}\t{target}\t{left}\t{right}\t{:?}",
                result.completeness
            )?;
            for word in result.words.iter().take(24) {
                write!(out, "\t{word}")?;
            }
            writeln!(out)?;
            count += 1;
            if count == limit {
                break;
            }
        }
        out.flush()?;
    }
    Ok(())
}
