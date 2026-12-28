//! The files from which some dictionaries were generated.
//!
//! The GPL asks everybody who passes on a generated file to offer its source as well. The
//! download server therefore has these archives next to the dictionaries. The projects can
//! remove them at any time.

use crate::DictionarySource;

/// The word list is from version 0.7.94. The affix file is from version 0.7.92, but the one
/// from 0.7.94 only has another version number.
pub(crate) const KO_KR: &[DictionarySource] = &[DictionarySource {
    locale: "ko_KR",
    file_name: "hunspell-dict-ko-0.7.94.tar.gz",
    origin: "https://github.com/spellcheck-ko/hunspell-dict-ko/archive/refs/tags/0.7.94.tar.gz",
    sha256: "8c80596ad51084485d3377138618d84133305f8b14dd8add03e7cd51a4974c7f",
    bytes: 16_032_340,
}];
