//! Replay tab-separated typo and target pairs through a complete dictionary bundle.
use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = PathBuf::from(env::args_os().nth(1).ok_or("expected bundle .aff path")?);
    let aff = fs::read(&path)?;
    let dic = fs::read(path.with_extension("dic"))?;
    let dictionary = ferrolex_hunspell::import(&aff, &dic)?.with_bundle(&path, &aff, &dic);
    if !dictionary.has_ranking() {
        return Err("missing bundle model".into());
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lines() {
        let line = line?;
        let (input, _) = line.split_once('\t').ok_or("missing target")?;
        write!(out, "{line}")?;
        if !dictionary.contains(input) {
            for word in dictionary.suggest_within(input, None).words.iter().take(24) {
                write!(out, "\t{word}")?;
            }
        }
        writeln!(out)?;
    }
    out.flush()?;
    Ok(())
}
