//! The files from which some dictionaries were generated.
//!
//! The GPL asks everybody who passes on a generated file to offer its source as well. The
//! download server therefore has these archives next to the dictionaries. The projects can
//! remove them at any time.

use crate::DictionarySource;

pub(crate) const EN_US: &[DictionarySource] = &[DictionarySource {
    locale: "en_US",
    file_name: "scowl-2020.12.07.tar.gz",
    origin: "https://downloads.sourceforge.net/project/wordlist/SCOWL/2020.12.07/scowl-2020.12.07.tar.gz",
    sha256: "5587667caa20c4891390c2d42dbb4d5c4c3f41bee77af1457ece3ba23fb859cc",
    bytes: 2_569_810,
}];

/// The basic dictionary, and the words that "frami" adds to it.
pub(crate) const DE_DE: &[DictionarySource] = &[
    DictionarySource {
        locale: "de_DE",
        file_name: "igerman98-20161207.tar.bz2",
        origin: "https://www.j3e.de/ispell/igerman98/dict/igerman98-20161207.tar.bz2",
        sha256: "17296f03c5fea62d76ecc530ebe80f6adc430278f58d472dc1842d71612960a8",
        bytes: 470_207,
    },
    DictionarySource {
        locale: "de_DE",
        file_name: "frami-20170108.tar.bz2",
        origin: "https://www.j3e.de/ispell/igerman98/dict/contrib/frami-20170108.tar.bz2",
        sha256: "3efd84ea2cc684bf9ff443c32db2677e3309b707726068443006c36440383501",
        bytes: 610_142,
    },
];

/// The word list is from version 0.7.94. The affix file is from version 0.7.92, but the one
/// from 0.7.94 only has another version number.
pub(crate) const KO_KR: &[DictionarySource] = &[DictionarySource {
    locale: "ko_KR",
    file_name: "hunspell-dict-ko-0.7.94.tar.gz",
    origin: "https://github.com/spellcheck-ko/hunspell-dict-ko/archive/refs/tags/0.7.94.tar.gz",
    sha256: "8c80596ad51084485d3377138618d84133305f8b14dd8add03e7cd51a4974c7f",
    bytes: 16_032_340,
}];
