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
use crate::sources::{Purpose, import_hunspell_files};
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
                Purpose::Recognition,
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
        Ok(Some(installed)) if !replace => return Ok(installed),
        Ok(_) => {}
        Err(CacheError::Conflict { .. }) if replace => {}
        Err(error) => return Err(CliError::Cache(error)),
    }
    let archive = download_archive(dictionary, &download.cache).map_err(CliError::Download)?;
    install_archive(&cache, dictionary, &archive, replace)
}

fn install_archive(
    cache: &DictionaryCache,
    dictionary: CatalogDictionary,
    archive: &[u8],
    replace: bool,
) -> Result<InstalledDictionary, CliError> {
    let files = unpack(archive, dictionary).map_err(CliError::Unpack)?;
    let installed = if replace {
        cache.replace(dictionary, &files.aff, &files.dic)
    } else {
        cache.store(dictionary, &files.aff, &files.dic)
    }
    .map_err(CliError::Cache)?;
    if let Some(data) = files.ranking {
        installed
            .store_ranking_bundle(
                &data.frequencies,
                &data.weights,
                data.pairs.as_deref(),
                data.rules.as_deref(),
                &data.notice,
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

#[test]
#[ignore = "set FERROLEX_ARCHIVES to the directory built by dictionary_archives"]
fn installs_catalog_archives_with_their_ranking_data() {
    let root = std::env::var_os("FERROLEX_ARCHIVES").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cache = DictionaryCache::new(dir.path());
    for &source in CATALOG {
        let locale = source.locale();
        let archive = std::fs::read(Path::new(&root).join(format!("{locale}.zip"))).unwrap();
        let installed = install_archive(&cache, source, &archive, false).unwrap();
        let dictionary = import_hunspell_files(
            installed.aff_path(),
            installed.dic_path(),
            catalog_import_options(source),
            Purpose::Suggestions,
        )
        .unwrap();
        let context = matches!(locale, "en_US" | "de_DE" | "de_AT");
        let ranked = context || matches!(locale, "es_ES" | "fr_FR" | "pl_PL" | "ru_RU" | "tr_TR");
        assert_eq!(dictionary.has_ranking(), ranked, "{locale}");
        let pairs = installed
            .aff_path()
            .with_file_name(format!("{}.pairs.tsv", &locale[..2]));
        assert_eq!(pairs.is_file(), context, "{locale}");
    }
}
