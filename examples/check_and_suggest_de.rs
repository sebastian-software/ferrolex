//! Installs the German dictionary from the catalog, checks a word, and suggests corrections.

use std::error::Error;
use std::fs;

use ferrolex::{
    DictionaryInstaller, UreqFetcher, catalog_import_options, find_locale, import_with_options,
};

fn main() -> Result<(), Box<dyn Error>> {
    let source = find_locale("de_DE").ok_or("de_DE is not in the catalog")?;
    let cache_root =
        std::env::temp_dir().join(format!("ferrolex-check-and-suggest-{}", std::process::id()));

    let result = (|| -> Result<(), Box<dyn Error>> {
        let installed =
            DictionaryInstaller::new(UreqFetcher).install(&source.manifest()?, &cache_root)?;
        let affix = fs::read(installed.aff_path())?;
        let words = fs::read(installed.dic_path())?;
        let dictionary = import_with_options(&affix, &words, catalog_import_options(source))?;

        println!("Haustür is correct: {}", dictionary.contains("Haustür"));
        for suggestion in dictionary.suggest("Hautsür").words {
            println!("suggestion: {suggestion}");
        }
        Ok(())
    })();

    let _ = fs::remove_dir_all(&cache_root);
    result
}
