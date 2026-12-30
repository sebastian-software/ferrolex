//! Takes the files of a dictionary from its archive.

use std::io::{self, Read as _};

use ferrolex_dictionaries::{CatalogDictionary, MAX_FILE_BYTES};
use flate2::bufread::DeflateDecoder;
use rawzip::{CompressionMethod, ZipArchive};

/// The contents of the files of a dictionary.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct DictionaryFiles {
    pub(crate) aff: Vec<u8>,
    pub(crate) dic: Vec<u8>,
    pub(crate) ranking: Option<RankingFiles>,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct RankingFiles {
    pub(crate) weights: Vec<u8>,
    pub(crate) frequencies: Vec<u8>,
    pub(crate) notice: Vec<u8>,
    pub(crate) pairs: Option<Vec<u8>>,
}

/// Unpacks the affix file and the dictionary file.
pub(crate) fn unpack(archive: &[u8], dictionary: CatalogDictionary) -> io::Result<DictionaryFiles> {
    let read = |file_name: &str| read_file(archive, file_name, MAX_FILE_BYTES);
    let ranking = match dictionary.locale() {
        locale
        @ ("de_AT" | "de_DE" | "en_US" | "es_ES" | "fr_FR" | "pl_PL" | "ru_RU" | "tr_TR") => {
            let code = &locale[..2];
            let weights = match read(&format!("{code}.errors-v2.tsv")) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    read(&format!("{code}.errors.tsv"))
                }
                other => other,
            };
            match weights {
                Ok(weights) => Some(RankingFiles {
                    weights,
                    frequencies: read(&format!("{code}.freq.tsv"))?,
                    notice: read("RANKING.md")?,
                    pairs: match read(&format!("{code}.pairs.tsv")) {
                        Ok(data) => Some(data),
                        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                        Err(error) => return Err(error),
                    },
                }),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            }
        }
        _ => None,
    };
    Ok(DictionaryFiles {
        ranking,
        aff: read(dictionary.aff_file_name())?,
        dic: read(dictionary.dic_file_name())?,
    })
}

/// Reads a file from a ZIP archive unless it is too large.
fn read_file(archive: &[u8], path: &str, maximum_bytes: u64) -> io::Result<Vec<u8>> {
    let archive = ZipArchive::from_slice(archive).map_err(io::Error::other)?;
    let mut entries = archive.entries();
    while let Some(entry) = entries.next_entry().map_err(io::Error::other)? {
        if entry.file_path().as_ref() == path.as_bytes() {
            let file = archive
                .get_entry(entry.wayfinder())
                .map_err(io::Error::other)?;
            let reader: Box<dyn io::Read> = match entry.compression_method() {
                CompressionMethod::STORE => Box::new(file.data()),
                CompressionMethod::DEFLATE => Box::new(DeflateDecoder::new(file.data())),
                _ => return Err(io::Error::other("unsupported ZIP compression")),
            };
            let mut bytes = Vec::new();
            let mut contents = file.verifying_reader(reader).take(maximum_bytes + 1);
            contents.read_to_end(&mut bytes)?;
            if contents.limit() == 0 {
                return Err(io::Error::other(format!(
                    "`{path}` has more than {maximum_bytes} bytes"
                )));
            }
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
    use std::io::Write as _;

    use ferrolex_dictionaries::find_locale;
    use flate2::Compression;
    use flate2::write::DeflateEncoder;
    use rawzip::ZipArchiveWriter;

    use super::*;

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

    fn german() -> CatalogDictionary {
        find_locale("de_DE").expect("the catalog has the dictionary")
    }

    #[test]
    fn ranking_requires_both_tables_and_credits() {
        let files: [(&str, &[u8]); 5] = [
            ("de_DE.aff", b"SET UTF-8"),
            ("de_DE.dic", b"1\nWort"),
            ("de.errors.tsv", b"weights"),
            ("de.freq.tsv", b"counts"),
            ("RANKING.md", b"credits"),
        ];
        assert!(
            unpack(&archive(&files[..2]), german())
                .unwrap()
                .ranking
                .is_none()
        );
        unpack(&archive(&files[..4]), german()).unwrap_err();
        let data = unpack(&archive(&files), german()).unwrap().ranking.unwrap();
        assert_eq!(data.weights, b"weights");
        assert_eq!(data.frequencies, b"counts");
        assert_eq!(data.notice, b"credits");
        let mut both = files.to_vec();
        both.push(("de.errors-v2.tsv", b"context"));
        let selected = unpack(&archive(&both), german()).unwrap().ranking.unwrap();
        assert_eq!(selected.weights, b"context");
        assert!(selected.pairs.is_none());
        both.push(("de.pairs.tsv", b"neighbors"));
        let selected = unpack(&archive(&both), german()).unwrap().ranking.unwrap();
        assert_eq!(selected.pairs.unwrap(), b"neighbors");
    }

    #[test]
    fn extracts_single_model_archives() {
        for locale in [
            "es_ES", "fr_FR", "pl_PL", "ru_RU", "tr_TR", "sk_SK", "cs_CZ", "it_IT",
        ] {
            let code = &locale[..2];
            let zip = archive(&[
                (&format!("{locale}.aff"), b"SET UTF-8"),
                (&format!("{locale}.dic"), b"1\ntest"),
                (&format!("{code}.errors-v2.tsv"), b"weights"),
                (&format!("{code}.freq.tsv"), b"counts"),
                ("RANKING.md", b"credits"),
            ]);
            let files = unpack(&zip, find_locale(locale).unwrap()).unwrap();
            assert_eq!(
                files.ranking.is_some(),
                !matches!(locale, "sk_SK" | "cs_CZ" | "it_IT")
            );
        }
    }

    #[test]
    fn unpacks_stored_files_at_the_root_of_a_release() {
        let mut archive = Vec::new();
        let mut writer = ZipArchiveWriter::new(&mut archive);
        for (name, bytes) in [("de_DE.aff", "SET UTF-8"), ("de_DE.dic", "1\nWort")] {
            let (mut entry, config) = writer
                .new_file(name)
                .compression_method(CompressionMethod::STORE)
                .start()
                .unwrap();
            let mut contents = config.wrap(&mut entry);
            contents.write_all(bytes.as_bytes()).unwrap();
            let (_, descriptor) = contents.finish().unwrap();
            entry.finish(descriptor).unwrap();
        }
        writer.finish().unwrap();
        let files = unpack(&archive, german()).unwrap();
        assert_eq!(files.aff, b"SET UTF-8");
        assert_eq!(files.dic, b"1\nWort");
        read_file(&archive, "de_DE.dic", 2).unwrap_err();
    }

    #[test]
    fn unpacks_both_files() {
        let archive = archive(&[
            ("NOTICE.txt", b"about"),
            ("da_DK.aff", b"SET UTF-8"),
            ("da_DK.dic", b"1\nWort"),
        ]);
        let files =
            unpack(&archive, find_locale("da_DK").unwrap()).expect("the archive has both files");
        assert_eq!(files.aff, b"SET UTF-8");
        assert_eq!(files.dic, b"1\nWort");
    }

    #[test]
    fn refuses_archives_that_do_not_fit() {
        let good = archive(&[("de_DE.aff", b"SET UTF-8"), ("de_DE.dic", b"1\nWort")]);
        unpack(&good[..good.len() / 2], german()).expect_err("the end is missing");

        let other = archive(&[("de_DE.aff", b"SET UTF-8")]);
        let error = unpack(&other, german()).expect_err("a file is missing");
        assert_eq!(error.to_string(), "the archive has no file `de_DE.dic`");
    }

    #[test]
    fn stops_unpacking_after_the_maximum() {
        let archive = archive(&[("file", &vec![0; 1_000_000])]);
        assert!(archive.len() < 10_000);
        let read = |maximum| read_file(&archive, "file", maximum);
        assert_eq!(read(1_000_000).expect("it is allowed").len(), 1_000_000);
        for maximum in [999_999, 1000] {
            let error = read(maximum).expect_err("the file is too large");
            assert_eq!(
                error.to_string(),
                format!("`file` has more than {maximum} bytes")
            );
        }
    }
}
