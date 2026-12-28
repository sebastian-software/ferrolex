//! Reviewed dictionaries from ferrolex-words and `LibreOffice`.

use crate::{archives, sources};

/// Immutable `LibreOffice` revision used by the built-in source catalog.
pub const LIBREOFFICE_REVISION: &str = "f2ff99058268502bdcf4cad25c1ca2935ad8aa7d";

/// Release used for dictionaries from ferrolex-words.
pub const WORDS_RELEASE: &str = "v0.1.0";

const LIBREOFFICE_RAW_BASE: &str = "https://raw.githubusercontent.com/LibreOffice/dictionaries";
const DOWNLOAD_BASE: &str = "https://assets.ferrolex.dev/dictionaries";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Origin {
    LibreOffice { notice: &'static str },
    FerrolexWords,
}

/// A reviewed dictionary in the built-in catalog.
///
/// It describes the files at the pinned revision, but does not contain them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CatalogDictionary {
    locale: &'static str,
    aff_path: &'static str,
    dic_path: &'static str,
    origin: Origin,
    license_spdx_expression: &'static str,
    requires_tolerant_import: bool,
    pub(crate) aff_sha256: &'static str,
    pub(crate) dic_sha256: &'static str,
    archive: DictionaryArchive,
    sources: &'static [DictionarySource],
}

/// A ZIP archive with one dictionary, its notices, and its license texts.
///
/// The archives are offered by ferrolex itself. Their affix and word files are the
/// same bytes as in the pinned upstream release. An address never changes its content:
/// another archive has another address.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DictionaryArchive {
    pub(crate) locale: &'static str,
    pub(crate) sha256: &'static str,
    pub(crate) bytes: u64,
}

impl DictionaryArchive {
    /// HTTPS address of the archive.
    #[must_use]
    pub fn url(self) -> String {
        download_url(self.locale, self.sha256, &format!("{}.zip", self.locale))
    }

    /// SHA-256 digest of the archive in lowercase hexadecimal.
    #[must_use]
    pub const fn sha256(self) -> &'static str {
        self.sha256
    }

    /// Size of the archive in bytes.
    #[must_use]
    pub const fn bytes(self) -> u64 {
        self.bytes
    }
}

/// An archive with the files from which a dictionary was generated.
///
/// Its license asks everybody who passes the dictionary on to offer these files too. The
/// archive has the same bytes as the one of the project that maintains the dictionary, and
/// its address never changes its content.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DictionarySource {
    pub(crate) locale: &'static str,
    pub(crate) file_name: &'static str,
    pub(crate) origin: &'static str,
    pub(crate) sha256: &'static str,
    pub(crate) bytes: u64,
}

impl DictionarySource {
    /// Name of the archive.
    #[must_use]
    pub const fn file_name(self) -> &'static str {
        self.file_name
    }

    /// HTTPS address of the archive on the server of ferrolex.
    #[must_use]
    pub fn url(self) -> String {
        download_url(self.locale, self.sha256, self.file_name)
    }

    /// HTTPS address at the project that maintains the dictionary.
    #[must_use]
    pub const fn origin(self) -> &'static str {
        self.origin
    }

    /// SHA-256 digest of the archive in lowercase hexadecimal.
    #[must_use]
    pub const fn sha256(self) -> &'static str {
        self.sha256
    }

    /// Size of the archive in bytes.
    #[must_use]
    pub const fn bytes(self) -> u64 {
        self.bytes
    }
}

impl CatalogDictionary {
    /// Locale identifier, such as `de_DE`.
    #[must_use]
    pub const fn locale(self) -> &'static str {
        self.locale
    }

    /// Pinned repository revision.
    #[must_use]
    pub const fn revision(self) -> &'static str {
        if self.is_ferrolex_words() {
            WORDS_RELEASE
        } else {
            LIBREOFFICE_REVISION
        }
    }

    /// Whether this dictionary comes from a flat ferrolex-words release ZIP.
    #[must_use]
    pub const fn is_ferrolex_words(self) -> bool {
        matches!(self.origin, Origin::FerrolexWords)
    }

    /// The original release archive for dictionaries distributed as a single ZIP.
    #[must_use]
    pub fn upstream_archive_url(self) -> Option<String> {
        self.is_ferrolex_words().then(|| {
            format!(
                "https://github.com/sebastian-software/ferrolex-words/releases/download/{WORDS_RELEASE}/{}.zip",
                self.locale
            )
        })
    }

    /// Reviewed SPDX license identifier or expression for this source pair.
    #[must_use]
    pub const fn license_spdx_expression(self) -> &'static str {
        self.license_spdx_expression
    }

    /// Whether the files are slightly malformed, so that they only load with
    /// tolerant import options.
    #[must_use]
    pub const fn requires_tolerant_import(self) -> bool {
        self.requires_tolerant_import
    }

    /// Name of the affix file.
    #[must_use]
    pub fn aff_file_name(self) -> &'static str {
        file_name(self.aff_path)
    }

    /// Name of the dictionary file.
    #[must_use]
    pub fn dic_file_name(self) -> &'static str {
        file_name(self.dic_path)
    }

    /// SHA-256 digest of the affix file in lowercase hexadecimal.
    #[must_use]
    pub const fn aff_sha256(self) -> &'static str {
        self.aff_sha256
    }

    /// SHA-256 digest of the dictionary file in lowercase hexadecimal.
    #[must_use]
    pub const fn dic_sha256(self) -> &'static str {
        self.dic_sha256
    }

    /// Direct affix URL, if upstream publishes separate files.
    #[must_use]
    pub fn aff_url(self) -> Option<String> {
        (!self.is_ferrolex_words()).then(|| raw_url(self.aff_path))
    }

    /// Direct dictionary URL, if upstream publishes separate files.
    #[must_use]
    pub fn dic_url(self) -> Option<String> {
        (!self.is_ferrolex_words()).then(|| raw_url(self.dic_path))
    }

    /// Upstream notice or release containing the license notice.
    #[must_use]
    pub fn license_notice_url(self) -> String {
        match self.origin {
            Origin::LibreOffice { notice } => raw_url(notice),
            Origin::FerrolexWords => format!(
                "https://github.com/sebastian-software/ferrolex-words/tree/{WORDS_RELEASE}/languages/{}",
                self.locale
            ),
        }
    }

    /// The archive with which ferrolex offers this dictionary for download.
    #[must_use]
    pub const fn archive(self) -> DictionaryArchive {
        self.archive
    }

    /// The archives with the files from which this dictionary was generated.
    ///
    /// Empty if no such files are known. Most dictionaries are edited directly, or their
    /// license does not ask for them.
    #[must_use]
    pub const fn sources(self) -> &'static [DictionarySource] {
        self.sources
    }
}

/// All reviewed dictionaries available for installation.
///
/// Their files are pinned to [`LIBREOFFICE_REVISION`] or [`WORDS_RELEASE`]. Chinese and Japanese are not included, because finding the words
/// in texts without spaces is a separate capability.
pub const CATALOG: &[CatalogDictionary] = &[
    CatalogDictionary {
        locale: "en_GB",
        aff_path: "en_GB.aff",
        dic_path: "en_GB.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "LGPL-3.0-or-later AND LGPL-2.1-only",
        requires_tolerant_import: false,
        aff_sha256: "6cc599d03da765c2bdb285759b9da79348a8d724a57a4387b8fc455b7aa95e36",
        dic_sha256: "2361f9ae96033633ea2623548ac6f3ad9b23db085e09f94b067b71f0c72bd2af",
        archive: DictionaryArchive {
            locale: "en_GB",
            sha256: "32133f569a0134679ee7faf0b2a08c796aa80353b6373cec6b0cb69abde71495",
            bytes: 1_460_544,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "de_CH",
        aff_path: "de_CH.aff",
        dic_path: "de_CH.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "GPL-2.0-only OR GPL-3.0-only",
        requires_tolerant_import: false,
        aff_sha256: "806049c813b18ce53139c284952cebea16cda59a0f55b64c9e5046ebcd20015b",
        dic_sha256: "2500341fa12ee0b3d9f66f5eab6b751158c5c60593af37a9979546086d01f840",
        archive: DictionaryArchive {
            locale: "de_CH",
            sha256: "63eb31ff0db7f4fa3518f2fb753c0131937357636980e9ed1280a7659f89bf0e",
            bytes: 5_753_117,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "de_AT",
        aff_path: "de_AT.aff",
        dic_path: "de_AT.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "GPL-2.0-only OR GPL-3.0-only",
        requires_tolerant_import: false,
        aff_sha256: "ae2f7656fa5f9965949852ab9e6c1959f8083b6475698cf45005f1adfcc605e4",
        dic_sha256: "7ef220b86f4ab63a13ee30ce127f44d079ee3e0498c295d48101d9453544e251",
        archive: DictionaryArchive {
            locale: "de_AT",
            sha256: "81ed2870845094355822a5bff02cc02d2dec4cf98245acbfdcf020f3964c17c0",
            bytes: 5_751_992,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "en_US",
        aff_path: "en_US.aff",
        dic_path: "en_US.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "LicenseRef-SCOWL",
        requires_tolerant_import: false,
        aff_sha256: "e40fb7b3177337871a0e9a92f4e6cd93218052b5d764f031d002a02ee66c9e9c",
        dic_sha256: "a1341c141df7612fe299645c4473b72920825f2faef88afd54ea1ae2369e8f13",
        archive: DictionaryArchive {
            locale: "en_US",
            sha256: "dffa42522930e36b89a4648d54f8fcf5c316538df9dd094f15193c0eca70068c",
            bytes: 568_291,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "de_DE",
        aff_path: "de_DE.aff",
        dic_path: "de_DE.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "GPL-2.0-only OR GPL-3.0-only",
        requires_tolerant_import: false,
        aff_sha256: "0c2143c3d7998a37420fe5d7813e8d5f2779270ccac0907cdbbf34b9fc442ecc",
        dic_sha256: "b682c84e53dad106c95228425f0fdd3c8cc07ca72144ffd258746a984c1be699",
        archive: DictionaryArchive {
            locale: "de_DE",
            sha256: "cf2e28b12653131699e3d3573685db32399faa5132f4d9ecf8247567073c4f23",
            bytes: 5_704_645,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "hu_HU",
        aff_path: "hu_HU/hu_HU.aff",
        dic_path: "hu_HU/hu_HU.dic",
        origin: Origin::LibreOffice {
            notice: "hu_HU/README_hu_HU.txt",
        },
        license_spdx_expression: "MPL-2.0 OR LGPL-3.0-or-later",
        requires_tolerant_import: false,
        aff_sha256: "f3a2748dd535cfde2142ab17d0f7f8e4787b03fb25a60829c69ac8d493db4802",
        dic_sha256: "97293d670ad4a3b8e7eebef7e25c6e8e939b914c64b6b4672b2bf416b768f990",
        archive: archives::HU_HU,
        sources: &[],
    },
    CatalogDictionary {
        locale: "es_ES",
        aff_path: "es_ES.aff",
        dic_path: "es_ES.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "GPL-3.0-or-later OR LGPL-3.0-or-later OR MPL-1.1+",
        requires_tolerant_import: false,
        aff_sha256: "0cc6ea865ad3450c2b56c585e79e514f79bfaaf20ebd1b98b163837002884d22",
        dic_sha256: "7012ab286e537f804b653de239a78cfa1db84e994b35f93986bbffeb98558a17",
        archive: DictionaryArchive {
            locale: "es_ES",
            sha256: "2f91b75a511ccd6c1e05f91cbb2d48a198ceeff6157166b18ae9fd6d59ce1f83",
            bytes: 1_043_848,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "fr_FR",
        aff_path: "fr_FR.aff",
        dic_path: "fr_FR.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "MPL-2.0",
        requires_tolerant_import: false,
        aff_sha256: "44307c9e7ebc5f5426c9099a286cfea08806a4e6ef8ea81eff09b233cacea99f",
        dic_sha256: "9617dbc0b373ba20cb83b5becfceed32d88bc612414845c0bb2a7b3775e90f6f",
        archive: DictionaryArchive {
            locale: "fr_FR",
            sha256: "9e02b3df7a3050fb0059ebeb7bbb37a16fe3f55df4ddea3a1b1599ff0dcc9b54",
            bytes: 1_506_755,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "it_IT",
        aff_path: "it_IT.aff",
        dic_path: "it_IT.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "GPL-3.0-only",
        requires_tolerant_import: false,
        aff_sha256: "7e4e9027784f6f0dcfc59ce1fef27fe1923c9030497381249e3fa9b3237ac80f",
        dic_sha256: "9a934dd7209d4407182965978202f9e1235cf49942f648587db2b339dbeb9901",
        archive: DictionaryArchive {
            locale: "it_IT",
            sha256: "957003f203e951c97c3ce9fc26ef9268038f8cc7771ade4fabcdd10982736b87",
            bytes: 1_530_136,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "pt_BR",
        aff_path: "pt_BR.aff",
        dic_path: "pt_BR.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "59262e3b84542ec9f94a37c06c610733585518155aecbef8fdd01982f46ceec7",
        dic_sha256: "44acfd8780664e52fd082e9e2059e9d21e158c6555f298b221f92cfa9f6cc71c",
        archive: DictionaryArchive {
            locale: "pt_BR",
            sha256: "4e663283d6ee6cf2fffe40b2c193499b48f690fead35a7d7c260fe33b31b5452",
            bytes: 770_627,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "pt_PT",
        aff_path: "pt_PT/pt_PT.aff",
        dic_path: "pt_PT/pt_PT.dic",
        origin: Origin::LibreOffice {
            notice: "pt_PT/LICENSES.txt",
        },
        license_spdx_expression: "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "975a209fcc892cb382fa5f34a28c391a39668661ce373ae071287809c5fcae24",
        dic_sha256: "e29ba2d7aa8a2ad43e9cb46ac6473064b661545c87002aea90e18899d98d3cc9",
        archive: archives::PT_PT,
        sources: &[],
    },
    CatalogDictionary {
        locale: "nl_NL",
        aff_path: "nl_NL.aff",
        dic_path: "nl_NL.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "BSD-3-Clause OR CC-BY-3.0",
        requires_tolerant_import: false,
        aff_sha256: "00d40a7b5fa03fd76a17dc021b03a998f7b1846c189c7eabefc0174cc0d92cdc",
        dic_sha256: "5965c58c776fd6122e52923f1da2935ce49a3316294b5e89a032e72a52f4b8e5",
        archive: DictionaryArchive {
            locale: "nl_NL",
            sha256: "7bb2d0cb8e38655192b8adc65919ef3c12e7e5c7868747fec9eea08f42a6705b",
            bytes: 2_730_325,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "pl_PL",
        aff_path: "pl_PL.aff",
        dic_path: "pl_PL.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "Apache-2.0 OR CC-BY-4.0 OR MPL-1.1 OR LGPL-2.1-only OR GPL-2.0-only",
        requires_tolerant_import: false,
        aff_sha256: "16850277fe0bcf87a434f98ec8c8c4ba31651478d720ce8661ab07fa1d49dd42",
        dic_sha256: "a7a918b5673800fbff3f3756680791ffb89111a78387066dc13b9df0a737276c",
        archive: DictionaryArchive {
            locale: "pl_PL",
            sha256: "b3ac001b468c246afc9d0cedf4c0e21b59bae742039a6fdb6cf89d75c2d86726",
            bytes: 6_100_157,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "ru_RU",
        aff_path: "ru_RU/ru_RU.aff",
        dic_path: "ru_RU/ru_RU.dic",
        origin: Origin::LibreOffice {
            notice: "ru_RU/README_ru_RU.txt",
        },
        license_spdx_expression: "BSD-3-Clause",
        requires_tolerant_import: false,
        aff_sha256: "38ce7d4af78e211e9bafe4bf7e3d6a2c420591136cb738ec6648f8fdf6524cd7",
        dic_sha256: "f6047416a0204adbecf3a451b874ec8a97ee37e2cbc714466ef04d8dbcc0d6fc",
        archive: archives::RU_RU,
        sources: &[],
    },
    CatalogDictionary {
        locale: "tr_TR",
        aff_path: "tr_TR/tr_TR.aff",
        dic_path: "tr_TR/tr_TR.dic",
        origin: Origin::LibreOffice {
            notice: "tr_TR/LICENSE",
        },
        license_spdx_expression: "MPL-2.0",
        requires_tolerant_import: false,
        aff_sha256: "a04a227b2ee45574000b876a1afa982e3436d49ebb97a7a796ddc5ec0cc8191b",
        dic_sha256: "48e5352c5770956b24f355265aef7649b25bcb4d933c0b254ea8b419c241f4bd",
        archive: archives::TR_TR,
        sources: &[],
    },
    CatalogDictionary {
        locale: "ar",
        aff_path: "ar/ar.aff",
        dic_path: "ar/ar.dic",
        origin: Origin::LibreOffice {
            notice: "ar/COPYING.txt",
        },
        license_spdx_expression: "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "cec30b8621001e49618feb05aec1984c5fcfbf7d2ec309901d5cbf66585217a3",
        dic_sha256: "2a3e5367f61c1583734db9d66734f5603e6be5c2d227cf5c5cd7e4ca586e34fe",
        archive: archives::AR,
        sources: &[],
    },
    CatalogDictionary {
        locale: "uk_UA",
        aff_path: "uk_UA/uk_UA.aff",
        dic_path: "uk_UA/uk_UA.dic",
        origin: Origin::LibreOffice {
            notice: "uk_UA/README_uk_UA.txt",
        },
        license_spdx_expression: "MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "2219dd15e9802adebc45722c60943b1472640260491af38dd3e43b07e75585e6",
        dic_sha256: "2e5a9e67be63bdb089b3459addb5d71113319d13768e277bcae20f3cc1ad5a93",
        archive: archives::UK_UA,
        sources: &[],
    },
    CatalogDictionary {
        locale: "id_ID",
        aff_path: "id/id_ID.aff",
        dic_path: "id/id_ID.dic",
        origin: Origin::LibreOffice {
            notice: "id/LICENSE-dict",
        },
        license_spdx_expression: "LGPL-3.0-only",
        requires_tolerant_import: false,
        aff_sha256: "c625d5b237a489c452cf1f9c666600103e8093667dff89e7030a24217995dc79",
        dic_sha256: "775ff17a52801f3d2ee80120952fb44cc9bac6c3cf61740de775e439851a5803",
        archive: archives::ID_ID,
        sources: &[],
    },
    CatalogDictionary {
        locale: "hi_IN",
        aff_path: "hi_IN/hi_IN.aff",
        dic_path: "hi_IN/hi_IN.dic",
        origin: Origin::LibreOffice {
            notice: "hi_IN/COPYING",
        },
        license_spdx_expression: "GPL-2.0-only",
        requires_tolerant_import: false,
        aff_sha256: "3ab96772dc3d1cdbec4141798efb8b7a091b92c9acbeb5dfd3c4998a5c508302",
        dic_sha256: "1e01f962a02638ef73e3f8de3c44bfd854f7059d31c9fa96cff0b73a2840f9d9",
        archive: archives::HI_IN,
        sources: &[],
    },
    CatalogDictionary {
        locale: "bn_BD",
        aff_path: "bn_BD/bn_BD.aff",
        dic_path: "bn_BD/bn_BD.dic",
        origin: Origin::LibreOffice {
            notice: "bn_BD/COPYING",
        },
        license_spdx_expression: "GPL-2.0-only",
        requires_tolerant_import: true,
        aff_sha256: "6beeacefab0f691cb415c9ab8de227091a3be65510c3d8c0479513b261e61b97",
        dic_sha256: "cfc78b361861a726d22f0654d7c4e0b47f843c4a9e8b605c4c99e91ea683e116",
        archive: archives::BN_BD,
        sources: &[],
    },
    CatalogDictionary {
        locale: "cs_CZ",
        aff_path: "cs_CZ/cs_CZ.aff",
        dic_path: "cs_CZ/cs_CZ.dic",
        origin: Origin::LibreOffice {
            notice: "cs_CZ/README_cs.txt",
        },
        license_spdx_expression: "GPL-2.0-only",
        requires_tolerant_import: false,
        aff_sha256: "7ecb20620ecd46ebd9c36f3f33e69dd4eda385cba5b2bb4e6bc396d910e297f7",
        dic_sha256: "d8e8c88c006fdae72dac8c85df11b0c99a773e05a4ab0fcbe92244876668ca74",
        archive: archives::CS_CZ,
        sources: &[],
    },
    CatalogDictionary {
        locale: "da_DK",
        aff_path: "da_DK/da_DK.aff",
        dic_path: "da_DK/da_DK.dic",
        origin: Origin::LibreOffice {
            notice: "da_DK/README_da_DK.txt",
        },
        license_spdx_expression: "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "ee4fe193d19b72aa64bc0d2b9bcdf44ee44f11d9b4e7dcf6da36fd0e91528561",
        dic_sha256: "298aabeca362ee2c71836c5c7748d22080a460bd7193e6fbd2471f27a70d0fd3",
        archive: archives::DA_DK,
        sources: &[],
    },
    CatalogDictionary {
        locale: "el_GR",
        aff_path: "el_GR/el_GR.aff",
        dic_path: "el_GR/el_GR.dic",
        origin: Origin::LibreOffice {
            notice: "el_GR/README_el_GR.txt",
        },
        license_spdx_expression: "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "868dfe13ad7d34251915a745e44d38542831463d56e60732ba3a5bc1dcca582a",
        dic_sha256: "e5b9b9c2cf05bbc59e03fe302b462dae85968f822f4fc219a8ed2879d6943720",
        archive: archives::EL_GR,
        sources: &[],
    },
    CatalogDictionary {
        locale: "fa_IR",
        aff_path: "fa_IR/fa-IR.aff",
        dic_path: "fa_IR/fa-IR.dic",
        origin: Origin::LibreOffice {
            notice: "fa_IR/LICENSE",
        },
        license_spdx_expression: "Apache-2.0",
        requires_tolerant_import: false,
        aff_sha256: "cf7cd88fa8658b9c1bae8196b34ee2ff52456f6ce7a44482c1f5063feb6d8768",
        dic_sha256: "314f31e059994f26e8016c834b14dfd10f74834b3f623a6040265b8f2a9dddab",
        archive: archives::FA_IR,
        sources: &[],
    },
    CatalogDictionary {
        locale: "ko_KR",
        aff_path: "ko_KR/ko_KR.aff",
        dic_path: "ko_KR/ko_KR.dic",
        origin: Origin::LibreOffice {
            notice: "ko_KR/README_ko_KR.txt",
        },
        license_spdx_expression: "GPL-3.0-or-later",
        requires_tolerant_import: false,
        aff_sha256: "43a984d8f1e2309490b69cfde31832d217a0b31164c67661e293efc096083688",
        dic_sha256: "14117a72811ed6a083ed374ceb728b0846a689da6f4dbfe0a84d3b3bce124e80",
        archive: archives::KO_KR,
        sources: sources::KO_KR,
    },
    CatalogDictionary {
        locale: "ro_RO",
        aff_path: "ro/ro_RO.aff",
        dic_path: "ro/ro_RO.dic",
        origin: Origin::LibreOffice {
            notice: "ro/README_EN.txt",
        },
        license_spdx_expression: "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "0c83a02f0ac5202c068e60e1aef5ce99e13d7f6c92ae8e68ca8b9e06829edfd1",
        dic_sha256: "c26a9356f598a0ae89e7be650f6bdd9ba70acce66b41d7ab14c0c68639b6ed33",
        archive: archives::RO_RO,
        sources: &[],
    },
    CatalogDictionary {
        locale: "vi_VN",
        aff_path: "vi/vi_VN.aff",
        dic_path: "vi/vi_VN.dic",
        origin: Origin::LibreOffice {
            notice: "vi/LICENSES-en.txt",
        },
        license_spdx_expression: "GPL-2.0-only",
        requires_tolerant_import: false,
        aff_sha256: "b58b31ba3cfbf1c5a3730f2cceb8652604180770020f291d2cf6c6fecc9721f4",
        dic_sha256: "21d59c8385d2ac8d708bc5dfe83b62753d7769a8b2c9c38d319ce5c57bfba0c7",
        archive: archives::VI_VN,
        sources: &[],
    },
];

/// Finds one built-in catalog entry by exact locale identifier.
#[must_use]
pub fn find_locale(locale: &str) -> Option<CatalogDictionary> {
    CATALOG
        .iter()
        .copied()
        .find(|dictionary| dictionary.locale == locale)
}

/// The digest is a part of the address, so another file has another address.
fn download_url(locale: &str, sha256: &str, file_name: &str) -> String {
    format!("{DOWNLOAD_BASE}/{locale}/{}/{file_name}", &sha256[..16])
}

fn raw_url(path: &str) -> String {
    format!("{LIBREOFFICE_RAW_BASE}/{LIBREOFFICE_REVISION}/{path}")
}

fn file_name(path: &'static str) -> &'static str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}
