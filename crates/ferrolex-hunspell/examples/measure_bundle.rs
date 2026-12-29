//! Measure one unpacked ranking bundle per process. Pass the .aff path,
//! optionally followed by a misspelling or a TSV of cases for order checks.
use std::{env, fs, path::PathBuf, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let path = PathBuf::from(args.next().expect("expected an affix file"));
    let aff = fs::read(&path)?;
    let dic = fs::read(path.with_extension("dic"))?;
    let started = Instant::now();
    let dictionary = ferrolex_hunspell::import(&aff, &dic)?.with_bundle(&path, &aff, &dic);
    let loaded = started.elapsed();
    assert!(dictionary.has_ranking());
    let mut first = 0;
    if let Some(word) = args.next() {
        if std::path::Path::new(&word)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("tsv"))
        {
            let locale = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or("invalid locale")?;
            for row in fs::read_to_string(word)?
                .lines()
                .filter(|r| r.starts_with(locale))
            {
                let input = row.split('\t').nth(1).ok_or("missing input")?;
                println!("{:?}", dictionary.suggest_within(input, None).words);
            }
            return Ok(());
        }
        let now = Instant::now();
        std::hint::black_box(dictionary.suggest_within(&word, None));
        first = now.elapsed().as_micros();
    }
    println!("{} {first}", loaded.as_micros());
    Ok(())
}
