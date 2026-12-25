//! `ferrolex dictionary`

use std::path::Path;

use ferrolex::catalog_import_options;
use ferrolex_dictionaries::{
    DictionaryInstaller, InstalledDictionary, LIBREOFFICE_CATALOG, LibreOfficeDictionary,
    find_locale,
};

use crate::archive::ArchiveFetcher;
use crate::args::DictionaryCommand;
use crate::error::CliError;
use crate::online;
use crate::output::{RunOutcome, print_line};
use crate::sources::import_hunspell_files;
use crate::user_dictionary::add_word;

pub(crate) fn dictionary(command: &DictionaryCommand) -> Result<RunOutcome, CliError> {
    match command {
        DictionaryCommand::List => {
            for source in LIBREOFFICE_CATALOG {
                print_line(format_args!(
                    "{}\trevision={}\timport={}\tspdx={}\tnotice={}\tarchive={}",
                    source.locale(),
                    source.revision(),
                    if source.requires_tolerant_import() {
                        "tolerant"
                    } else {
                        "default"
                    },
                    source.license_spdx_expression(),
                    source.license_notice_url(),
                    source.archive().url()
                ))?;
            }
            Ok(RunOutcome::Success)
        }
        DictionaryCommand::Fetch { locale, cache_path } => {
            let (source, installed) = fetch_catalog_dictionary(locale, cache_path)?;
            print_installation("fetched", source, &installed)?;
            print_tolerance_hint(source)?;
            Ok(RunOutcome::Success)
        }
        DictionaryCommand::Install { locale, cache_path } => {
            let (source, installed) = fetch_catalog_dictionary(locale, cache_path)?;
            print_installation("installed", source, &installed)?;
            eprintln!("loading {locale}...");
            import_hunspell_files(
                installed.aff_path(),
                installed.dic_path(),
                catalog_import_options(source),
            )?;
            print_line(format_args!("ready: {locale}"))?;
            print_tolerance_hint(source)?;
            Ok(RunOutcome::Success)
        }
        DictionaryCommand::AddWord { word, path } => add_word(word, path),
    }
}

fn print_installation(
    label: &str,
    source: LibreOfficeDictionary,
    installed: &InstalledDictionary,
) -> Result<(), CliError> {
    for path in [installed.aff_path(), installed.dic_path()] {
        print_line(format_args!("{label}: {}", path.display()))?;
    }
    let license = source.license_spdx_expression();
    print_line(format_args!("license: {license}"))?;
    print_line(format_args!("notice: {}", source.license_notice_url()))?;
    for archive in source.sources() {
        print_line(format_args!("source: {}", archive.url()))?;
    }
    Ok(())
}

fn print_tolerance_hint(source: LibreOfficeDictionary) -> Result<(), CliError> {
    if source.requires_tolerant_import() {
        print_line("hint: the files are slightly malformed; use them with `--tolerant`")?;
    }
    Ok(())
}

fn fetch_catalog_dictionary(
    locale: &str,
    cache_path: &Path,
) -> Result<(LibreOfficeDictionary, InstalledDictionary), CliError> {
    let source = find_locale(locale).ok_or_else(|| {
        CliError::Usage(format!(
            "unsupported locale `{locale}`; run `ferrolex dictionary list`"
        ))
    })?;
    let manifest = source.manifest().map_err(CliError::DictionaryManifest)?;
    let fetcher = ArchiveFetcher::new(source.locale(), || download_archive(source, cache_path));
    let installed = DictionaryInstaller::new(fetcher)
        .install(&manifest, cache_path)
        .map_err(CliError::FetchDictionary)?;
    Ok((source, installed))
}

/// Downloads the archive if the user wants online services.
///
/// Otherwise, or if the download fails, the error says how to get the archive by hand.
fn download_archive(source: LibreOfficeDictionary, cache_path: &Path) -> Result<Vec<u8>, String> {
    let locale = source.locale();
    let url = source.archive().url();
    let reason = match online::download_client() {
        Ok(Some(client)) => {
            eprintln!("downloading {url}");
            match online::download_archive(&client, source) {
                Ok(archive) => return Ok(archive),
                Err(error) => error.to_string(),
            }
        }
        Ok(None) if online::is_ci() => "online services are not available in CI".to_owned(),
        Ok(None) => {
            "online services are off; `ferrolex telemetry services` turns them on".to_owned()
        }
        Err(error) => error.to_string(),
    };
    Err(format!(
        "{reason}\n\nYou can also download {locale} yourself and unpack it into `{}`:\n  {url}",
        cache_path.display()
    ))
}
