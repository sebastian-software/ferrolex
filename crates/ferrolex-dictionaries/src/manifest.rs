//! Descriptions of files with their expected digests.

use std::error::Error;
use std::fmt::{self, Write as _};
use std::path::{Component, Path};

use sha2::{Digest as _, Sha256};

/// The files of a dictionary with their addresses and SHA-256 digests.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedDictionary {
    pub(crate) locale: String,
    pub(crate) revision: String,
    pub(crate) license_spdx_expression: String,
    pub(crate) license_label: String,
    pub(crate) license_notice_url: String,
    pub(crate) aff: VerifiedFile,
    pub(crate) dic: VerifiedFile,
}

impl VerifiedDictionary {
    /// Creates a custom reviewed manifest, useful for a source registry.
    ///
    /// # Errors
    ///
    /// Returns an error when the locale would escape a cache directory, the
    /// SPDX expression is empty, or the license notice is not an absolute HTTPS
    /// URL.
    pub fn new(
        locale: impl Into<String>,
        revision: impl Into<String>,
        license_spdx_expression: impl Into<String>,
        license_label: impl Into<String>,
        license_notice_url: impl Into<String>,
        aff: VerifiedFile,
        dic: VerifiedFile,
    ) -> Result<Self, ManifestError> {
        let locale = locale.into();
        if !is_safe_locale(&locale) {
            return Err(ManifestError::UnsafeLocale(locale));
        }
        let license_spdx_expression = license_spdx_expression.into();
        if license_spdx_expression.trim().is_empty() {
            return Err(ManifestError::MissingLicenseExpression);
        }
        let license_notice_url = license_notice_url.into();
        if !is_https_url(&license_notice_url) {
            return Err(ManifestError::InsecureUrl);
        }
        Ok(Self {
            locale,
            revision: revision.into(),
            license_spdx_expression,
            license_label: license_label.into(),
            license_notice_url,
            aff,
            dic,
        })
    }

    /// Locale identifying the dedicated cache directory.
    #[must_use]
    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// Upstream revision recorded by the review manifest.
    #[must_use]
    pub fn revision(&self) -> &str {
        &self.revision
    }

    /// Reviewed SPDX license identifier or expression for the source pair.
    #[must_use]
    pub fn license_spdx_expression(&self) -> &str {
        &self.license_spdx_expression
    }

    /// Source's locale-specific license label.
    #[must_use]
    pub fn license_label(&self) -> &str {
        &self.license_label
    }

    /// HTTPS URL for the source's locale-specific license notice.
    #[must_use]
    pub fn license_notice_url(&self) -> &str {
        &self.license_notice_url
    }

    /// Reviewed affix file descriptor.
    #[must_use]
    pub fn aff(&self) -> &VerifiedFile {
        &self.aff
    }

    /// Reviewed word-list file descriptor.
    #[must_use]
    pub fn dic(&self) -> &VerifiedFile {
        &self.dic
    }
}

/// One remotely acquired file with a mandatory SHA-256 digest.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedFile {
    name: String,
    url: String,
    pub(crate) sha256: [u8; 32],
}

impl VerifiedFile {
    /// Creates one safe HTTPS file descriptor.
    ///
    /// # Errors
    ///
    /// Returns an error if the cache file name can escape its locale directory,
    /// the URL is not absolute HTTPS, or the digest is malformed.
    pub fn new(
        name: impl Into<String>,
        url: impl Into<String>,
        sha256: &str,
    ) -> Result<Self, ManifestError> {
        let name = name.into();
        if !is_safe_file_name(&name) {
            return Err(ManifestError::UnsafeFileName(name));
        }
        let url = url.into();
        if !is_https_url(&url) {
            return Err(ManifestError::InsecureUrl);
        }
        Ok(Self {
            name,
            url,
            sha256: parse_sha256(sha256)?,
        })
    }

    /// Cache file name, which contains no path separators.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// HTTPS source URL.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Expected SHA-256 in lowercase hexadecimal.
    #[must_use]
    pub fn sha256_hex(&self) -> String {
        hex_digest(&self.sha256)
    }
}

/// A rejected source or digest declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ManifestError {
    /// Cache component was not a safe locale identifier.
    UnsafeLocale(String),
    /// Cache file name would escape its assigned locale directory.
    UnsafeFileName(String),
    /// Source URL was not absolute HTTPS.
    InsecureUrl,
    /// SPDX license identity was missing from the manifest.
    MissingLicenseExpression,
    /// SHA-256 value was malformed.
    InvalidSha256(String),
}

impl fmt::Display for ManifestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsafeLocale(locale) => write!(formatter, "unsafe locale `{locale}`"),
            Self::UnsafeFileName(name) => write!(formatter, "unsafe cache file name `{name}`"),
            Self::InsecureUrl => formatter.write_str("dictionary sources must use HTTPS"),
            Self::MissingLicenseExpression => {
                formatter.write_str("dictionary manifest requires an SPDX license expression")
            }
            Self::InvalidSha256(value) => write!(formatter, "invalid SHA-256 digest `{value}`"),
        }
    }
}

impl Error for ManifestError {}

fn is_safe_locale(locale: &str) -> bool {
    !locale.is_empty()
        && locale
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

pub(crate) fn is_safe_file_name(name: &str) -> bool {
    Path::new(name)
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
        && Path::new(name).file_name().and_then(|value| value.to_str()) == Some(name)
}

pub(crate) fn is_https_url(url: &str) -> bool {
    url.starts_with("https://") && !url[8..].is_empty() && !url[8..].starts_with('/')
}

fn parse_sha256(value: &str) -> Result<[u8; 32], ManifestError> {
    if value.len() != 64 || !value.is_ascii() {
        return Err(ManifestError::InvalidSha256(value.to_owned()));
    }
    let mut digest = [0_u8; 32];
    for (index, byte) in digest.iter_mut().enumerate() {
        let offset = index * 2;
        *byte = u8::from_str_radix(&value[offset..offset + 2], 16)
            .map_err(|_| ManifestError::InvalidSha256(value.to_owned()))?;
    }
    Ok(digest)
}

pub(crate) fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub(crate) fn hex_digest(digest: &[u8; 32]) -> String {
    let mut value = String::with_capacity(64);
    for byte in digest {
        write!(&mut value, "{byte:02x}").expect("writing to String does not fail");
    }
    value
}
