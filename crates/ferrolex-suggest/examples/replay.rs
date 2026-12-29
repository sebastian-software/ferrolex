//! Replay an exported shortlist with the Rust model, without a dictionary.
use ferrolex_suggest::LearnedRanker;
use std::{collections::HashMap, env, fs, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [directory, cases] = args.as_slice() else {
        return Err("expected model directory and candidate file".into());
    };
    let mut models = HashMap::new();
    let data = fs::read_to_string(cases)?;
    for line in data.lines() {
        let mut fields = line.split('\t');
        let locale = fields.next().ok_or("missing locale")?;
        let language = locale.split('_').next().ok_or("missing language")?;
        if language.len() != 2 || !language.bytes().all(|b| b.is_ascii_lowercase()) {
            return Err("invalid language".into());
        }
        if let std::collections::hash_map::Entry::Vacant(slot) = models.entry(language) {
            let path = Path::new(directory).join(format!("{language}.errors-v2.tsv"));
            let path = if path.exists() {
                path
            } else {
                Path::new(directory).join(format!("{language}.errors.tsv"))
            };
            let data = fs::read_to_string(path)?;
            if data
                .lines()
                .next()
                .and_then(|line| line.split_once('\t'))
                .map(|(_, code)| code)
                != Some(language)
            {
                return Err("wrong model language".into());
            }
            slot.insert(LearnedRanker::from_tsv(&data).ok_or("invalid model")?);
        }
        let typo = fields.next().ok_or("missing input")?;
        fields.next().ok_or("missing target")?;
        let mut words = Vec::new();
        let mut counts = HashMap::new();
        while let Some(word) = fields.next() {
            let count = fields.next().ok_or("missing frequency")?.parse()?;
            fields.next().ok_or("missing cost")?;
            counts.insert(word.replace('’', "'").to_lowercase(), count);
            words.push(word.to_owned());
        }
        models[language].rerank(typo, &mut words, |key| counts[key]);
        println!("{}", words.join("\t"));
    }
    Ok(())
}
