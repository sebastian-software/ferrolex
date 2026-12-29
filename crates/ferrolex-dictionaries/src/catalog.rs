//! Reviewed dictionaries from ferrolex-words and `LibreOffice`.

use crate::{archives, sources};

/// Immutable `LibreOffice` revision used by the built-in source catalog.
pub const LIBREOFFICE_REVISION: &str = "f2ff99058268502bdcf4cad25c1ca2935ad8aa7d";

/// Release used for dictionaries from ferrolex-words.
pub const WORDS_RELEASE: &str = "v0.2.0";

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
        aff_sha256: "8e4fdead64f3857d5e038d012f221af7a7f1d67bb13b5152c0d467d5884d1b0d",
        dic_sha256: "c72267e1475f789c720281e4837231b8ac9a317a0092175e98a7ac6fbff34e7a",
        archive: DictionaryArchive {
            locale: "en_GB",
            sha256: "556212605dcfd5428527127856bcd2d8deb5e2894af5f5a40a802f7ca273048f",
            bytes: 1_453_998,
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
        aff_sha256: "90098a73c39edae03b5421d04d8c17a08ab4ec0f36a42eeccaf87fe1f6bd994d",
        dic_sha256: "44219d27b82ad4f26e26478d91a32091f9038f2ef08068c445a3f70a742a539e",
        archive: DictionaryArchive {
            locale: "de_CH",
            sha256: "df08b79f081d2d53780883a35c88dd9949657fb7a5110042a5537ccdcf7a7039",
            bytes: 5_746_993,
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
        aff_sha256: "91e32621f730234a6b504dd7f55f8d14c38ec540225328d04ccd089cbfa5ccbc",
        dic_sha256: "16e997346ef39fbaa1f25091a8b8a2c29df4a8e34fc5dfed168e788fb698c7ce",
        archive: DictionaryArchive {
            locale: "de_AT",
            sha256: "c7d0dba1cbb47a9738401ff23a41606ebb8bb9a6fd893e9fa90cd529c2936aa5",
            bytes: 5_745_900,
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
        aff_sha256: "4bd18fe4b68ff2eb3ad25bbc43e3596bc4930572a1f5ac841071d80d69fa9693",
        dic_sha256: "febf65397887a4f6082f85106393d3096a819ce9f268437e67d2d90e1391732b",
        archive: DictionaryArchive {
            locale: "en_US",
            sha256: "c05eda6794e8203b8ae62e2454745268c6551d92bee804fe4ed000c5e52d2a55",
            bytes: 561_741,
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
        aff_sha256: "16c830bf7fd1c46a4e7327b78e5eed6223aa0e0b8b90b6771f7d0c1f2ee7a34a",
        dic_sha256: "762bef70eda50356e52e307e4679fba070b4632dc0a1ebad0b308cea26ce2b51",
        archive: DictionaryArchive {
            locale: "de_DE",
            sha256: "3cf5d5a352113e2b7a56e6625e82c661e21073ec16063810cdcdf1bb8a855740",
            bytes: 5_698_533,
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
        aff_sha256: "e5da6786f099878b12a78d880856bfc78c319fadb278cfc33e8489ea7db00aa4",
        dic_sha256: "7012ab286e537f804b653de239a78cfa1db84e994b35f93986bbffeb98558a17",
        archive: DictionaryArchive {
            locale: "es_ES",
            sha256: "7e1f509cf40d728ef3aef7469ec962b43bdc1e3e1bc229854ef1422752c739e2",
            bytes: 1_037_330,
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
        aff_sha256: "9df1772ad2298ff74584397edbb1b3ffc39bb0975fa7cf135353d1d177ed7533",
        dic_sha256: "372ea20006f21d8b235868cbb6d61eb29dcf4dd8ce865bbae6cca720b2f843e4",
        archive: DictionaryArchive {
            locale: "fr_FR",
            sha256: "2613415bd0d7dda69580337e0e2ba71ec719ca8aaf091d86f344f163fefcfdc6",
            bytes: 1_500_085,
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
        aff_sha256: "fc17fef98c81323da5c0e6352b9e711c0d06dce64aa267c0b08e879c1f181948",
        dic_sha256: "dbed39c69a950876b6aa1b7227a81466d9c3889249e2c207f28bb3613a88eeef",
        archive: DictionaryArchive {
            locale: "it_IT",
            sha256: "d932b31bdc0dadb17b91516dc8ea99e835acf853cfecaa56885922cbe116d5c5",
            bytes: 1_523_534,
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
        aff_sha256: "0e8280c3830d022a08bfeaf65858144fade8322544a24341dc584675c0744bf6",
        dic_sha256: "eaaa1b66fe58c8263e30e85a7997b5d91c497ac80146fbd745ecdbc12adacb48",
        archive: DictionaryArchive {
            locale: "pt_BR",
            sha256: "5b928d1c19220d3090d6fb43114243b2cd42ce930bd00060583145bd6c1c405a",
            bytes: 764_091,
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
        aff_sha256: "2c1072997aaad42ee1b5c28f13d3ec8ead02810cc90e396b9ac0e564a8dd93af",
        dic_sha256: "9d1c0d022d39d6dc99de81ebdb19c97606a95a60cdfc064d3db9b5027f3d11c4",
        archive: DictionaryArchive {
            locale: "nl_NL",
            sha256: "2b3740858ba96e2a0a436f3060605b3a4207ed4e6ab73326861f2a2c56a5ebbe",
            bytes: 2_723_781,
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
        aff_sha256: "a4e0155f95d45683834eedf6a486850ce0f04efbb2ed43156333f83d54319deb",
        dic_sha256: "cba903cf6cb518fc70ebd67ee83751971b3db0de0b20c872c910c68d542a5951",
        archive: DictionaryArchive {
            locale: "pl_PL",
            sha256: "e4eef68701e94a820794cc632ac19efe8993f81d584b11eec9678bcbb2940393",
            bytes: 6_093_295,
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
        aff_path: "tr_TR.aff",
        dic_path: "tr_TR.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "MPL-2.0",
        requires_tolerant_import: false,
        aff_sha256: "d503f3a29d525678e2b67eab57f7355a6e1dd5f28f06ef5bc45aa2a569d6a975",
        dic_sha256: "3e4d1ed4ed691f29f31a1345d09a158347ac4a013bbd806ce582c6425992678a",
        archive: DictionaryArchive {
            locale: "tr_TR",
            sha256: "102e35e4434a941ac1736628f5b32d0b1e28e85cdb8b460c36bc0e3f4b0b2cbf",
            bytes: 38_457_199,
        },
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
        aff_path: "cs_CZ.aff",
        dic_path: "cs_CZ.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "GPL-2.0-only",
        requires_tolerant_import: false,
        aff_sha256: "c356fe1f09f818475c91bf99c76ab9d5ca600b1ac98f17e054b42b0fd44204d8",
        dic_sha256: "e56df4eb1f91aa510bf7705d2db66aff2efd6f57ee85d82830265a2676b77274",
        archive: DictionaryArchive {
            locale: "cs_CZ",
            sha256: "a807cfc15a9f3cc6d4d76bfd45e8ead25e7dcdf52adf87ce31986545f336e63f",
            bytes: 3_860_234,
        },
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
    CatalogDictionary {
        locale: "lb_LU",
        aff_path: "lb_LU.aff",
        dic_path: "lb_LU.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "EUPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "5e203552d27f9c9ec67e91fea038aec735d7ce19c24f9f54e6b54e21a3f4ef8b",
        dic_sha256: "8d6c9587b7a8404d6880b0e2ef220b481c4c7afe9030505b79194e6f026d63b0",
        archive: DictionaryArchive {
            locale: "lb_LU",
            sha256: "de340cc0e4b90afb1b34b69f8df2c2c808c16fd01fabf3d904733207e5ffb162",
            bytes: 3_812_764,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "nb_NO",
        aff_path: "nb_NO.aff",
        dic_path: "nb_NO.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "GPL-2.0-only AND CC-BY-4.0 AND LicenseRef-CLARIN-PUB-BY",
        requires_tolerant_import: false,
        aff_sha256: "832a87674c25312bc45cea77fe532f2d910642619488971429f1930e7308e5c0",
        dic_sha256: "a0d19fa92243f3f8542232b47bb69299ec01854ec51944828965f385376041e6",
        archive: DictionaryArchive {
            locale: "nb_NO",
            sha256: "6f4acc90fd19cfe6faa4503a8e98cc847845cd4cd3332c21ba43f3c0ec9e515f",
            bytes: 9_416_868,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "nn_NO",
        aff_path: "nn_NO.aff",
        dic_path: "nn_NO.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "GPL-2.0-only AND CC-BY-4.0 AND LicenseRef-CLARIN-PUB-BY",
        requires_tolerant_import: false,
        aff_sha256: "23e27efd6ce0a4fbf97b6519abdb0ae29e2f20c990fd7da87b9cd95706deb985",
        dic_sha256: "c49d4f9fa0926f38cc3661d178c153cb7524d40eb1ca3187c2c6197982f62cd6",
        archive: DictionaryArchive {
            locale: "nn_NO",
            sha256: "edcd92b17fe0bd6543eebcbb43ec2db91e83fef8ffa215e1efd545169d528cf0",
            bytes: 6_544_445,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "sk_SK",
        aff_path: "sk_SK.aff",
        dic_path: "sk_SK.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "303e2f044f5dff6e3f0140ff18b02666b6a3324518e71693703ff3950ff07311",
        dic_sha256: "23de36e17f020be9d9ef94fab08fe1a66ff1555edf3b20a173e4ab18727d5361",
        archive: DictionaryArchive {
            locale: "sk_SK",
            sha256: "7999f695166a269a38bd2c626290063c78998302381467ae361517fd21f6b78e",
            bytes: 3_731_316,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "sv_SE",
        aff_path: "sv_SE.aff",
        dic_path: "sv_SE.dic",
        origin: Origin::FerrolexWords,
        license_spdx_expression: "CC-BY-4.0",
        requires_tolerant_import: false,
        aff_sha256: "5271e4b3e2b6a412a4fbb9d5be44f2db1face629e2cec86dab014070ae121544",
        dic_sha256: "99f74b1dd33f68585a170a2fdff316516a4558cddc4c21d3506cc6d0c7573f70",
        archive: DictionaryArchive {
            locale: "sv_SE",
            sha256: "7616276643090c0b217830b57d13261d93f8497f7c061826ab29e9e3e1e3b815",
            bytes: 11_537_405,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "bg_BG",
        aff_path: "bg_BG/bg_BG.aff",
        dic_path: "bg_BG/bg_BG.dic",
        origin: Origin::LibreOffice {
            notice: "bg_BG/COPYING",
        },
        license_spdx_expression: "GPL-2.0-only",
        requires_tolerant_import: false,
        aff_sha256: "cb6bfc56d6b1e70c812061086d7ec5ad6aaf6d35acd927a035f1cee0188ea477",
        dic_sha256: "416f956a6e8f607565113eafc8bd35a4a5720df28c100b20e023845868b963cb",
        archive: archives::BG_BG,
        sources: &[],
    },
    CatalogDictionary {
        locale: "hr_HR",
        aff_path: "hr_HR/hr_HR.aff",
        dic_path: "hr_HR/hr_HR.dic",
        origin: Origin::LibreOffice {
            notice: "hr_HR/README_hr_HR.txt",
        },
        license_spdx_expression: "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "b33461b41ec30851f901af70dc44a2be6d3ad90196ff2d5b01e60695d8182465",
        dic_sha256: "9c517653968a69389ee240b658b12c9db3ea00ce5415086ab76ade5a725e469d",
        archive: archives::HR_HR,
        sources: &[],
    },
    CatalogDictionary {
        locale: "lt_LT",
        aff_path: "lt_LT/lt.aff",
        dic_path: "lt_LT/lt.dic",
        origin: Origin::LibreOffice {
            notice: "lt_LT/COPYING",
        },
        license_spdx_expression: "BSD-3-Clause",
        requires_tolerant_import: false,
        aff_sha256: "79c6f8304490d1c8b27ec93e509b2f635d9bb21d45a2d41c15162b18c8ff897c",
        dic_sha256: "a751750b040623cf408cf1a3b6f6336141b55ac9519e54068dbeaa52eb395ccd",
        archive: archives::LT_LT,
        sources: &[],
    },
    CatalogDictionary {
        locale: "lv_LV",
        aff_path: "lv_LV/lv_LV.aff",
        dic_path: "lv_LV/lv_LV.dic",
        origin: Origin::LibreOffice {
            notice: "lv_LV/README_lv_LV.txt",
        },
        license_spdx_expression: "LGPL-2.1-or-later",
        requires_tolerant_import: false,
        aff_sha256: "a11f646c6905d6c96f3218ada4a6cf84129c9e6169720ac1a17f1707940a2890",
        dic_sha256: "bf7d054e28bc5e44df19410f3ed9d5fd8d6a4d8c051676650388c4e8d65c3148",
        archive: archives::LV_LV,
        sources: &[],
    },
    CatalogDictionary {
        locale: "sl_SI",
        aff_path: "sl_SI/sl_SI.aff",
        dic_path: "sl_SI/sl_SI.dic",
        origin: Origin::LibreOffice {
            notice: "sl_SI/README_sl_SI.txt",
        },
        license_spdx_expression: "LGPL-2.1-only",
        requires_tolerant_import: false,
        aff_sha256: "3cb3e84824959928c8004e07b37b9d2bcb84176095f514e134f006dbb14a0beb",
        dic_sha256: "e157aabf1a20d21f639d04cf79f019ff1a3eb623c6780a726ffa4293787fa0ab",
        archive: archives::SL_SI,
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
