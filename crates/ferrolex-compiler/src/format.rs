//! The layout of compiled word lists.

use crate::LoadError;

pub(crate) const MAGIC: [u8; 8] = *b"FLEXDIC\0";
pub(crate) const FORMAT_VERSION: u16 = 2;
pub(crate) const HEADER_SIZE: usize = 64;
pub(crate) const HEADER_SIZE_U16: u16 = 64;
pub(crate) const INDEX_ENTRY_SIZE: usize = 4;
pub(crate) const FREQUENCY_SIZE: usize = 8;
pub(crate) const CHECKSUM_OFFSET: usize = 16;
pub(crate) const CHECKSUM_END: usize = CHECKSUM_OFFSET + 8;

pub(crate) const VERSION_OFFSET: usize = 8;
pub(crate) const HEADER_SIZE_OFFSET: usize = 10;
pub(crate) const FLAGS_OFFSET: usize = 12;
pub(crate) const WORD_COUNT_OFFSET: usize = 24;
pub(crate) const INDEX_OFFSET: usize = 32;
pub(crate) const DATA_OFFSET: usize = 40;
pub(crate) const DATA_LEN_OFFSET: usize = 48;
pub(crate) const FILE_LEN_OFFSET: usize = 56;
pub(crate) const FEATURE_FREQUENCIES: u32 = 1;

/// Self-describing metadata available without decoding dictionary words.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CompiledArtifactMetadata {
    format_version: u16,
    feature_bits: u32,
    word_count: u64,
}

impl CompiledArtifactMetadata {
    /// Serialized layout version.
    #[must_use]
    pub const fn format_version(self) -> u16 {
        self.format_version
    }

    /// Feature bits declared by the artifact.
    #[must_use]
    pub const fn feature_bits(self) -> u32 {
        self.feature_bits
    }

    /// Number of unique exact words.
    #[must_use]
    pub const fn word_count(self) -> u64 {
        self.word_count
    }
}

/// Largest compiled artifact accepted by the version-2 runtime.
///
/// Command-line callers should check a file's metadata before reading it; the
/// in-memory loader repeats the limit for embedded callers.
pub const MAX_COMPILED_ARTIFACT_BYTES: usize = 128 * 1024 * 1024;

/// Inspects a `FLEXDIC` header after its integrity checks.
///
/// This validates the fixed header and checksum without decoding every entry.
/// Use [`CompiledDictionary::validate`](crate::CompiledDictionary::validate) when the
/// complete structural scan is required.
///
/// # Errors
///
/// Returns [`LoadError`] when the artifact cannot be recognized safely.
pub fn inspect_compiled_artifact(bytes: &[u8]) -> Result<CompiledArtifactMetadata, LoadError> {
    if bytes.len() > MAX_COMPILED_ARTIFACT_BYTES {
        return Err(LoadError::ArtifactTooLarge {
            actual: bytes.len(),
        });
    }
    validate_header(bytes)?;
    Ok(CompiledArtifactMetadata {
        format_version: required_u16(bytes, VERSION_OFFSET)?,
        feature_bits: required_u32(bytes, FLAGS_OFFSET)?,
        word_count: required_u64(bytes, WORD_COUNT_OFFSET)?,
    })
}

pub(crate) fn validate_header(bytes: &[u8]) -> Result<(), LoadError> {
    if bytes.len() < HEADER_SIZE {
        return Err(truncated_header(bytes));
    }
    if bytes[..MAGIC.len()] != MAGIC {
        return Err(LoadError::InvalidMagic);
    }

    let version = required_u16(bytes, VERSION_OFFSET)?;
    if version != FORMAT_VERSION {
        return Err(LoadError::UnsupportedVersion { found: version });
    }
    let header_size = required_u16(bytes, HEADER_SIZE_OFFSET)?;
    if header_size != HEADER_SIZE_U16 {
        return Err(LoadError::InvalidHeaderSize { found: header_size });
    }
    let flags = required_u32(bytes, FLAGS_OFFSET)?;
    if flags & !FEATURE_FREQUENCIES != 0 {
        return Err(LoadError::UnsupportedFeatures { found: flags });
    }

    let declared_len = required_u64(bytes, FILE_LEN_OFFSET)?;
    if usize::try_from(declared_len).ok() != Some(bytes.len()) {
        return Err(LoadError::FileLengthMismatch {
            declared: declared_len,
            actual: bytes.len(),
        });
    }
    let declared_checksum = required_u64(bytes, CHECKSUM_OFFSET)?;
    let actual_checksum = checksum(bytes);
    if declared_checksum != actual_checksum {
        return Err(LoadError::ChecksumMismatch {
            declared: declared_checksum,
            actual: actual_checksum,
        });
    }
    Ok(())
}

pub(crate) fn truncated_header(bytes: &[u8]) -> LoadError {
    LoadError::TruncatedHeader {
        actual: bytes.len(),
    }
}

pub(crate) fn required_u16(bytes: &[u8], offset: usize) -> Result<u16, LoadError> {
    read_u16(bytes, offset).ok_or_else(|| truncated_header(bytes))
}

pub(crate) fn required_u32(bytes: &[u8], offset: usize) -> Result<u32, LoadError> {
    read_u32(bytes, offset).ok_or_else(|| truncated_header(bytes))
}

pub(crate) fn required_u64(bytes: &[u8], offset: usize) -> Result<u64, LoadError> {
    read_u64(bytes, offset).ok_or_else(|| truncated_header(bytes))
}

pub(crate) fn align_to_eight(value: usize) -> Option<usize> {
    value.checked_add(7).map(|value| value & !7)
}

pub(crate) fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    bytes
        .get(offset..offset.checked_add(2)?)?
        .try_into()
        .ok()
        .map(u16::from_le_bytes)
}

pub(crate) fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    bytes
        .get(offset..offset.checked_add(4)?)?
        .try_into()
        .ok()
        .map(u32::from_le_bytes)
}

pub(crate) fn read_u64(bytes: &[u8], offset: usize) -> Option<u64> {
    bytes
        .get(offset..offset.checked_add(8)?)?
        .try_into()
        .ok()
        .map(u64::from_le_bytes)
}

pub(crate) fn put_u16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

pub(crate) fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

pub(crate) fn put_u64(bytes: &mut [u8], offset: usize, value: u64) {
    bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}

/// Computes the format's non-cryptographic FNV-1a integrity checksum.
///
/// The checksum field itself is logically zero while calculating the result.
/// It detects accidental corruption cheaply; it is not a signature or security
/// boundary.
pub(crate) fn checksum(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    fn extend(mut hash: u64, bytes: &[u8]) -> u64 {
        for &byte in bytes {
            hash = (hash ^ u64::from(byte)).wrapping_mul(PRIME);
        }
        hash
    }

    let checksum_offset = bytes.len().min(CHECKSUM_OFFSET);
    let checksum_end = bytes.len().min(CHECKSUM_END);
    let hash = extend(OFFSET_BASIS, &bytes[..checksum_offset]);
    let zeroed_checksum = [0; CHECKSUM_END - CHECKSUM_OFFSET];
    let hash = extend(
        hash,
        &zeroed_checksum[..checksum_end.saturating_sub(checksum_offset)],
    );
    extend(hash, &bytes[checksum_end..])
}
