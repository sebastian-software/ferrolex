//! Takes the files of a dictionary from its archive.

use std::cell::OnceCell;
use std::io::{self, Read as _};

use ferrolex_dictionaries::{FetchError, Fetcher};
use flate2::bufread::DeflateDecoder;
use rawzip::{CompressionMethod, ZipArchive};

/// The limit of the installer. A small archive can contain a very large file.
const MAXIMUM_FILE_BYTES: usize = 64 * 1024 * 1024;

/// Takes files from an archive, which it downloads when the first one is needed.
///
/// The installer only asks for files that are not in the cache yet, so there is no download
/// for a dictionary that is already there.
pub(crate) struct ArchiveFetcher<D> {
    /// The directory of the files in the archive.
    locale: &'static str,
    /// Downloads the archive or explains why there is none.
    download: D,
    archive: OnceCell<Vec<u8>>,
}

impl<D: Fn() -> Result<Vec<u8>, String>> ArchiveFetcher<D> {
    pub(crate) const fn new(locale: &'static str, download: D) -> Self {
        Self {
            locale,
            download,
            archive: OnceCell::new(),
        }
    }

    fn archive(&self) -> Result<&[u8], FetchError> {
        if let Some(archive) = self.archive.get() {
            return Ok(archive);
        }
        let archive = (self.download)().map_err(FetchError::Transport)?;
        Ok(self.archive.get_or_init(|| archive))
    }
}

impl<D: Fn() -> Result<Vec<u8>, String>> Fetcher for ArchiveFetcher<D> {
    fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.fetch_with_limit(url, MAXIMUM_FILE_BYTES)
    }

    fn fetch_with_limit(
        &self,
        url: &str,
        maximum_file_bytes: usize,
    ) -> Result<Vec<u8>, FetchError> {
        let file_name = url.rsplit('/').next().unwrap_or(url);
        let path = format!("{}/{file_name}", self.locale);
        let bytes =
            read_file(self.archive()?, &path, maximum_file_bytes).map_err(FetchError::Read)?;
        if bytes.len() > maximum_file_bytes {
            return Err(FetchError::FileTooLarge {
                url: url.to_owned(),
                limit: maximum_file_bytes,
                actual: bytes.len(),
            });
        }
        Ok(bytes)
    }
}

/// Reads a file from a ZIP archive, but not much more than the maximum.
fn read_file(archive: &[u8], path: &str, maximum_file_bytes: usize) -> io::Result<Vec<u8>> {
    let archive = ZipArchive::from_slice(archive).map_err(io::Error::other)?;
    let mut entries = archive.entries();
    while let Some(entry) = entries.next_entry().map_err(io::Error::other)? {
        if entry.file_path().as_ref() == path.as_bytes()
            && entry.compression_method() == CompressionMethod::DEFLATE
        {
            let file = archive
                .get_entry(entry.wayfinder())
                .map_err(io::Error::other)?;
            let limit = u64::try_from(maximum_file_bytes).unwrap_or(u64::MAX);
            let mut bytes = Vec::new();
            file.verifying_reader(DeflateDecoder::new(file.data()))
                .take(limit.saturating_add(1))
                .read_to_end(&mut bytes)?;
            return Ok(bytes);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("the archive has no file `{path}`"),
    ))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;
    use std::io::Write as _;

    use ferrolex_dictionaries::{DictionaryInstaller, LIBREOFFICE_CATALOG, find_locale};
    use flate2::Compression;
    use flate2::write::DeflateEncoder;
    use rawzip::ZipArchiveWriter;

    use super::*;

    const AFFIX_URL: &str = "https://example.org/en/en_US.aff";
    const WORDS_URL: &str = "https://example.org/en/en_US.dic";

    fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut archive = Vec::new();
        let mut writer = ZipArchiveWriter::new(&mut archive);
        for (path, bytes) in files {
            let (mut entry, config) = writer
                .new_file(path)
                .compression_method(CompressionMethod::DEFLATE)
                .start()
                .expect("the entry starts");
            let mut contents = config.wrap(DeflateEncoder::new(&mut entry, Compression::best()));
            contents.write_all(bytes).expect("the entry is written");
            let (encoder, descriptor) = contents.finish().expect("the entry ends");
            encoder.finish().expect("the encoder ends");
            entry.finish(descriptor).expect("the entry is complete");
        }
        writer.finish().expect("the archive is complete");
        archive
    }

    #[test]
    fn takes_both_files_from_one_download() {
        let downloads = Cell::new(0);
        let fetcher = ArchiveFetcher::new("en_US", || {
            downloads.set(downloads.get() + 1);
            Ok(archive(&[
                ("en_US/en_US.aff", b"SET UTF-8"),
                ("en_US/en_US.dic", b"1\nword"),
            ]))
        });
        assert_eq!(downloads.get(), 0, "nothing is downloaded in advance");
        assert_eq!(fetcher.fetch(AFFIX_URL).expect("a file"), b"SET UTF-8");
        assert_eq!(fetcher.fetch(WORDS_URL).expect("a file"), b"1\nword");
        assert_eq!(downloads.get(), 1);
    }

    #[test]
    fn passes_the_reason_on_if_there_is_no_archive() {
        let fetcher = ArchiveFetcher::new("en_US", || Err("no archive".to_owned()));
        assert!(matches!(
            fetcher.fetch(AFFIX_URL),
            Err(FetchError::Transport(reason)) if reason == "no archive"
        ));
    }

    #[test]
    fn refuses_archives_that_do_not_fit() {
        let good = archive(&[("en_US/en_US.aff", b"SET UTF-8")]);
        let cut = good[..good.len() / 2].to_vec();
        let other = archive(&[("de_DE/en_US.aff", b"SET UTF-8")]);
        for archive in [cut, other] {
            let fetcher = ArchiveFetcher::new("en_US", || Ok(archive.clone()));
            assert!(matches!(fetcher.fetch(AFFIX_URL), Err(FetchError::Read(_))));
        }
    }

    #[test]
    fn stops_unpacking_after_the_maximum() {
        let archive = archive(&[("en_US/en_US.aff", &vec![0; 1_000_000])]);
        assert!(archive.len() < 10_000);
        let fetcher = ArchiveFetcher::new("en_US", || Ok(archive.clone()));
        assert!(matches!(
            fetcher.fetch_with_limit(AFFIX_URL, 1000),
            Err(FetchError::FileTooLarge {
                limit: 1000,
                actual: 1001,
                ..
            })
        ));
    }

    #[test]
    fn the_installer_checks_the_files_and_downloads_only_missing_ones() {
        // The digest of "abc".
        let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let manifest = find_locale("en_US")
            .expect("the catalog has the dictionary")
            .verify(digest, digest)
            .expect("the digests are valid");
        let cache = std::env::temp_dir().join(format!("ferrolex-archive-{}", std::process::id()));
        let downloads = Cell::new(0);
        let install = |words: &'static [u8]| {
            DictionaryInstaller::new(ArchiveFetcher::new("en_US", || {
                downloads.set(downloads.get() + 1);
                Ok(archive(&[
                    ("en_US/en_US.aff", b"abc"),
                    ("en_US/en_US.dic", words),
                ]))
            }))
            .install(&manifest, &cache)
        };

        assert!(matches!(
            install(b"other"),
            Err(FetchError::ChecksumMismatch { .. })
        ));
        assert!(!cache.join("en_US/en_US.dic").exists());
        assert_eq!(downloads.get(), 1);

        let installed = install(b"abc").expect("the files are right");
        assert_eq!(
            fs::read(installed.dic_path()).expect("the file exists"),
            b"abc"
        );
        assert_eq!(downloads.get(), 2);

        install(b"other").expect("the files are in the cache");
        assert_eq!(downloads.get(), 2);
        fs::remove_dir_all(cache).expect("the cache is removed");
    }

    /// The archives have the names from the manifest, but the fetcher only sees addresses.
    #[test]
    fn addresses_end_with_the_names_of_the_files() {
        for source in LIBREOFFICE_CATALOG {
            let manifest = source.manifest().expect("the manifest is valid");
            for file in [manifest.aff(), manifest.dic()] {
                assert!(file.url().ends_with(&format!("/{}", file.name())));
            }
        }
    }
}
