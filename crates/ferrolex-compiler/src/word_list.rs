//! Word lists with frequencies as text.

use crate::FrequencyListError;

/// Parses a tab-separated `word<TAB>unsigned-frequency` list.
///
/// Empty lines and `#` comments are ignored. The returned word slices borrow
/// from `text`, which lets callers that only need exact recognition reuse the
/// same format without compiling an artifact first.
///
/// # Errors
///
/// Returns [`FrequencyListError`] when a data line does not have the documented
/// tab-separated shape or contains a non-numeric frequency.
pub fn parse_frequency_word_list(text: &str) -> Result<Vec<(&str, u64)>, FrequencyListError> {
    let mut entries = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = if index == 0 {
            line.strip_prefix('\u{feff}').unwrap_or(line)
        } else {
            line
        }
        .trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((word, frequency)) = line.split_once('\t') else {
            return Err(FrequencyListError::InvalidEntry { line: index + 1 });
        };
        if word.is_empty() || frequency.is_empty() || frequency.contains('\t') {
            return Err(FrequencyListError::InvalidEntry { line: index + 1 });
        }
        let frequency = frequency
            .parse::<u64>()
            .map_err(|_| FrequencyListError::InvalidFrequency { line: index + 1 })?;
        entries.push((word, frequency));
    }
    Ok(entries)
}

/// Returns whether `text` is a complete frequency-annotated word list.
///
/// Automatic CLI format detection is intentionally conservative: a file is a
/// frequency list only when every data line has the documented syntax and at
/// least one data row exists. This keeps comments containing tabs and plain
/// words with trailing tabs in the plain-word-list format.
#[must_use]
pub fn is_frequency_word_list(text: &str) -> bool {
    matches!(parse_frequency_word_list(text), Ok(entries) if !entries.is_empty())
}
