//! Looks up words in compiled word lists.

use std::cmp::Ordering;
use std::fmt;
use std::sync::{Arc, OnceLock};

use ferrolex_core::{Candidate, CandidateIndex, CandidateSource, Dictionary};

use crate::format::{
    DATA_LEN_OFFSET, DATA_OFFSET, FEATURE_FREQUENCIES, FLAGS_OFFSET, FREQUENCY_SIZE, HEADER_SIZE,
    INDEX_ENTRY_SIZE, INDEX_OFFSET, WORD_COUNT_OFFSET, align_to_eight, read_u32, read_u64,
    required_u32, required_u64, validate_header,
};
use crate::{LayoutError, LoadError, MAX_COMPILED_ARTIFACT_BYTES, ValidationError};

/// A compiled exact-word dictionary backed by its serialized bytes.
///
/// The backing byte vector is intentionally retained rather than decoded into
/// pointer-heavy runtime objects. A caller that later supplies a memory map can
/// use the same layout and bounds-checking rules.
#[derive(Clone)]
pub struct CompiledDictionary {
    bytes: Vec<u8>,
    word_count: usize,
    index_offset: usize,
    data_offset: usize,
    data_len: usize,
    frequency_offset: Option<usize>,
    candidate_index: Arc<OnceLock<CandidateIndex>>,
}

impl fmt::Debug for CompiledDictionary {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CompiledDictionary")
            .field("len", &self.len())
            .field("has_frequencies", &self.frequency_offset.is_some())
            .finish_non_exhaustive()
    }
}

impl PartialEq for CompiledDictionary {
    fn eq(&self, other: &Self) -> bool {
        self.bytes == other.bytes
    }
}

impl Eq for CompiledDictionary {}

impl CompiledDictionary {
    /// Loads a format-version-2 dictionary after a fixed-header and checksum check.
    ///
    /// This does not scan every index entry. Call [`Self::validate`] when a
    /// complete structural validation is required.
    ///
    /// # Errors
    ///
    /// Returns a [`LoadError`] when the header, cheap layout checks, or checksum
    /// cannot be trusted.
    pub fn load(bytes: Vec<u8>) -> Result<Self, LoadError> {
        if bytes.len() > MAX_COMPILED_ARTIFACT_BYTES {
            return Err(LoadError::ArtifactTooLarge {
                actual: bytes.len(),
            });
        }
        validate_header(&bytes)?;
        let invalid = |reason| LoadError::InvalidLayout { reason };
        let field = |offset| {
            usize::try_from(required_u64(&bytes, offset)?)
                .map_err(|_| invalid(LayoutError::OffsetDoesNotFit))
        };
        let word_count = field(WORD_COUNT_OFFSET)?;
        let index_offset = field(INDEX_OFFSET)?;
        let data_offset = field(DATA_OFFSET)?;
        let data_len = field(DATA_LEN_OFFSET)?;
        if index_offset % 8 != 0 || data_offset % 8 != 0 {
            return Err(invalid(LayoutError::UnalignedSection));
        }

        let index_end = word_count
            .checked_mul(INDEX_ENTRY_SIZE)
            .and_then(|length| index_offset.checked_add(length))
            .filter(|end| *end <= data_offset && *end <= bytes.len());
        if index_offset < HEADER_SIZE || index_end.is_none() {
            return Err(invalid(LayoutError::IndexOutsideFile));
        }

        let data_end = data_offset.checked_add(data_len);
        let has_frequencies = required_u32(&bytes, FLAGS_OFFSET)? & FEATURE_FREQUENCIES != 0;
        let frequency_offset = data_end
            .filter(|_| has_frequencies)
            .and_then(align_to_eight);
        let file_end = if has_frequencies {
            word_count
                .checked_mul(FREQUENCY_SIZE)
                .and_then(|length| frequency_offset?.checked_add(length))
        } else {
            data_end
        };
        if file_end != Some(bytes.len()) {
            return Err(invalid(LayoutError::DataOutsideFile));
        }

        Ok(Self {
            bytes,
            word_count,
            index_offset,
            data_offset,
            data_len,
            frequency_offset,
            candidate_index: Arc::new(OnceLock::new()),
        })
    }

    /// Validates every word offset, UTF-8 payload, and sort-order invariant, and that
    /// the file has no bytes without a meaning.
    ///
    /// # Errors
    ///
    /// Returns a [`ValidationError`] with the malformed entry where applicable.
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.validate_sections()?;
        let mut previous = None::<&[u8]>;
        for entry in 0..self.word_count {
            let word = self.word_bytes(entry)?;
            if word.is_empty() {
                return Err(ValidationError::EmptyWord { entry });
            }
            if std::str::from_utf8(word).is_err() {
                return Err(ValidationError::InvalidUtf8 { entry });
            }
            if previous.is_some_and(|previous| previous >= word) {
                return Err(ValidationError::UnsortedWords { entry });
            }
            previous = Some(word);
        }
        Ok(())
    }

    /// Checks that only zeros for alignment lie between the sections.
    fn validate_sections(&self) -> Result<(), ValidationError> {
        // Loading has checked that all sections are inside the file, in this order.
        let index_end = self.index_offset + self.word_count * INDEX_ENTRY_SIZE;
        let data_end = self.data_offset + self.data_len;
        let bytes_before_words = if self.is_empty() {
            self.data_len
        } else {
            self.word_offsets(0).map_or(0, |(start, _)| start)
        };
        let is_padding = |start: usize, end: usize| {
            align_to_eight(start) == Some(end)
                && self.bytes[start..end].iter().all(|byte| *byte == 0)
        };
        let unexpected = if self.index_offset != HEADER_SIZE {
            HEADER_SIZE
        } else if !is_padding(index_end, self.data_offset) {
            index_end
        } else if bytes_before_words != 0 {
            self.data_offset
        } else if self
            .frequency_offset
            .is_some_and(|offset| !is_padding(data_end, offset))
        {
            data_end
        } else {
            return Ok(());
        };
        Err(ValidationError::UnexpectedBytes { offset: unexpected })
    }

    /// Returns whether the list has exactly this word.
    #[must_use]
    pub fn contains(&self, word: &str) -> bool {
        self.word_index(word).is_some()
    }

    /// Returns the number of compiled unique words.
    #[must_use]
    pub fn len(&self) -> usize {
        self.word_count
    }

    /// Returns whether no words are present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.word_count == 0
    }

    /// Returns the complete format bytes without copying them.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Visits valid UTF-8 words in serialized byte-lexical order.
    ///
    /// This does not allocate or force paranoid validation. A malformed entry
    /// accepted by fast loading is simply not exposed as a candidate; callers
    /// that require a structural guarantee should call [`Self::validate`]
    /// before using the artifact.
    pub fn words(&self) -> impl Iterator<Item = &str> + '_ {
        (0..self.word_count).filter_map(|entry| self.word_at(entry))
    }

    /// Returns an optional ranking frequency for an exact stored word.
    #[must_use]
    pub fn frequency(&self, word: &str) -> Option<u64> {
        self.word_index(word)
            .and_then(|entry| self.frequency_at(entry))
    }

    fn word_at(&self, entry: usize) -> Option<&str> {
        std::str::from_utf8(self.word_bytes(entry).ok()?).ok()
    }

    fn frequency_at(&self, entry: usize) -> Option<u64> {
        let offset = self
            .frequency_offset?
            .checked_add(entry.checked_mul(FREQUENCY_SIZE)?)?;
        read_u64(&self.bytes, offset).filter(|frequency| *frequency != 0)
    }

    fn word_bytes(&self, entry: usize) -> Result<&[u8], ValidationError> {
        let (start, end) = self
            .word_offsets(entry)
            .ok_or(ValidationError::TruncatedIndex { entry })?;
        // Loading has checked that the whole data section is inside the file.
        self.bytes[self.data_offset..self.data_offset + self.data_len]
            .get(start..end)
            .ok_or(ValidationError::WordOutsideData { entry })
    }

    fn word_offsets(&self, entry: usize) -> Option<(usize, usize)> {
        let index_entry = self
            .index_offset
            .checked_add(entry.checked_mul(INDEX_ENTRY_SIZE)?)?;
        let start = usize::try_from(read_u32(&self.bytes, index_entry)?).ok()?;
        let end = if entry.checked_add(1)? < self.word_count {
            let next_entry = self
                .index_offset
                .checked_add(entry.checked_add(1)?.checked_mul(INDEX_ENTRY_SIZE)?)?;
            usize::try_from(read_u32(&self.bytes, next_entry)?).ok()?
        } else {
            self.data_len
        };
        Some((start, end))
    }

    fn word_index(&self, word: &str) -> Option<usize> {
        let mut left = 0_usize;
        let mut right = self.word_count;
        while left < right {
            let middle = left + (right - left) / 2;
            let candidate = self.word_bytes(middle).ok()?;
            match candidate.cmp(word.as_bytes()) {
                Ordering::Less => left = middle + 1,
                Ordering::Equal => return Some(middle),
                Ordering::Greater => right = middle,
            }
        }
        None
    }
}

impl CandidateSource for CompiledDictionary {
    fn visit_candidates(
        &self,
        word: &str,
        max_distance: usize,
        visitor: &mut dyn FnMut(Candidate<'_>),
    ) {
        let index = self.candidate_index.get_or_init(|| {
            // The index never finds the empty text of malformed entries.
            let words = (0..self.word_count).map(|entry| self.word_at(entry).unwrap_or_default());
            CandidateIndex::new(words)
        });
        for entry in index.similar_to(word, max_distance) {
            if let Some(word) = self.word_at(entry) {
                visitor(Candidate::new(word).with_frequency(self.frequency_at(entry)));
            }
        }
    }
}

impl Dictionary for CompiledDictionary {
    fn contains(&self, word: &str) -> bool {
        self.contains(word)
    }

    fn revision(&self) -> Option<u64> {
        Some(0)
    }

    fn as_candidate_source(&self) -> Option<&dyn CandidateSource> {
        Some(self)
    }
}
