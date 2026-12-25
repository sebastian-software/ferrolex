//! Writes compiled word lists.

use crate::format::{
    CHECKSUM_OFFSET, DATA_LEN_OFFSET, DATA_OFFSET, FEATURE_FREQUENCIES, FILE_LEN_OFFSET,
    FLAGS_OFFSET, FORMAT_VERSION, FREQUENCY_SIZE, HEADER_SIZE, HEADER_SIZE_OFFSET, HEADER_SIZE_U16,
    INDEX_ENTRY_SIZE, INDEX_OFFSET, MAGIC, VERSION_OFFSET, WORD_COUNT_OFFSET, align_to_eight,
    checksum, put_u16, put_u32, put_u64,
};
use crate::{
    CompileError, FrequencyListError, MAX_COMPILED_ARTIFACT_BYTES, parse_frequency_word_list,
};

/// Unique words in UTF-8 byte order, each with an optional frequency.
struct SortedWords {
    words: Vec<Box<str>>,
    frequencies: Vec<Option<u64>>,
}

impl SortedWords {
    /// Sorts words. Repeated words keep their highest frequency.
    fn new<S: AsRef<str>>(
        input: impl IntoIterator<Item = (S, Option<u64>)>,
    ) -> Result<Self, CompileError> {
        let mut entries = Vec::<(Box<str>, Option<u64>)>::new();
        for (index, (word, frequency)) in input.into_iter().enumerate() {
            let word = word.as_ref();
            if word.is_empty() {
                return Err(CompileError::EmptyWord {
                    position: index + 1,
                });
            }
            entries.push((Box::from(word), frequency));
        }
        entries.sort_unstable();
        entries.dedup_by(|later, kept| {
            let is_repeated = later.0 == kept.0;
            if is_repeated {
                kept.1 = kept.1.max(later.1);
            }
            is_repeated
        });
        let (words, frequencies) = entries.into_iter().unzip();
        Ok(Self { words, frequencies })
    }
}

/// Compiles exact non-empty UTF-8 words into format version 2.
///
/// Entries are sorted by UTF-8 byte order and deduplicated, so input order and
/// duplicate entries never affect the resulting bytes.
///
/// # Errors
///
/// Returns [`CompileError::EmptyWord`] for empty input entries or
/// [`CompileError::DictionaryTooLarge`] if the output would have more than
/// [`MAX_COMPILED_ARTIFACT_BYTES`].
pub fn compile_words<I, S>(words: I) -> Result<Vec<u8>, CompileError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    compile(&SortedWords::new(
        words.into_iter().map(|word| (word, None)),
    )?)
}

/// Compiles a tab-separated `word<TAB>unsigned-frequency` list.
///
/// Empty lines and `#` comments are ignored. Repeated words retain their
/// highest frequency, making the result independent of input order. Frequency
/// influences suggestions only; exact dictionary recognition is unchanged.
///
/// # Errors
///
/// Returns [`FrequencyListError`] when a data line is malformed or the
/// output would have more than [`MAX_COMPILED_ARTIFACT_BYTES`].
pub fn compile_frequency_word_list(text: &str) -> Result<Vec<u8>, FrequencyListError> {
    let entries = parse_frequency_word_list(text)?;
    let entries = entries
        .into_iter()
        .map(|(word, frequency)| (word, Some(frequency)));
    SortedWords::new(entries)
        .and_then(|words| compile(&words))
        .map_err(FrequencyListError::Compile)
}

fn compile(sorted: &SortedWords) -> Result<Vec<u8>, CompileError> {
    write(sorted).ok_or(CompileError::DictionaryTooLarge)
}

/// Writes words in `FLEXDIC` version 2, or returns nothing if there are too many.
fn write(sorted: &SortedWords) -> Option<Vec<u8>> {
    let SortedWords { words, frequencies } = sorted;
    let index_len = words.len().checked_mul(INDEX_ENTRY_SIZE)?;
    let data_len = words
        .iter()
        .try_fold(0_usize, |total, word| total.checked_add(word.len()))?;
    let index_offset = HEADER_SIZE;
    let data_offset = align_to_eight(index_offset.checked_add(index_len)?)?;
    let data_end = data_offset.checked_add(data_len)?;
    let has_frequencies = frequencies.iter().any(Option::is_some);
    let (frequency_offset, file_len) = if has_frequencies {
        let offset = align_to_eight(data_end)?;
        let length = words.len().checked_mul(FREQUENCY_SIZE)?;
        (offset, offset.checked_add(length)?)
    } else {
        (data_end, data_end)
    };
    // Nobody could load a larger file.
    if file_len > MAX_COMPILED_ARTIFACT_BYTES {
        return None;
    }

    let mut bytes = vec![0_u8; file_len];
    bytes[..MAGIC.len()].copy_from_slice(&MAGIC);
    put_u16(&mut bytes, VERSION_OFFSET, FORMAT_VERSION);
    put_u16(&mut bytes, HEADER_SIZE_OFFSET, HEADER_SIZE_U16);
    let features = if has_frequencies {
        FEATURE_FREQUENCIES
    } else {
        0
    };
    put_u32(&mut bytes, FLAGS_OFFSET, features);
    for (field, value) in [
        (WORD_COUNT_OFFSET, words.len()),
        (INDEX_OFFSET, index_offset),
        (DATA_OFFSET, data_offset),
        (DATA_LEN_OFFSET, data_len),
        (FILE_LEN_OFFSET, file_len),
    ] {
        put_u64(&mut bytes, field, u64::try_from(value).ok()?);
    }

    let mut start = 0;
    for (entry, word) in words.iter().enumerate() {
        let position = u32::try_from(start).ok()?;
        put_u32(
            &mut bytes,
            index_offset + entry * INDEX_ENTRY_SIZE,
            position,
        );
        let end = start + word.len();
        bytes[data_offset + start..data_offset + end].copy_from_slice(word.as_bytes());
        start = end;
    }
    if has_frequencies {
        for (entry, frequency) in frequencies.iter().enumerate() {
            let position = frequency_offset + entry * FREQUENCY_SIZE;
            put_u64(&mut bytes, position, frequency.unwrap_or(0));
        }
    }

    let checksum = checksum(&bytes);
    put_u64(&mut bytes, CHECKSUM_OFFSET, checksum);
    Some(bytes)
}
