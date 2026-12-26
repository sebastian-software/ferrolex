use std::panic::{AssertUnwindSafe, catch_unwind};

use ferrolex_core::{CandidateSource, Dictionary};
use ferrolex_suggest::{SuggestOptions, Suggester};
use proptest::prelude::*;

use crate::format::{
    CHECKSUM_END, CHECKSUM_OFFSET, DATA_LEN_OFFSET, DATA_OFFSET, FILE_LEN_OFFSET, FORMAT_VERSION,
    HEADER_SIZE, INDEX_ENTRY_SIZE, INDEX_OFFSET, checksum, put_u32, put_u64, read_u32,
};
use crate::{
    CompileError, CompiledDictionary, FrequencyListError, LoadError, MAX_COMPILED_ARTIFACT_BYTES,
    ValidationError, compile_frequency_word_list, compile_words, inspect_compiled_artifact,
    is_frequency_word_list, parse_frequency_word_list,
};

proptest! {
    #[test]
    fn compilation_is_deterministic_for_generated_word_sets(words in proptest::collection::vec("[a-z]{1,12}", 1..32)) {
        let forward = compile_words(words.iter().map(String::as_str)).expect("generated words are valid");
        let reverse = compile_words(words.iter().rev().map(String::as_str)).expect("generated words are valid");
        prop_assert_eq!(&forward, &reverse);
        let dictionary = CompiledDictionary::load(forward).expect("generated artifact loads");
        prop_assert!(dictionary.validate().is_ok());
        for word in words { prop_assert!(dictionary.contains(&word)); }
    }
}

#[test]
fn compilation_is_byte_identical_across_input_order_and_duplicates() {
    let first = compile_words(["zebra", "東京", "apple", "zebra"]).expect("valid words compile");
    let second = compile_words(["東京", "apple", "zebra"]).expect("valid words compile");

    assert_eq!(first, second);
}

#[test]
fn frequency_word_lists_round_trip_and_rank_equally_close_candidates() {
    let bytes = compile_frequency_word_list("cat\t1\ncut\t9\n").expect("frequency list compiles");
    let metadata = inspect_compiled_artifact(&bytes).expect("artifact metadata is valid");
    let dictionary = CompiledDictionary::load(bytes).expect("artifact loads");

    assert_eq!(metadata.feature_bits(), 1);
    assert_eq!(dictionary.frequency("cat"), Some(1));
    assert_eq!(dictionary.frequency("cut"), Some(9));
    assert_eq!(
        Suggester::new(&dictionary, SuggestOptions::default())
            .suggest("cot")
            .words,
        ["cut", "cat"]
    );
}

#[test]
fn repeated_words_keep_their_highest_frequency() {
    let bytes =
        compile_frequency_word_list("cat\t3\ncat\t9\ncat\t1\n").expect("frequency list compiles");
    let dictionary = CompiledDictionary::load(bytes).expect("artifact loads");

    assert_eq!(dictionary.len(), 1);
    assert_eq!(dictionary.frequency("cat"), Some(9));
}

#[test]
fn frequency_word_lists_reject_malformed_rows() {
    assert_eq!(
        compile_frequency_word_list("word 1\n"),
        Err(FrequencyListError::InvalidEntry { line: 1 })
    );
    assert_eq!(
        compile_frequency_word_list("word\tfrequent\n"),
        Err(FrequencyListError::InvalidFrequency { line: 1 })
    );
}

#[test]
fn frequency_detection_ignores_comments_and_requires_complete_data_rows() {
    assert!(is_frequency_word_list("# note\t5\ncat\t1\n"));
    assert_eq!(
        parse_frequency_word_list("# note\t5\ncat\t1\n").expect("comments are ignored"),
        [("cat", 1)]
    );
    assert!(!is_frequency_word_list("# note\t5\ncat\n"));
    assert!(!is_frequency_word_list("cat\t\n"));
}

#[test]
fn inspection_exposes_exact_artifact_metadata_without_loading_words() {
    let bytes = compile_words(["zebra", "ant"]).expect("the words compile");

    let metadata = inspect_compiled_artifact(&bytes).expect("the header is valid");

    assert_eq!(metadata.format_version(), FORMAT_VERSION);
    assert_eq!(metadata.feature_bits(), 0);
    assert_eq!(metadata.word_count(), 2);
}

#[test]
fn compiled_dictionary_uses_allocation_free_exact_utf8_lookup() {
    let bytes = compile_words(["Straße", "東京", "🦀"]).expect("valid words compile");
    let dictionary = CompiledDictionary::load(bytes).expect("output loads");

    assert!(dictionary.contains("Straße"));
    assert!(dictionary.contains("東京"));
    assert!(dictionary.contains("🦀"));
    assert!(!dictionary.contains("Strasse"));
    assert!(!dictionary.contains("straße"));
    assert_eq!(dictionary.len(), 3);
    dictionary
        .validate()
        .expect("compiler output is structurally valid");
}

#[test]
fn similar_words_are_candidates_with_their_frequency() {
    let dictionary = CompiledDictionary::load(
        compile_frequency_word_list("zebra\t1\n東京\t2\napple\t3\napply\t0\n")
            .expect("valid words compile"),
    )
    .expect("artifact loads");
    let mut candidates = Vec::new();
    dictionary.visit_candidates("aple", 1, &mut |candidate| {
        candidates.push((candidate.word.to_owned(), candidate.frequency));
    });

    // The index does not calculate the exact distance.
    assert_eq!(
        candidates,
        [("apple".to_owned(), Some(3)), ("apply".to_owned(), None)]
    );
}

#[test]
fn compiler_rejects_empty_words() {
    assert_eq!(
        compile_words(["word", "", "later"]),
        Err(CompileError::EmptyWord { position: 2 })
    );
}

#[test]
fn compiler_rejects_words_that_the_loader_would_not_accept() {
    let word = "a".repeat(MAX_COMPILED_ARTIFACT_BYTES - HEADER_SIZE);
    assert_eq!(compile_words([word]), Err(CompileError::DictionaryTooLarge));
}

#[test]
fn loader_rejects_payload_corruption_by_checksum() {
    let mut bytes = compile_words(["word"]).expect("valid words compile");
    let data_offset = usize::try_from(read_header_u64(&bytes, DATA_OFFSET)).expect("test platform");
    bytes[data_offset] ^= 1;

    assert!(matches!(
        CompiledDictionary::load(bytes),
        Err(LoadError::ChecksumMismatch { .. })
    ));
}

#[test]
fn loader_rejects_truncated_files() {
    let mut bytes = compile_words(["word"]).expect("valid words compile");
    bytes.pop();

    assert!(matches!(
        CompiledDictionary::load(bytes),
        Err(LoadError::FileLengthMismatch { .. })
    ));
}

#[test]
fn validation_reports_invalid_utf8_after_fast_loading() {
    let mut bytes = compile_words(["word"]).expect("valid words compile");
    let data_offset = usize::try_from(read_header_u64(&bytes, DATA_OFFSET)).expect("test platform");
    bytes[data_offset] = 0xff;
    refresh_checksum(&mut bytes);
    let dictionary = CompiledDictionary::load(bytes).expect("header and checksum remain valid");

    assert_eq!(
        dictionary.validate(),
        Err(ValidationError::InvalidUtf8 { entry: 0 })
    );
    assert!(!dictionary.contains("word"));
}

#[test]
fn validation_reports_unsorted_index_entries() {
    let mut bytes = compile_words(["alpha", "bravo"]).expect("valid words compile");
    let data_offset = usize::try_from(read_header_u64(&bytes, DATA_OFFSET)).expect("test platform");
    let first = bytes[data_offset..data_offset + 5].to_vec();
    let second = bytes[data_offset + 5..data_offset + 10].to_vec();
    bytes[data_offset..data_offset + 5].copy_from_slice(&second);
    bytes[data_offset + 5..data_offset + 10].copy_from_slice(&first);
    refresh_checksum(&mut bytes);
    let dictionary =
        CompiledDictionary::load(bytes).expect("fast loading permits deferred validation");

    assert_eq!(
        dictionary.validate(),
        Err(ValidationError::UnsortedWords { entry: 1 })
    );
}

#[test]
fn validation_reports_bytes_without_a_meaning() {
    let validate = |mut bytes: Vec<u8>| {
        let file_len = u64::try_from(bytes.len()).expect("test platform");
        put_u64(&mut bytes, FILE_LEN_OFFSET, file_len);
        refresh_checksum(&mut bytes);
        CompiledDictionary::load(bytes)
            .expect("fast loading does not look at every byte")
            .validate()
    };
    let insert_zeros = |bytes: &mut Vec<u8>, position: usize| {
        bytes.splice(position..position, [0; 8]);
    };
    let unexpected = |offset| Err(ValidationError::UnexpectedBytes { offset });
    // The index is at offset 64, its padding at 68, and the word at 72.
    let compiled = compile_words(["word"]).expect("valid words compile");
    assert_eq!(validate(compiled.clone()), Ok(()));

    let mut bytes = compiled.clone();
    put_u32(&mut bytes, 64, 1);
    assert_eq!(validate(bytes), unexpected(72));

    let mut bytes = compiled.clone();
    bytes[70] = 1;
    assert_eq!(validate(bytes), unexpected(68));

    let mut bytes = compiled.clone();
    insert_zeros(&mut bytes, 72);
    put_u64(&mut bytes, DATA_OFFSET, 80);
    assert_eq!(validate(bytes), unexpected(68));

    let mut bytes = compiled;
    insert_zeros(&mut bytes, 64);
    put_u64(&mut bytes, INDEX_OFFSET, 72);
    put_u64(&mut bytes, DATA_OFFSET, 80);
    assert_eq!(validate(bytes), unexpected(64));

    let mut bytes = compile_words::<[&str; 0], _>([]).expect("an empty list compiles");
    assert_eq!(validate(bytes.clone()), Ok(()));
    insert_zeros(&mut bytes, 64);
    put_u64(&mut bytes, DATA_LEN_OFFSET, 8);
    assert_eq!(validate(bytes), unexpected(64));

    let mut bytes = compile_frequency_word_list("word\t7").expect("valid words compile");
    assert_eq!(validate(bytes.clone()), Ok(()));
    bytes[76] = 1;
    assert_eq!(validate(bytes), unexpected(76));
}

#[test]
fn checksum_range_hashing_matches_the_bytewise_format_definition() {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    for length in [0_usize, 15, 16, 20, 24, 25, 64] {
        let bytes: Vec<u8> = (0..length)
            .map(|index| u8::try_from(index).expect("test byte fits"))
            .collect();
        let reference = bytes
            .iter()
            .enumerate()
            .fold(OFFSET_BASIS, |hash, (index, byte)| {
                let byte = if (CHECKSUM_OFFSET..CHECKSUM_END).contains(&index) {
                    0
                } else {
                    *byte
                };
                (hash ^ u64::from(byte)).wrapping_mul(PRIME)
            });

        assert_eq!(checksum(&bytes), reference, "length {length}");
    }
}

#[test]
fn sections_are_eight_byte_aligned_and_header_is_little_endian() {
    let bytes = compile_words(["abc"]).expect("valid words compile");
    let index_offset = read_header_u64(&bytes, INDEX_OFFSET);
    let data_offset = read_header_u64(&bytes, DATA_OFFSET);

    assert_eq!(index_offset % 8, 0);
    assert_eq!(data_offset % 8, 0);
    assert_eq!(&bytes[8..10], &[2, 0]);
}

#[test]
fn compact_index_uses_one_u32_start_offset_per_word() {
    let bytes = compile_words(["alpha", "beta", "gamma"]).expect("valid words compile");
    let index_offset =
        usize::try_from(read_header_u64(&bytes, INDEX_OFFSET)).expect("test platform");
    let data_offset = usize::try_from(read_header_u64(&bytes, DATA_OFFSET)).expect("test platform");

    assert_eq!(data_offset - index_offset, 16);
    assert_eq!(read_u32(&bytes, index_offset), Some(0));
    assert_eq!(read_u32(&bytes, index_offset + INDEX_ENTRY_SIZE), Some(5));
    assert_eq!(
        read_u32(&bytes, index_offset + 2 * INDEX_ENTRY_SIZE),
        Some(9)
    );
    assert!(
        bytes[index_offset + 3 * INDEX_ENTRY_SIZE..data_offset]
            .iter()
            .all(|byte| *byte == 0)
    );
}

#[test]
fn deterministic_adversarial_loader_corpus_never_panics() {
    let template =
        compile_words(["alpha", "東京", "🦀"]).expect("valid words compile into a test template");

    for length in 0..=template.len() {
        assert_loader_handles(&template[..length], format_args!("truncation at {length}"));
    }
    for offset in 0..template.len() {
        let mut mutated = template.clone();
        mutated[offset] ^= 0xa5;
        refresh_checksum(&mut mutated);
        assert_loader_handles(&mutated, format_args!("single-byte mutation at {offset}"));
    }

    let mut state = 0x6d0f_27bd_4c51_aa93_u64;
    for case in 0..512 {
        let length = usize::try_from(next_random(&mut state) % 513)
            .expect("small deterministic corpus length fits usize");
        let mut bytes = vec![0_u8; length];
        for byte in &mut bytes {
            *byte = next_random(&mut state).to_le_bytes()[0];
        }
        assert_loader_handles(&bytes, format_args!("seeded byte case {case}"));
    }
}

fn assert_loader_handles(bytes: &[u8], label: std::fmt::Arguments<'_>) {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        if let Ok(dictionary) = CompiledDictionary::load(bytes.to_vec()) {
            let _ = dictionary.validate();
            for query in ["", "alpha", "東京", "🦀", "not-present"] {
                let _ = dictionary.contains(query);
            }
        }
    }));
    assert!(outcome.is_ok(), "compiled loader panicked for {label}");
}

fn next_random(state: &mut u64) -> u64 {
    *state ^= *state << 7;
    *state ^= *state >> 9;
    *state ^= *state << 8;
    *state
}

fn read_header_u64(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(
        bytes[offset..offset + 8]
            .try_into()
            .expect("header field exists"),
    )
}

fn refresh_checksum(bytes: &mut [u8]) {
    let calculated_checksum = checksum(bytes);
    put_u64(bytes, CHECKSUM_OFFSET, calculated_checksum);
}
