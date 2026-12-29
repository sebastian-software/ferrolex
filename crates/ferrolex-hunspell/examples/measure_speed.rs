//! Prints how long ferrolex needs for the words that Lucene has been asked about.
//!
//! This is the counterpart of `MeasureSpeed.java` in `reference/lucene`. Both read
//! the files that `reference/lucene/run.sh` has written, run in one thread, and
//! count only the second round. Set `FERROLEX_LUCENE_ORDER=1` for Lucene order.
//!
//! ```sh
//! cargo run --release -p ferrolex-hunspell --example measure_speed -- \
//!     <directory with dictionaries and expected> <name>...
//! ```

use std::error::Error;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::Instant;
use std::{env, fs};

use ferrolex_hunspell::{ImportOptions, import_with_options};

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args().skip(1);
    let directory = PathBuf::from(arguments.next().ok_or("the directory is missing")?);
    let lucene_order = env::var("FERROLEX_LUCENE_ORDER").as_deref() == Ok("1");
    for name in arguments {
        let files = directory.join("dictionaries");
        let start = Instant::now();
        let affix = fs::read(files.join(format!("{name}.aff")))?;
        let words = fs::read(files.join(format!("{name}.dic")))?;
        // Lucene's program tolerates nothing either, except where this is needed.
        let mut dictionary = import_with_options(&affix, &words, ImportOptions::default())
            .or_else(|_| import_with_options(&affix, &words, ImportOptions::tolerant()))?;
        if lucene_order {
            dictionary = dictionary.with_extended_suggestions(false);
        }
        println!("{name} load: {:.1} ms", start.elapsed().as_secs_f64() * 1e3);

        let expected = directory.join("expected").join(&name);
        measure(&name, &expected, "check", |word| {
            black_box(dictionary.contains(word));
        })?;
        measure(&name, &expected, "suggest", |word| {
            black_box(dictionary.suggest_within(word, None));
        })?;
    }
    Ok(())
}

fn measure(
    name: &str,
    expected: &Path,
    kind: &str,
    action: impl Fn(&str),
) -> Result<(), Box<dyn Error>> {
    let lines = fs::read_to_string(expected.join(format!("{kind}.tsv")))?;
    let words: Vec<&str> = lines
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let word = fields.next()?;
            (fields.next() != Some("timeout")).then_some(word)
        })
        .collect();
    let mut start = Instant::now();
    for _round in 0..2 {
        start = Instant::now();
        words.iter().copied().for_each(&action);
    }
    #[expect(clippy::cast_precision_loss, reason = "there are not that many words")]
    let duration = start.elapsed().as_secs_f64() * 1e6 / words.len() as f64;
    println!("{name} {kind}: {duration:.2} us per word");
    Ok(())
}
