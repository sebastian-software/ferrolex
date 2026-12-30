//! Batch bridge for the reserve study. One folded key per line, then queries.
use ferrolex_suggest::FormIndex;
use std::io::{self, Read, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    let mut lines = input.lines();
    let count = lines
        .next()
        .ok_or("missing vocabulary size")?
        .parse::<usize>()?;
    let index = FormIndex::new(lines.by_ref().take(count));
    let mut output = io::BufWriter::new(io::stdout().lock());
    for query in lines {
        for (position, distance) in index.search(query) {
            write!(output, "{position}:{distance} ")?;
        }
        writeln!(output)?;
    }
    output.flush()?;
    Ok(())
}
