#![no_main]

use ferrolex_compiler::{compile_words, inspect_compiled_artifact, CompiledDictionary};
use libfuzzer_sys::fuzz_target;

const VERSION_AND_HEADER_SIZE: [u8; 4] = [2, 0, 64, 0];

/// Repairs the fields without which every file is refused at once, so that the fuzzer
/// reaches the code behind them.
fn repair_header(bytes: &mut [u8]) {
    let length = bytes.len() as u64;
    let Some(header) = bytes.get_mut(..64) else {
        return;
    };
    header[..8].copy_from_slice(b"FLEXDIC\0");
    header[8..12].copy_from_slice(&VERSION_AND_HEADER_SIZE);
    // Only the lowest feature bit has a meaning.
    header[12] &= 1;
    header[13..16].fill(0);
    header[16..24].fill(0);
    header[56..64].copy_from_slice(&length.to_le_bytes());
    // FNV-1a with an empty checksum field.
    let checksum = bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash: u64, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    bytes[16..24].copy_from_slice(&checksum.to_le_bytes());
}

fn load(bytes: Vec<u8>) {
    let is_inspected = inspect_compiled_artifact(&bytes).is_ok();
    let Ok(dictionary) = CompiledDictionary::load(bytes) else {
        return;
    };
    assert!(is_inspected);
    // Loading does not look at the words, so these must work with malformed ones.
    let _ = dictionary.contains("fuzz-query");
    let _ = dictionary.frequency("fuzz-query");
    let words: Vec<&str> = dictionary.words().collect();
    if dictionary.validate().is_err() {
        return;
    }
    assert_eq!(words.len(), dictionary.len());
    assert!(words.iter().all(|word| dictionary.contains(word)));
    let has_frequencies = dictionary.as_bytes()[12] != 0;
    if !has_frequencies {
        // There is only one valid file for a list of words.
        let compiled = compile_words(&words).expect("the words come from a valid file");
        assert_eq!(compiled, dictionary.as_bytes());
    }
}

fuzz_target!(|data: &[u8]| {
    load(data.to_vec());
    let mut repaired = data.to_vec();
    repair_header(&mut repaired);
    load(repaired);
});
