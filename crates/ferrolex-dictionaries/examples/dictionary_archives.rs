//! Mirrors the dictionaries of the catalog for the download server.
//!
//! ```sh
//! cargo run --release -p ferrolex-dictionaries --example dictionary_archives -- <command>
//!
//! list                            prints locale, SHA-256, size, and address of all files
//! fetch <directory> [<locale>...] downloads the original files and their ranking data,
//!                                 for tests and comparisons
//! build <directory> [<file>...]   downloads dictionaries and their separate
//!                                 sources and compares both with the catalog
//! ```

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use ferrolex_dictionaries::{
    CATALOG, CatalogDictionary, DictionaryCache, InstalledDictionary, find_locale,
};
use rawzip::CompressionMethod;
use rustls::crypto::ring;
use sha2::{Digest as _, Sha256};
use ureq::tls::TlsConfig;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        ["list"] => {
            for &dictionary in CATALOG {
                for file in files(dictionary) {
                    let File {
                        sha256, bytes, url, ..
                    } = file;
                    println!("{}\t{sha256}\t{bytes}\t{url}", dictionary.locale());
                }
            }
            Ok(())
        }
        ["fetch", directory, locales @ ..] => {
            for dictionary in dictionaries(locales)? {
                fetch(dictionary, Path::new(directory))?;
            }
            Ok(())
        }
        ["build", directory, names @ ..] => build(Path::new(directory), names),
        _ => Err("see the first lines of this program for its commands".into()),
    }
}

/// The entries for the locales, or the whole catalog if there are none.
fn dictionaries(locales: &[&str]) -> Result<Vec<CatalogDictionary>> {
    if locales.is_empty() {
        return Ok(CATALOG.to_vec());
    }
    locales
        .iter()
        .map(|locale| Ok(find_locale(locale).ok_or(format!("{locale} is not in the catalog"))?))
        .collect()
}

/// Downloads the original files into `<directory>/<locale>`, with the ranking data if there is any.
fn fetch(source: CatalogDictionary, directory: &Path) -> Result<InstalledDictionary> {
    let cache = DictionaryCache::new(directory);
    if let Some(installed) = cache.find(source)? {
        return Ok(installed);
    }
    let url = source.upstream_archive_url().ok_or("missing release URL")?;
    let bytes = release_archive(source, &url)?;
    let archive = rawzip::ZipArchive::from_slice(&bytes)?;
    let mut entries = archive.entries();
    let mut files = BTreeMap::new();
    while let Some(entry) = entries.next_entry()? {
        let name = str::from_utf8(entry.file_path().as_ref())?.to_owned();
        let is_table = Path::new(&name).extension().is_some_and(|end| end == "tsv");
        let is_ranking = name == "RANKING.md" || is_table && !name.contains('/');
        if !is_ranking && name != source.aff_file_name() && name != source.dic_file_name() {
            continue;
        }
        let data = archive.get_entry(entry.wayfinder())?.data();
        if entry.compression_method() != CompressionMethod::STORE
            || files.insert(name, data).is_some()
        {
            return Err("expected one stored entry per file".into());
        }
    }
    let aff = files
        .remove(source.aff_file_name())
        .ok_or("missing affix")?;
    let dic = files
        .remove(source.dic_file_name())
        .ok_or("missing dictionary")?;
    // The cache only looks for the dictionary, so its files come last.
    let locale = directory.join(source.locale());
    fs::create_dir_all(&locale)?;
    for (name, data) in files {
        fs::write(locale.join(name), data)?;
    }
    Ok(cache.store(source, aff, dic)?)
}

/// A file on the download server.
struct File {
    name: String,
    sha256: &'static str,
    bytes: u64,
    url: String,
    /// Where an archive with the sources of a dictionary comes from.
    origin: Option<&'static str>,
}

/// The archive of a dictionary and those with its sources.
fn files(dictionary: CatalogDictionary) -> Vec<File> {
    let archive = dictionary.archive();
    let mut files = vec![File {
        name: format!("{}.zip", dictionary.locale()),
        sha256: archive.sha256(),
        bytes: archive.bytes(),
        url: archive.url(),
        origin: None,
    }];
    files.extend(dictionary.sources().iter().map(|source| File {
        name: source.file_name().to_owned(),
        sha256: source.sha256(),
        bytes: source.bytes(),
        url: source.url(),
        origin: Some(source.origin()),
    }));
    files
}

/// Writes the files with these names, or all of them if there are no names.
fn build(directory: &Path, names: &[&str]) -> Result<()> {
    fs::create_dir_all(directory)?;
    let mut unknown = names.to_vec();
    let mut outdated = Vec::new();
    for &dictionary in CATALOG {
        let files = files(dictionary);
        let is_wanted = |file: &File| names.is_empty() || names.contains(&file.name.as_str());
        // The ZIP archive names the addresses of the sources. New sources need a new one.
        let has_wanted_source = files
            .iter()
            .any(|file| file.origin.is_some() && is_wanted(file));
        for file in files {
            let is_archive = file.origin.is_none();
            if !(is_wanted(&file) || is_archive && has_wanted_source) {
                continue;
            }
            unknown.retain(|name| *name != file.name);
            let contents = match file.origin {
                None => release_archive(
                    dictionary,
                    &dictionary
                        .upstream_archive_url()
                        .ok_or("missing release URL")?,
                )?,
                Some(origin) => download(origin)?,
            };
            if hex_digest(&contents) != file.sha256 || contents.len() as u64 != file.bytes {
                outdated.push(file.name);
                continue;
            }
            fs::write(directory.join(&file.name), &contents)?;
            eprintln!("{}: {} bytes", file.name, contents.len());
        }
    }
    if !unknown.is_empty() {
        return Err(format!("the catalog has no {}", unknown.join(", ")).into());
    }
    if outdated.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the catalog describes other files for {}",
        outdated.join(", ")
    )
    .into())
}

fn release_archive(source: CatalogDictionary, url: &str) -> Result<Vec<u8>> {
    let bytes = download(url)?;
    let expected = source.archive();
    if bytes.len() as u64 != expected.bytes() || hex_digest(&bytes) != expected.sha256() {
        return Err(format!("release archive differs from the catalog: {url}").into());
    }
    Ok(bytes)
}

/// Downloads a file. GitHub sometimes answers with an error although the file exists.
fn download(url: &str) -> std::result::Result<Vec<u8>, ureq::Error> {
    for seconds in [2, 10, 30, 60, 120] {
        match download_once(url) {
            Ok(bytes) => return Ok(bytes),
            Err(error) => eprintln!("{url}: {error}; trying again"),
        }
        thread::sleep(Duration::from_secs(seconds));
    }
    download_once(url)
}

/// It follows redirects, because some projects use them. The checksums of the catalog show
/// whether it was the right file.
#[expect(
    deprecated,
    reason = "ring is easier to build than the default, which also needs CMake on some platforms"
)]
fn download_once(url: &str) -> std::result::Result<Vec<u8>, ureq::Error> {
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .https_only(true)
            .timeout_global(Some(Duration::from_secs(300)))
            .tls_config(
                TlsConfig::builder()
                    .unversioned_rustls_crypto_provider(Arc::new(ring::default_provider()))
                    .build(),
            )
            .build(),
    );
    agent
        .get(url)
        .call()?
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_vec()
}

fn hex_digest(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in Sha256::digest(bytes) {
        write!(text, "{byte:02x}").expect("writing to a string does not fail");
    }
    text
}
