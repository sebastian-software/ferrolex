//! `ferrolex dictionary`

use std::path::Path;

use ferrolex::catalog_import_options;
use ferrolex_dictionaries::{
    DictionaryInstaller, InstalledDictionary, LIBREOFFICE_CATALOG, LibreOfficeDictionary,
    UreqFetcher, find_locale,
};

use crate::args::DictionaryCommand;
use crate::error::CliError;
use crate::output::RunOutcome;
use crate::sources::import_hunspell_files;
use crate::user_dictionary::add_word;

pub(crate) fn dictionary(command: &DictionaryCommand) -> Result<RunOutcome, CliError> {
    match command {
        DictionaryCommand::List => {
            for source in LIBREOFFICE_CATALOG {
                println!(
                    "{}\trevision={}\timport={}\tspdx={}\tnotice={}",
                    source.locale(),
                    source.revision(),
                    if source.requires_tolerant_import() {
                        "tolerant"
                    } else {
                        "default"
                    },
                    source.license_spdx_expression(),
                    source.license_notice_url()
                );
            }
            Ok(RunOutcome::Success)
        }
        DictionaryCommand::Fetch { locale, cache_path } => {
            let (source, installed) = fetch_catalog_dictionary(locale, cache_path)?;
            println!("fetched: {}", installed.aff_path().display());
            println!("fetched: {}", installed.dic_path().display());
            println!("license: {}", source.license_spdx_expression());
            println!("notice: {}", source.license_notice_url());
            print_tolerance_hint(source);
            Ok(RunOutcome::Success)
        }
        DictionaryCommand::Install { locale, cache_path } => {
            let (source, installed) = fetch_catalog_dictionary(locale, cache_path)?;
            println!("installed: {}", installed.aff_path().display());
            println!("installed: {}", installed.dic_path().display());
            println!("license: {}", source.license_spdx_expression());
            println!("notice: {}", source.license_notice_url());
            eprintln!("loading {locale}...");
            import_hunspell_files(
                installed.aff_path(),
                installed.dic_path(),
                catalog_import_options(source),
            )?;
            println!("ready: {locale}");
            print_tolerance_hint(source);
            Ok(RunOutcome::Success)
        }
        DictionaryCommand::AddWord { word, path } => add_word(word, path),
    }
}

fn print_tolerance_hint(source: LibreOfficeDictionary) {
    if source.requires_tolerant_import() {
        println!("hint: the files are slightly malformed; use them with `--tolerant`");
    }
}

pub(crate) fn fetch_catalog_dictionary(
    locale: &str,
    cache_path: &Path,
) -> Result<(LibreOfficeDictionary, InstalledDictionary), CliError> {
    let source = find_locale(locale).ok_or_else(|| {
        CliError::Usage(format!(
            "unsupported LibreOffice locale `{locale}`; run `ferrolex dictionary list`"
        ))
    })?;
    let manifest = source.manifest().map_err(CliError::DictionaryManifest)?;
    let aff_url = source.aff_url();
    let host = aff_url
        .strip_prefix("https://")
        .and_then(|url| url.split('/').next())
        .unwrap_or("the pinned dictionary source");
    eprintln!("fetching {locale} from {host}...");
    let installed = DictionaryInstaller::new(UreqFetcher)
        .install(&manifest, cache_path)
        .map_err(CliError::FetchDictionary)?;
    Ok((source, installed))
}
