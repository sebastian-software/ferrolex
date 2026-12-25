//! Checks and stores dictionaries.

use std::fs;
use std::path::{Path, PathBuf};

use crate::cache_file::{atomic_write_new, cache_matches};
use crate::fetch::DEFAULT_MAX_FILE_BYTES;
use crate::manifest::{hex_digest, sha256};
use crate::{FetchError, Fetcher, VerifiedDictionary, VerifiedFile};

/// Installer which owns no cache location; callers provide it per operation.
#[derive(Clone, Copy, Debug)]
pub struct DictionaryInstaller<F> {
    pub(crate) fetcher: F,
    maximum_file_bytes: usize,
}

impl<F> DictionaryInstaller<F> {
    /// Creates an installer with a 64 MiB per-file upper bound.
    #[must_use]
    pub const fn new(fetcher: F) -> Self {
        Self {
            fetcher,
            maximum_file_bytes: DEFAULT_MAX_FILE_BYTES,
        }
    }

    /// Sets a caller-reviewed per-file response limit.
    #[must_use]
    pub const fn with_maximum_file_bytes(mut self, maximum_file_bytes: usize) -> Self {
        self.maximum_file_bytes = maximum_file_bytes;
        self
    }
}

impl<F: Fetcher> DictionaryInstaller<F> {
    /// Gets both dictionary files from the fetcher, verifies them, and installs them.
    ///
    /// A file that is already there with the right bytes is used without the fetcher. Each
    /// file is written completely or not at all. After an error, one of them can be there.
    ///
    /// The cache root is never inferred from environment variables. The files
    /// land at `<cache_root>/<locale>/<manifest-file-name>`.
    ///
    /// # Errors
    ///
    /// Returns [`FetchError`] if the fetcher, the size, the digest, or the atomic
    /// cache write fails. Existing cache files with mismatched bytes are
    /// left untouched and return [`FetchError::CacheConflict`].
    pub fn install(
        &self,
        dictionary: &VerifiedDictionary,
        cache_root: &Path,
    ) -> Result<InstalledDictionary, FetchError> {
        let directory = cache_root.join(dictionary.locale());
        fs::create_dir_all(&directory).map_err(|source| FetchError::CreateCache {
            path: directory.clone(),
            source,
        })?;
        let aff_path = self.install_file(dictionary.aff(), &directory)?;
        let dic_path = self.install_file(dictionary.dic(), &directory)?;
        Ok(InstalledDictionary { aff_path, dic_path })
    }

    fn install_file(&self, file: &VerifiedFile, directory: &Path) -> Result<PathBuf, FetchError> {
        let destination = directory.join(file.name());
        if destination.exists() {
            if cache_matches(&destination, file.sha256)? {
                return Ok(destination);
            }
            return Err(FetchError::CacheConflict(destination));
        }

        let bytes = self
            .fetcher
            .fetch_with_limit(file.url(), self.maximum_file_bytes)?;
        if bytes.len() > self.maximum_file_bytes {
            return Err(FetchError::FileTooLarge {
                url: file.url().to_owned(),
                limit: self.maximum_file_bytes,
                actual: bytes.len(),
            });
        }
        let actual = sha256(&bytes);
        if actual != file.sha256 {
            return Err(FetchError::ChecksumMismatch {
                url: file.url().to_owned(),
                expected: file.sha256_hex(),
                actual: hex_digest(&actual),
            });
        }

        atomic_write_new(&destination, &bytes, file.sha256)?;
        Ok(destination)
    }
}

/// Result paths after a successful cache installation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstalledDictionary {
    aff_path: PathBuf,
    dic_path: PathBuf,
}

impl InstalledDictionary {
    /// Cached affix path.
    #[must_use]
    pub fn aff_path(&self) -> &Path {
        &self.aff_path
    }

    /// Cached dictionary path.
    #[must_use]
    pub fn dic_path(&self) -> &Path {
        &self.dic_path
    }
}
