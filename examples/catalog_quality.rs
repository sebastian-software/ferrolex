//! Compare intended corrections with native Hunspell. See reference/hunspell/catalog-quality.sh.
use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use ferrolex::dictionaries::{CATALOG, DictionaryCache};
use ferrolex::{SuggestOptions, Suggester, catalog_import_options, import_with_options};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    println!(
        "| Locale | Typos | ferrolex first | Hunspell first | ferrolex anywhere | Hunspell anywhere | ferrolex timeouts |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: |");
    for &source in CATALOG {
        let locale = source.locale();
        if args.len() > 3 && !args[3..].iter().any(|arg| arg == locale) {
            continue;
        }
        let dir = Path::new(&args[1]);
        let installed = DictionaryCache::new(&args[1])
            .find(source)?
            .ok_or("missing catalog files")?;
        let aff = installed.aff_path();
        let dic = installed.dic_path();
        let dictionary = import_with_options(
            &fs::read(aff)?,
            &fs::read(dic)?,
            catalog_import_options(source),
        )?;
        let suggester = Suggester::new(&dictionary, SuggestOptions::default());
        let data = fs::read_to_string(dir.join(format!("{locale}.tsv")))?;
        let pairs = data
            .lines()
            .map(|line| line.split_once('\t').expect("typo and correction"))
            .collect::<Vec<_>>();
        let output = Command::new(&args[2])
            .arg("all")
            .arg(aff)
            .arg(dic)
            .stdin(Stdio::from(fs::File::open(
                dir.join(format!("{locale}.txt")),
            )?))
            .output()?;
        assert!(output.status.success());
        let native = String::from_utf8(output.stdout)?;
        assert_eq!(native.lines().count(), pairs.len());
        let mut timeouts = 0;
        let mut first = [0; 2];
        let mut any = [0; 2];
        for (&(typo, target), line) in pairs.iter().zip(native.lines()) {
            let result = suggester.suggest(typo);
            if result.completeness == ferrolex::Completeness::TimeLimitReached {
                eprintln!("{locale} timeout: {typo}");
            }
            timeouts +=
                usize::from(result.completeness == ferrolex::Completeness::TimeLimitReached);
            let places = [
                result.words.iter().position(|w| w == target),
                line.split('\t').position(|w| w == target),
            ];
            for (i, p) in places.into_iter().enumerate() {
                first[i] += usize::from(p == Some(0));
                any[i] += usize::from(p.is_some());
            }
        }
        println!(
            "| `{locale}` | {} | {} | {} | {} | {} | {timeouts} |",
            pairs.len(),
            first[0],
            first[1],
            any[0],
            any[1]
        );
    }
    Ok(())
}
