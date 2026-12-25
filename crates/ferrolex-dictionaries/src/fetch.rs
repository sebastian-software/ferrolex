//! Downloads with limits for time and size.

use std::error::Error;
use std::fmt;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rustls::crypto::ring;
use ureq::tls::TlsConfig;

use crate::manifest::is_https_url;

pub(crate) const DEFAULT_MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub(crate) const RESPONSE_HEADER_TIMEOUT: Duration = Duration::from_secs(15);
pub(crate) const RESPONSE_BODY_TIMEOUT: Duration = Duration::from_secs(60);
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(75);

/// Transport abstraction so verification can be tested without a network.
pub trait Fetcher {
    /// Gets all response bytes for one HTTPS URL.
    ///
    /// # Errors
    ///
    /// Implementations return [`FetchError`] when the transport or response
    /// cannot satisfy their acquisition policy.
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

/// HTTPS fetcher backed by `ureq` and rustls root certificates.
#[derive(Clone, Copy, Debug, Default)]
pub struct UreqFetcher;

impl UreqFetcher {
    #[expect(
        deprecated,
        reason = "ring is easier to build than the default, which also needs CMake on some platforms"
    )]
    pub(crate) fn agent() -> ureq::Agent {
        ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .max_redirects(0)
                .timeout_connect(Some(CONNECT_TIMEOUT))
                .timeout_recv_response(Some(RESPONSE_HEADER_TIMEOUT))
                .timeout_recv_body(Some(RESPONSE_BODY_TIMEOUT))
                .timeout_global(Some(REQUEST_TIMEOUT))
                .tls_config(
                    TlsConfig::builder()
                        .unversioned_rustls_crypto_provider(Arc::new(ring::default_provider()))
                        .build(),
                )
                .build(),
        )
    }
}

impl Fetcher for UreqFetcher {
    fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        self.fetch_with_limit(url, DEFAULT_MAX_FILE_BYTES)
    }

    fn fetch_with_limit(
        &self,
        url: &str,
        maximum_file_bytes: usize,
    ) -> Result<Vec<u8>, FetchError> {
        if !is_https_url(url) {
            return Err(FetchError::InsecureUrl(url.to_owned()));
        }
        let response = Self::agent()
            .get(url)
            .call()
            .map_err(|error| map_ureq_error(url, error))?;
        reject_redirect(url, response.status())?;
        let mut reader = response.into_body().into_reader();
        read_response_with_limit(url, &mut reader, maximum_file_bytes)
    }
}

pub(crate) fn read_response_with_limit(
    url: &str,
    reader: &mut impl Read,
    maximum_file_bytes: usize,
) -> Result<Vec<u8>, FetchError> {
    let read_limit = u64::try_from(maximum_file_bytes.saturating_add(1)).unwrap_or(u64::MAX);
    let mut bytes = Vec::new();
    reader
        .take(read_limit)
        .read_to_end(&mut bytes)
        .map_err(|source| map_response_read_error(url, source))?;
    enforce_response_limit(url, bytes, maximum_file_bytes)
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

/// An acquisition, integrity, or cache failure.
#[derive(Debug)]
#[non_exhaustive]
pub enum FetchError {
    /// The requested URL is not HTTPS.
    InsecureUrl(String),
    /// The HTTP client rejected or could not complete the request.
    Transport(String),
    /// The source returned an HTTP redirect that was not followed.
    Redirect {
        /// Original source URL that returned the redirect.
        url: String,
        /// HTTP redirect status code.
        status: u16,
    },
    /// The HTTP client exceeded a configured timeout while fetching a source.
    Timeout {
        /// Source URL whose transfer did not complete in time.
        url: String,
        /// Transfer stage at which the timeout occurred.
        stage: String,
    },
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
            Self::InsecureUrl(url) => write!(formatter, "refusing non-HTTPS URL `{url}`"),
            Self::Transport(message) => write!(formatter, "dictionary download failed: {message}"),
            Self::Redirect { url, status } => {
                write!(formatter, "refusing HTTP redirect {status} from `{url}`")
            }
            Self::Timeout { url, stage } => {
                write!(
                    formatter,
                    "dictionary download timed out while {stage} for `{url}`"
                )
            }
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
            Self::InsecureUrl(_)
            | Self::Transport(_)
            | Self::Redirect { .. }
            | Self::Timeout { .. }
            | Self::FileTooLarge { .. }
            | Self::ChecksumMismatch { .. }
            | Self::CacheConflict(_) => None,
        }
    }
}

pub(crate) fn map_ureq_error(url: &str, error: ureq::Error) -> FetchError {
    match error {
        ureq::Error::Timeout(timeout) => timeout_error(url, timeout),
        other => FetchError::Transport(other.to_string()),
    }
}

pub(crate) fn reject_redirect(url: &str, status: ureq::http::StatusCode) -> Result<(), FetchError> {
    if status.is_redirection() {
        return Err(FetchError::Redirect {
            url: url.to_owned(),
            status: status.as_u16(),
        });
    }
    Ok(())
}

pub(crate) fn map_response_read_error(url: &str, source: io::Error) -> FetchError {
    let timeout = source
        .get_ref()
        .and_then(|error| error.downcast_ref::<ureq::Error>())
        .and_then(|error| match error {
            ureq::Error::Timeout(timeout) => Some(*timeout),
            _ => None,
        });
    match timeout {
        Some(timeout) => timeout_error(url, timeout),
        None => FetchError::Read(source),
    }
}

fn timeout_error(url: &str, timeout: ureq::Timeout) -> FetchError {
    FetchError::Timeout {
        url: url.to_owned(),
        stage: timeout.to_string(),
    }
}
