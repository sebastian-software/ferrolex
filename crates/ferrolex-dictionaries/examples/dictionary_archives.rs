//! Packs the dictionaries of the catalog for the download server.
//!
//! ```sh
//! cargo run --release -p ferrolex-dictionaries --example dictionary_archives -- <command>
//!
//! list                            prints locale, SHA-256, size, and address of all files
//! fetch <directory> [<locale>...] downloads the original files, for tests and comparisons
//! build <directory> [<file>...]   packs dictionaries, downloads the archives with their
//!                                 sources, and compares both with the catalog
//! update <directory>              packs LibreOffice dictionaries and writes src/archives.rs
//! ```
//!
//! The same files always give the same archive, as long as the compression library in
//! `Cargo.lock` stays the same. Archives that are on the server are only built again
//! if a source is not there yet.

use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use ferrolex_dictionaries::{
    CATALOG, CatalogDictionary, DictionaryCache, InstalledDictionary, LIBREOFFICE_REVISION,
    find_locale,
};
use flate2::Compression;
use flate2::write::DeflateEncoder;
use rawzip::time::UtcDateTime;
use rawzip::{CompressionMethod, ZipArchiveWriter};
use rustls::crypto::ring;
use sha2::{Digest as _, Sha256};
use ureq::tls::TlsConfig;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Version 3.29.0 of the SPDX license list.
const SPDX_REVISION: &str = "31ba1a50e5397e00a304dbadc76531740e89ee48";

/// Files next to the license notice that name authors, terms, or the origin.
const MORE_NOTICES: &[(&str, &[&str])] = &[
    ("lt_LT", &["lt_LT/AUTHORS", "lt_LT/README"]),
    ("lv_LV", &["lv_LV/license.txt"]),
    ("pt_PT", &["pt_PT/README_pt_PT.txt"]),
    ("ar", &["ar/AUTHORS.txt", "ar/README_ar.txt"]),
    ("id_ID", &["id/README-dict.adoc"]),
    ("hi_IN", &["hi_IN/Copyright", "hi_IN/README_hi_IN.txt"]),
    ("fa_IR", &["fa_IR/README_fa_IR.txt"]),
    ("vi_VN", &["vi/LICENSES-vi.txt"]),
];

/// Projects that maintain a dictionary, or the one it is based on, outside of the collection.
const PROJECTS: &[(&str, &str)] = &[
    ("hr_HR", "https://github.com/krunose/hr-hunspell"),
    ("lt_LT", "https://github.com/ispell-lt/ispell-lt"),
    ("uk_UA", "https://github.com/brown-uk/dict_uk"),
    ("hi_IN", "https://github.com/Shreeshrii/hindi-hunspell"),
    ("fa_IR", "https://github.com/b00f/lilak"),
    ("ko_KR", "https://github.com/spellcheck-ko/hunspell-dict-ko"),
];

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
        ["update", directory] => update(Path::new(directory)),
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

/// Downloads the original files into `<directory>/<locale>`.
fn fetch(source: CatalogDictionary, directory: &Path) -> Result<InstalledDictionary> {
    let cache = DictionaryCache::new(directory);
    if let Some(installed) = cache.find(source)? {
        return Ok(installed);
    }
    if let Some(url) = source.upstream_archive_url() {
        let bytes = release_archive(source, &url)?;
        let archive = rawzip::ZipArchive::from_slice(&bytes)?;
        let mut entries = archive.entries();
        let mut aff = None;
        let mut dic = None;
        while let Some(entry) = entries.next_entry()? {
            let path = entry.file_path();
            let slot = if path.as_ref() == source.aff_file_name().as_bytes() {
                &mut aff
            } else if path.as_ref() == source.dic_file_name().as_bytes() {
                &mut dic
            } else {
                continue;
            };
            if entry.compression_method() != CompressionMethod::STORE || slot.is_some() {
                return Err("expected one stored entry per file".into());
            }
            *slot = Some(archive.get_entry(entry.wayfinder())?.data());
        }
        return Ok(cache.store(
            source,
            aff.ok_or("missing affix")?,
            dic.ok_or("missing dictionary")?,
        )?);
    }
    let aff = download(&source.aff_url().ok_or("missing affix URL")?)?;
    let dic = download(&source.dic_url().ok_or("missing dictionary URL")?)?;
    Ok(cache.store(source, &aff, &dic)?)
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
                None => pack(dictionary, directory)?,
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
        "the catalog describes other files for {}; `update` corrects the ZIP archives",
        outdated.join(", ")
    )
    .into())
}

fn update(directory: &Path) -> Result<()> {
    let mut entries = String::new();
    let mut sources = CATALOG.to_vec();
    sources.retain(|source| !source.is_ferrolex_words());
    sources.sort_by_key(|source| source.locale());
    for source in sources {
        let archive = pack(source, directory)?;
        fs::write(directory.join(format!("{}.zip", source.locale())), &archive)?;
        write!(
            entries,
            "\npub(crate) const {}: DictionaryArchive = DictionaryArchive {{\n    \
             locale: \"{}\",\n    sha256: \"{}\",\n    bytes: {},\n}};\n",
            source.locale().to_uppercase(),
            source.locale(),
            hex_digest(&archive),
            grouped(archive.len()),
        )?;
    }
    fs::write(
        concat!(env!("CARGO_MANIFEST_DIR"), "/src/archives.rs"),
        format!(
            "//! The archives on the download server. Written by\n\
             //! `examples/dictionary_archives.rs`, not by hand.\n\n\
             use crate::DictionaryArchive;\n{entries}"
        ),
    )?;
    Ok(())
}

fn release_archive(source: CatalogDictionary, url: &str) -> Result<Vec<u8>> {
    let bytes = download(url)?;
    let expected = source.archive();
    if bytes.len() as u64 != expected.bytes() || hex_digest(&bytes) != expected.sha256() {
        return Err(format!("release archive differs from the catalog: {url}").into());
    }
    Ok(bytes)
}

/// Preserves ferrolex-words release archives and packs `LibreOffice` files in a locale directory.
fn pack(source: CatalogDictionary, directory: &Path) -> Result<Vec<u8>> {
    if let Some(url) = source.upstream_archive_url() {
        return release_archive(source, &url);
    }
    let locale = source.locale();
    let installed = fetch(source, &directory.join("files"))?;

    let mut files = vec![
        (
            source.aff_file_name().to_owned(),
            fs::read(installed.aff_path())?,
        ),
        (
            source.dic_file_name().to_owned(),
            fs::read(installed.dic_path())?,
        ),
        ("README.txt".to_owned(), readme(source).into_bytes()),
    ];
    let mut notices = vec![source.license_notice_url()];
    notices.extend(values(MORE_NOTICES, locale).into_iter().flatten().map(|path| {
        format!("https://raw.githubusercontent.com/LibreOffice/dictionaries/{LIBREOFFICE_REVISION}/{path}")
    }));
    for url in notices {
        let name = url.rsplit('/').next().ok_or("the notice has no name")?;
        files.push((format!("notices/{name}"), download(&url)?));
    }
    for license in license_texts(source.license_spdx_expression()) {
        let url = format!(
            "https://raw.githubusercontent.com/spdx/license-list-data/{SPDX_REVISION}/text/{license}.txt"
        );
        files.push((format!("LICENSES/{license}.txt"), download(&url)?));
    }

    // The date of the LibreOffice revision. Programs show it for the unpacked files.
    let modified = UtcDateTime::from_components(2026, 7, 27, 19, 28, 4, 0).ok_or("no such date")?;
    let mut archive = Vec::new();
    let mut writer = ZipArchiveWriter::new(&mut archive);
    for (name, bytes) in files {
        let name = format!("{locale}/{name}");
        let (mut entry, config) = writer
            .new_file(&name)
            .compression_method(CompressionMethod::DEFLATE)
            .last_modified(modified)
            .unix_permissions(0o100_644)
            .start()?;
        let mut contents = config.wrap(DeflateEncoder::new(&mut entry, Compression::best()));
        contents.write_all(&bytes)?;
        let (encoder, descriptor) = contents.finish()?;
        encoder.finish()?;
        entry.finish(descriptor)?;
    }
    writer.finish()?;
    Ok(archive)
}

fn readme(source: CatalogDictionary) -> String {
    let locale = source.locale();
    let mut text = format!(
        "Spelling dictionary {locale}\n\n\
         {} and {} are exact copies of these files from the\n\
         dictionary collection of LibreOffice:\n\n  {}\n  {}\n\n",
        source.aff_file_name(),
        source.dic_file_name(),
        source.aff_url().expect("LibreOffice affix"),
        source.dic_url().expect("LibreOffice dictionary"),
    );
    if let Some(project) = values(PROJECTS, locale) {
        text += "They are based on this project:\n\n  ";
        text += project;
        text += "\n\n";
    }
    if !source.sources().is_empty() {
        text += "They were generated from other files, which you can download here:\n\n";
        for archive in source.sources() {
            text += "  ";
            text += &archive.url();
            text += "\n";
        }
        text += "\n";
    }
    let license = source.license_spdx_expression();
    text += "License: ";
    text += license;
    text += "\n";
    if license.contains(" OR ") {
        text += "You can choose one of these licenses.\n";
    }
    text += "\nThe folder \"notices\" has the notices of the authors";
    text += match (has_bsd(license), license_texts(license).is_empty()) {
        (true, true) => " with the license text.\n",
        (true, false) => " with the BSD license,\nand \"LICENSES\" has the other license texts.\n",
        (false, _) => ", and \"LICENSES\" has the\nlicense texts.\n",
    };
    if license.contains("LGPL-3.0") {
        text += "The LGPL 3.0 only adds permissions to the GPL 3.0, so both texts are there.\n";
    }
    text += "\nPacked by Sebastian Software GmbH for https://ferrolex.dev\n";
    text
}

/// The text of this license names the authors, so the notices contain it.
const BSD: &str = "BSD-3-Clause";

fn has_bsd(expression: &str) -> bool {
    expression.split(" OR ").any(|license| license == BSD)
}

/// The SPDX names of the license texts that an archive needs next to the notices.
fn license_texts(expression: &str) -> Vec<&str> {
    let mut names: Vec<&str> = expression
        .split(" OR ")
        .filter(|&license| license != BSD)
        .collect();
    // Version 3 of the LGPL contains the GPL only as a reference.
    let needs_gpl = names.iter().any(|name| name.starts_with("LGPL-3.0"));
    if needs_gpl && !names.iter().any(|name| name.starts_with("GPL-3.0")) {
        names.push("GPL-3.0-only");
    }
    names
}

fn values<T: Copy>(table: &[(&str, T)], locale: &str) -> Option<T> {
    table
        .iter()
        .find_map(|&(key, value)| (key == locale).then_some(value))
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

/// Separates the thousands with underscores, as Clippy asks.
fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push('_');
        }
        text.push(digit);
    }
    text
}
