//! `ferrolex dictionary`

use std::path::Path;

use ferrolex::catalog_import_options;
use ferrolex_dictionaries::{
    CATALOG, CacheError, CatalogDictionary, DictionaryCache, InstalledDictionary,
};

use crate::archive::unpack;
use crate::args::{DictionaryCommand, DownloadArguments};
use crate::error::CliError;
use crate::online;
use crate::output::{RunOutcome, print_line};
use crate::sources::import_hunspell_files;
use crate::user_dictionary::{add_word, global_user_dictionary_path, workspace_dictionary_path};

pub(crate) fn dictionary(command: &DictionaryCommand) -> Result<RunOutcome, CliError> {
    match command {
        DictionaryCommand::List => {
            for &source in CATALOG {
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
        DictionaryCommand::Fetch(download) => {
            let source = download.dictionary;
            let installed = fetch_catalog_dictionary(download, false)?;
            print_installation("fetched", source, &installed)?;
            print_tolerance_hint(source)?;
            Ok(RunOutcome::Success)
        }
        DictionaryCommand::Install { download, replace } => {
            let source = download.dictionary;
            let locale = source.locale();
            let installed = fetch_catalog_dictionary(download, *replace)?;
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
        DictionaryCommand::AddWord {
            word,
            workspace,
            global,
        } => {
            let path = if *global {
                global_user_dictionary_path()
                    .ok_or_else(|| CliError::usage("`--global` requires HOME or XDG_CONFIG_HOME"))?
            } else {
                workspace_dictionary_path(workspace)
            };
            let label = if add_word(word, &path)? {
                "added"
            } else {
                "already present"
            };
            print_line(format_args!("{label}: {}", path.display()))?;
            Ok(RunOutcome::Success)
        }
    }
}

fn print_installation(
    label: &str,
    source: CatalogDictionary,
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

fn print_tolerance_hint(source: CatalogDictionary) -> Result<(), CliError> {
    if source.requires_tolerant_import() {
        print_line("hint: the files are slightly malformed; use them with `--tolerant`")?;
    }
    Ok(())
}

/// Takes the dictionary from the cache, or downloads it if it is not there.
fn fetch_catalog_dictionary(
    download: &DownloadArguments,
    replace: bool,
) -> Result<InstalledDictionary, CliError> {
    let dictionary = download.dictionary;
    let cache = DictionaryCache::new(&download.cache);
    match cache.find(dictionary) {
        Ok(Some(installed)) => return Ok(installed),
        Ok(None) => {}
        Err(CacheError::Conflict { .. }) if replace => {}
        Err(error) => return Err(CliError::Cache(error)),
    }
    let archive = download_archive(dictionary, &download.cache).map_err(CliError::Download)?;
    let files = unpack(&archive, dictionary).map_err(CliError::Unpack)?;
    let installed = if replace {
        cache.replace(dictionary, &files.aff, &files.dic)
    } else {
        cache.store(dictionary, &files.aff, &files.dic)
    }
    .map_err(CliError::Cache)?;
    if let Some(data) = files.ranking {
        installed
            .store_ranking_with_pairs(
                &data.frequencies,
                &data.weights,
                &data.notice,
                data.pairs.as_deref(),
                replace,
            )
            .map_err(CliError::Cache)?;
    }
    Ok(installed)
}

/// Downloads the archive if the user wants online services.
///
/// Otherwise, or if the download fails, the error says how to get the archive by hand.
fn download_archive(source: CatalogDictionary, cache_path: &Path) -> Result<Vec<u8>, String> {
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
    let destination = cache_path.join(locale);
    Err(format!(
        "{reason}\n\nYou can also download {locale} yourself and unpack it into `{}`:\n  {url}",
        destination.display()
    ))
}
