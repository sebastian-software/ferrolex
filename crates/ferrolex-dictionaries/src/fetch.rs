//! What the installer needs from the program that uses it.

use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;

pub(crate) const DEFAULT_MAX_FILE_BYTES: usize = 64 * 1024 * 1024;

/// Gets the files of a dictionary for the installer.
///
/// This crate cannot download anything itself. The `ferrolex` command, for example, takes the
/// files from an archive, which it only downloads with the consent of the user.
pub trait Fetcher {
    /// Gets all bytes of the file with this HTTPS URL.
    ///
    /// # Errors
    ///
    /// Implementations return [`FetchError`] when the transport or response
    /// cannot get the file.
    fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError>;

    /// Gets response bytes while enforcing a caller-selected upper bound.
    ///
    /// The default implementation preserves compatibility with fetchers that
    /// acquire the complete response before checking its length. Streaming
    /// transports should override this method so they can stop reading after
    /// `maximum_file_bytes + 1` bytes.
    ///
    /// # Errors
    ///
    /// Returns [`FetchError::FileTooLarge`] when the response exceeds
    /// `maximum_file_bytes`, or another [`FetchError`] from [`Self::fetch`].
    fn fetch_with_limit(
        &self,
        url: &str,
        maximum_file_bytes: usize,
    ) -> Result<Vec<u8>, FetchError> {
        enforce_response_limit(url, self.fetch(url)?, maximum_file_bytes)
    }
}

pub(crate) fn enforce_response_limit(
    url: &str,
    bytes: Vec<u8>,
    maximum_file_bytes: usize,
) -> Result<Vec<u8>, FetchError> {
    if bytes.len() > maximum_file_bytes {
        return Err(FetchError::FileTooLarge {
            url: url.to_owned(),
            limit: maximum_file_bytes,
            actual: bytes.len(),
        });
    }
    Ok(bytes)
}

/// A missing file, wrong bytes, or a problem with the cache.
#[derive(Debug)]
#[non_exhaustive]
pub enum FetchError {
    /// There was no way to get the file, for example because a download failed.
    Transport(String),
    /// The response body could not be read.
    Read(io::Error),
    /// Response exceeded the caller's per-file bound.
    FileTooLarge {
        /// Source URL whose response exceeded the configured bound.
        url: String,
        /// Configured maximum response size in bytes.
        limit: usize,
        /// Observed response size in bytes.
        actual: usize,
    },
    /// Bytes differed from the reviewed manifest.
    ChecksumMismatch {
        /// Source URL whose bytes did not match the reviewed digest.
        url: String,
        /// Reviewed SHA-256 digest.
        expected: String,
        /// SHA-256 digest calculated from the received bytes.
        actual: String,
    },
    /// Cache root or locale directory could not be created.
    CreateCache {
        /// Cache path that could not be created.
        path: PathBuf,
        /// Underlying filesystem error.
        source: io::Error,
    },
    /// Existing cache data could not be read for conflict detection.
    ReadCache {
        /// Existing cache path that could not be read.
        path: PathBuf,
        /// Underlying filesystem error.
        source: io::Error,
    },
    /// A cache file already occupied the target path and was left untouched.
    CacheConflict(PathBuf),
    /// Temporary cache file could not be created, written, or atomically moved.
    WriteCache {
        /// Target cache path that could not be written or atomically moved.
        path: PathBuf,
        /// Underlying filesystem error.
        source: io::Error,
    },
}

impl fmt::Display for FetchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(message) => write!(formatter, "dictionary download failed: {message}"),
            Self::Read(source) => write!(formatter, "could not read dictionary response: {source}"),
            Self::FileTooLarge { url, limit, actual } => {
                write!(
                    formatter,
                    "dictionary response `{url}` is {actual} bytes, above {limit} byte limit"
                )
            }
            Self::ChecksumMismatch {
                url,
                expected,
                actual,
            } => write!(
                formatter,
                "SHA-256 mismatch for `{url}` (expected {expected}, got {actual})"
            ),
            Self::CreateCache { path, source } => {
                write!(
                    formatter,
                    "could not create cache directory `{}`: {source}",
                    path.display()
                )
            }
            Self::ReadCache { path, source } => {
                write!(
                    formatter,
                    "could not read cache file `{}`: {source}",
                    path.display()
                )
            }
            Self::CacheConflict(path) => write!(
                formatter,
                "cache file `{}` is already occupied; its bytes were not replaced",
                path.display()
            ),
            Self::WriteCache { path, source } => {
                write!(
                    formatter,
                    "could not atomically write cache file `{}`: {source}",
                    path.display()
                )
            }
        }
    }
}

impl Error for FetchError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Read(source)
            | Self::CreateCache { source, .. }
            | Self::ReadCache { source, .. }
            | Self::WriteCache { source, .. } => Some(source),
            Self::Transport(_)
            | Self::FileTooLarge { .. }
            | Self::ChecksumMismatch { .. }
            | Self::CacheConflict(_) => None,
        }
    }
}
