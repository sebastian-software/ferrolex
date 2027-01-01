//! Stores the files of dictionaries.

use std::error::Error;
use std::fmt::{self, Write as _};
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use crate::CatalogDictionary;
use crate::cache_file::write_new;

/// The size of the largest file that a [`DictionaryCache`] reads, in bytes.
///
/// The largest one of the catalog has about 10 MB. Programs that unpack an archive can use
/// the same limit, because a small archive can contain a very large file.
pub const MAX_FILE_BYTES: u64 = 64 << 20;

/// A directory with dictionaries of the catalog.
///
/// Every dictionary has a directory with the name of its locale in there. Unpack flat
/// archives into that directory and archives with a locale folder into the cache root. The
/// directories of the locales and the files must not be links.
///
/// Only you and programs that you trust should be able to write to the directory. The cache
/// notices wrong files, but not a program that replaces them after the check.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DictionaryCache {
    root: PathBuf,
}

impl DictionaryCache {
    /// Uses a directory as a cache. It is created when the first dictionary is stored.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Returns where the files of a dictionary are, or `None` if one of them is missing.
    ///
    /// # Errors
    ///
    /// Returns an error if a file cannot be read or differs from the catalog.
    pub fn find(
        &self,
        dictionary: CatalogDictionary,
    ) -> Result<Option<InstalledDictionary>, CacheError> {
        if !is_directory(&self.directory(dictionary))? {
            return Ok(None);
        }
        let installed = self.paths(dictionary);
        // Another file is an error, even if the first one is missing.
        let has_aff = is_cached(&installed.aff_path, dictionary.aff_sha256())?;
        let has_dic = is_cached(&installed.dic_path, dictionary.dic_sha256())?;
        Ok((has_aff && has_dic).then_some(installed))
    }

    /// Stores the contents of an affix file and a dictionary file.
    ///
    /// Nothing is written if one of them or an existing file differs from the catalog. Each
    /// file is written completely or not at all, also if several programs do it at the same
    /// time. Files that are already there are not replaced.
    ///
    /// # Errors
    ///
    /// Returns an error if the contents or an existing file differ from the catalog, or if
    /// the file system has a problem.
    pub fn store(
        &self,
        dictionary: CatalogDictionary,
        aff: &[u8],
        dic: &[u8],
    ) -> Result<InstalledDictionary, CacheError> {
        self.save(dictionary, aff, dic, false)
    }

    /// Stores verified files, replacing regular files with different contents.
    ///
    /// Both checksums and both destination types are checked before the first
    /// write. Each file is replaced atomically. If the second write fails, retry
    /// the operation to finish the update.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid contents, links, nonregular files, or I/O errors.
    pub fn replace(
        &self,
        dictionary: CatalogDictionary,
        aff: &[u8],
        dic: &[u8],
    ) -> Result<InstalledDictionary, CacheError> {
        self.save(dictionary, aff, dic, true)
    }

    fn save(
        &self,
        dictionary: CatalogDictionary,
        aff: &[u8],
        dic: &[u8],
        replace: bool,
    ) -> Result<InstalledDictionary, CacheError> {
        check(aff, dictionary.aff_file_name(), dictionary.aff_sha256())?;
        check(dic, dictionary.dic_file_name(), dictionary.dic_sha256())?;

        let directory = self.directory(dictionary);
        if !is_directory(&directory)? {
            fs::create_dir_all(&directory).map_err(CacheError::write(&directory))?;
        }
        let installed = self.paths(dictionary);
        let files = [
            (&installed.aff_path, aff, dictionary.aff_sha256()),
            (&installed.dic_path, dic, dictionary.dic_sha256()),
        ];
        let mut pending = Vec::new();
        for (path, bytes, digest) in files {
            match is_cached(path, digest) {
                Ok(true) => {}
                Ok(false) => pending.push((path, bytes, Some(digest))),
                Err(CacheError::Conflict { .. }) if replace => pending.push((path, bytes, None)),
                Err(error) => return Err(error),
            }
        }
        for (path, bytes, digest) in pending {
            if let Some(digest) = digest {
                write_new(path, bytes, digest)?;
            } else {
                crate::cache_file::replace(path, bytes)?;
            }
        }
        Ok(installed)
    }

    fn directory(&self, dictionary: CatalogDictionary) -> PathBuf {
        self.root.join(dictionary.locale())
    }

    fn paths(&self, dictionary: CatalogDictionary) -> InstalledDictionary {
        let directory = self.directory(dictionary);
        InstalledDictionary {
            aff_path: directory.join(dictionary.aff_file_name()),
            dic_path: directory.join(dictionary.dic_file_name()),
        }
    }
}

/// The files of a dictionary in a [`DictionaryCache`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstalledDictionary {
    aff_path: PathBuf,
    dic_path: PathBuf,
}

impl InstalledDictionary {
    /// Stores ranking data from the same verified release archive as this dictionary.
    /// The caller verifies the archive digest before extracting its entries.
    ///
    /// # Errors
    ///
    /// Returns an error for conflicting files unless replacement is enabled,
    /// or if a file cannot be written.
    pub fn store_ranking(
        &self,
        frequencies: &[u8],
        weights: &[u8],
        notice: &[u8],
        replace: bool,
    ) -> Result<(), CacheError> {
        self.store_ranking_with_pairs(frequencies, weights, None, notice, replace)
    }

    /// Stores ranking data and optional word pairs from a verified archive.
    ///
    /// # Errors
    ///
    /// Returns an error on a write failure or a conflict without replacement.
    pub fn store_ranking_with_pairs(
        &self,
        frequencies: &[u8],
        weights: &[u8],
        pairs: Option<&[u8]>,
        notice: &[u8],
        replace: bool,
    ) -> Result<(), CacheError> {
        self.store_ranking_bundle(frequencies, weights, pairs, None, notice, replace)
    }

    /// Stores ranking data, including optional contextual spelling rules.
    ///
    /// # Errors
    ///
    /// Returns an error on a write failure or a conflict without replacement.
    pub fn store_ranking_bundle(
        &self,
        frequencies: &[u8],
        weights: &[u8],
        pairs: Option<&[u8]>,
        rules: Option<&[u8]>,
        notice: &[u8],
        replace: bool,
    ) -> Result<(), CacheError> {
        let Some(code) = self
            .aff_path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.get(..2))
        else {
            return Ok(());
        };
        let model = if weights.starts_with(b"ferrolex-errors-v2\t") {
            "errors-v2"
        } else {
            "errors"
        };
        let files = [
            ("RANKING.md".to_string(), notice),
            (format!("{code}.freq.tsv"), frequencies),
            (format!("{code}.{model}.tsv"), weights),
        ];
        let context = pairs.map(|data| (format!("{code}.pairs.tsv"), data));
        let rules = rules.map(|data| (format!("{code}.rules.tsv"), data));
        for (name, data) in files.into_iter().chain(context).chain(rules) {
            let path = self.aff_path.with_file_name(name);
            let digest = hex_sha256(data);
            match is_cached(&path, &digest) {
                Ok(true) => {}
                Ok(false) => write_new(&path, data, &digest)?,
                Err(CacheError::Conflict { .. }) if replace => {
                    crate::cache_file::replace(&path, data)?;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// Returns the path of the affix file.
    #[must_use]
    pub fn aff_path(&self) -> &Path {
        &self.aff_path
    }

    /// Returns the path of the dictionary file.
    #[must_use]
    pub fn dic_path(&self) -> &Path {
        &self.dic_path
    }
}

/// Why a [`DictionaryCache`] could not find or store a dictionary.
#[derive(Debug)]
#[non_exhaustive]
pub enum CacheError {
    /// The contents of a file differ from the catalog.
    WrongContents {
        /// The name of the file.
        file_name: &'static str,
        /// The SHA-256 digest in the catalog.
        expected: &'static str,
        /// The SHA-256 digest of the contents.
        actual: String,
    },
    /// Another file already has this path in the cache.
    Conflict {
        /// The path in the cache.
        path: PathBuf,
    },
    /// The path is a link, a device, or something else that is not expected there.
    WrongKind {
        /// The path in the cache.
        path: PathBuf,
        /// What has to be there: a file or a directory.
        expected: &'static str,
    },
    /// A file in the cache could not be read.
    Read {
        /// The path in the cache.
        path: PathBuf,
        /// What the file system reports.
        source: io::Error,
    },
    /// A file or directory could not be written.
    Write {
        /// The path in the cache.
        path: PathBuf,
        /// What the file system reports.
        source: io::Error,
    },
}

impl CacheError {
    /// Adds the path to an error of the file system.
    fn read(path: &Path) -> impl FnOnce(io::Error) -> Self {
        let path = path.to_path_buf();
        move |source| Self::Read { path, source }
    }

    /// Adds the path to an error of the file system.
    pub(crate) fn write(path: &Path) -> impl FnOnce(io::Error) -> Self {
        let path = path.to_path_buf();
        move |source| Self::Write { path, source }
    }
}

impl fmt::Display for CacheError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongContents {
                file_name,
                expected,
                actual,
            } => write!(
                formatter,
                "`{file_name}` differs from the catalog (SHA-256 {actual} instead of {expected})"
            ),
            Self::Conflict { path } => write!(
                formatter,
                "`{}` is another file than in the catalog and was not replaced",
                path.display()
            ),
            Self::WrongKind { path, expected } => write!(
                formatter,
                "`{}` has to be a {expected} and not a link",
                path.display()
            ),
            Self::Read { path, .. } => write!(formatter, "could not read `{}`", path.display()),
            Self::Write { path, .. } => write!(formatter, "could not write `{}`", path.display()),
        }
    }
}

impl Error for CacheError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Read { source, .. } | Self::Write { source, .. } => Some(source),
            Self::WrongContents { .. } | Self::Conflict { .. } | Self::WrongKind { .. } => None,
        }
    }
}

fn check(bytes: &[u8], file_name: &'static str, expected: &'static str) -> Result<(), CacheError> {
    let actual = hex_sha256(bytes);
    if actual == expected {
        return Ok(());
    }
    Err(CacheError::WrongContents {
        file_name,
        expected,
        actual,
    })
}

/// Whether the file is there. It is an error if the path has other contents.
pub(crate) fn is_cached(path: &Path, sha256: &str) -> Result<bool, CacheError> {
    let Some(metadata) = metadata(path)? else {
        return Ok(false);
    };
    // A link can lead out of the cache, and a pipe can block forever.
    if !metadata.is_file() {
        return Err(CacheError::WrongKind {
            path: path.to_path_buf(),
            expected: "file",
        });
    }
    if metadata.len() <= MAX_FILE_BYTES {
        let bytes = fs::read(path).map_err(CacheError::read(path))?;
        if hex_sha256(&bytes) == sha256 {
            return Ok(true);
        }
    }
    Err(CacheError::Conflict {
        path: path.to_path_buf(),
    })
}

/// Whether the directory is there. It is an error if the path is something else.
fn is_directory(path: &Path) -> Result<bool, CacheError> {
    match metadata(path)? {
        None => Ok(false),
        Some(metadata) if metadata.is_dir() => Ok(true),
        Some(_) => Err(CacheError::WrongKind {
            path: path.to_path_buf(),
            expected: "directory",
        }),
    }
}

/// Describes what has this path, without following a link.
fn metadata(path: &Path) -> Result<Option<Metadata>, CacheError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(CacheError::read(path)(error)),
    }
}

/// The digest in lowercase hexadecimal, as in the catalog.
pub(crate) fn hex_sha256(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(text, "{byte:02x}").expect("writing to a string does not fail");
    }
    text
}
