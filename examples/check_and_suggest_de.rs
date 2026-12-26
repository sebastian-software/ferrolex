//! Checks a word with the German dictionary of the catalog and suggests corrections.
//!
//! Download `de_DE.zip` from <https://ferrolex.dev/guide/dictionaries/>, unpack it, and pass
//! the directory with its files:
//!
//! ```sh
//! cargo run --release --example check_and_suggest_de -- de_DE
//! ```

use std::error::Error;
use std::fs;
use std::path::PathBuf;

use ferrolex::dictionaries::find_locale;
use ferrolex::{catalog_import_options, import_with_options};

fn main() -> Result<(), Box<dyn Error>> {
    let directory = std::env::args().nth(1);
    let directory = PathBuf::from(directory.ok_or("the directory of the dictionary is missing")?);
    let source = find_locale("de_DE").ok_or("de_DE is not in the catalog")?;
    let affix = fs::read(directory.join("de_DE_frami.aff"))?;
    let words = fs::read(directory.join("de_DE_frami.dic"))?;
    let dictionary = import_with_options(&affix, &words, catalog_import_options(source))?;

    println!("Haustür is correct: {}", dictionary.contains("Haustür"));
    for suggestion in dictionary.suggest("Hautsür").words {
        println!("suggestion: {suggestion}");
    }
    Ok(())
}
