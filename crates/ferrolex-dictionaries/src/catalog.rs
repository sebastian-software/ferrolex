//! Reviewed dictionaries from ferrolex-words.

use crate::sources;

/// Last standalone `LibreOffice` revision, retained for API compatibility.
pub const LIBREOFFICE_REVISION: &str = "f2ff99058268502bdcf4cad25c1ca2935ad8aa7d";

/// Release used for dictionaries from ferrolex-words.
pub const WORDS_RELEASE: &str = "v0.6.0";

const DOWNLOAD_BASE: &str = "https://assets.ferrolex.dev/dictionaries";

/// A reviewed dictionary in the built-in catalog.
///
/// It describes the files at the pinned revision, but does not contain them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CatalogDictionary {
    locale: &'static str,
    aff_path: &'static str,
    dic_path: &'static str,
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
        WORDS_RELEASE
    }

    /// Whether this dictionary comes from a flat ferrolex-words release ZIP.
    #[must_use]
    pub const fn is_ferrolex_words(self) -> bool {
        true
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
        None
    }

    /// Direct dictionary URL, if upstream publishes separate files.
    #[must_use]
    pub fn dic_url(self) -> Option<String> {
        None
    }

    /// Upstream notice or release containing the license notice.
    #[must_use]
    pub fn license_notice_url(self) -> String {
        format!(
            "https://github.com/sebastian-software/ferrolex-words/tree/{WORDS_RELEASE}/languages/{}",
            self.locale
        )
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
/// Their files are pinned to [`WORDS_RELEASE`]. Chinese and Japanese are not included, because finding the words
/// in texts without spaces is a separate capability.
pub const CATALOG: &[CatalogDictionary] = &[
    CatalogDictionary {
        locale: "en_GB",
        aff_path: "en_GB.aff",
        dic_path: "en_GB.dic",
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
        license_spdx_expression: "GPL-2.0-only OR GPL-3.0-only",
        requires_tolerant_import: false,
        aff_sha256: "90098a73c39edae03b5421d04d8c17a08ab4ec0f36a42eeccaf87fe1f6bd994d",
        dic_sha256: "3e162a0c4239c8d6f9f1f4fd059fc447d9b299f808002f1d75fbb53c60ed4c90",
        archive: DictionaryArchive {
            locale: "de_CH",
            sha256: "b8cf54ed404092540392988d04a3325a2b88bd9137777dc24237fb5b48158da6",
            bytes: 5_746_995,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "de_AT",
        aff_path: "de_AT.aff",
        dic_path: "de_AT.dic",
        license_spdx_expression: "GPL-2.0-only OR GPL-3.0-only",
        requires_tolerant_import: false,
        aff_sha256: "91e32621f730234a6b504dd7f55f8d14c38ec540225328d04ccd089cbfa5ccbc",
        dic_sha256: "e6325b777fbd73581931d5af7043c14e0c30c9b326772158b61401a189a46e90",
        archive: DictionaryArchive {
            locale: "de_AT",
            sha256: "47be31e847c286f63a18d0b1ba1cfde812f50cd342d57f35b0a357e6681bea3d",
            bytes: 9_898_356,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "en_US",
        aff_path: "en_US.aff",
        dic_path: "en_US.dic",
        license_spdx_expression: "LicenseRef-SCOWL",
        requires_tolerant_import: false,
        aff_sha256: "4bd18fe4b68ff2eb3ad25bbc43e3596bc4930572a1f5ac841071d80d69fa9693",
        dic_sha256: "febf65397887a4f6082f85106393d3096a819ce9f268437e67d2d90e1391732b",
        archive: DictionaryArchive {
            locale: "en_US",
            sha256: "2c58614ed2038e1581f95cedd37317eed193b7e4cdfa1f0acd026f5a76b9cc12",
            bytes: 6_313_899,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "de_DE",
        aff_path: "de_DE.aff",
        dic_path: "de_DE.dic",
        license_spdx_expression: "GPL-2.0-only OR GPL-3.0-only",
        requires_tolerant_import: false,
        aff_sha256: "c6e20fb4887ac92bff54b7012f6212cf9a16192d0f92927f9a6fa347d9e5c09e",
        dic_sha256: "2f53a977914f4bf2238484dfd0c93473d9724654b79be6e5a5de21354a77faae",
        archive: DictionaryArchive {
            locale: "de_DE",
            sha256: "a16ba1a8f1daae4d93a1c83e87626d8d512c4d16029dc71d5ca7994c9dea95be",
            bytes: 9_850_989,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "hu_HU",
        aff_path: "hu_HU.aff",
        dic_path: "hu_HU.dic",
        license_spdx_expression: "MPL-2.0 OR LGPL-3.0-or-later",
        requires_tolerant_import: false,
        aff_sha256: "f3a2748dd535cfde2142ab17d0f7f8e4787b03fb25a60829c69ac8d493db4802",
        dic_sha256: "778bd69c04fd65811896f789c66b59cab673166b079e099169c68cd6b41ac903",
        archive: DictionaryArchive {
            locale: "hu_HU",
            sha256: "18349d1edd592976a5cfa4ab859ef024cf0b35cb99761c80afdab562c9306936",
            bytes: 4_165_277,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "es_ES",
        aff_path: "es_ES.aff",
        dic_path: "es_ES.dic",
        license_spdx_expression: "GPL-3.0-or-later OR LGPL-3.0-or-later OR MPL-1.1+",
        requires_tolerant_import: false,
        aff_sha256: "23c02cc935a84b7eda7b22670b91c37dc12371c6c28b94c76fa10cae137192bf",
        dic_sha256: "f84e133a2e12998f5a897676c2eb8032e2623411d60f3b08a2c2cd135608a284",
        archive: DictionaryArchive {
            locale: "es_ES",
            sha256: "c29855a2e42b1e54930918d712ca5254a24e3bbbf991f00b4d1a6ad5c3a8c119",
            bytes: 1_635_511,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "fr_FR",
        aff_path: "fr_FR.aff",
        dic_path: "fr_FR.dic",
        license_spdx_expression: "MPL-2.0",
        requires_tolerant_import: false,
        aff_sha256: "edcb1f064aee068b8655fa6ae35b606f79eff276c17e3b112fbedfc0b9aa9632",
        dic_sha256: "ff4ec571f08753aaf510bd75c56b95b5b0840d4f1990c889260879652d5b6709",
        archive: DictionaryArchive {
            locale: "fr_FR",
            sha256: "b166c1936ff497e5684e966516727b106503f3cbf7fc4185d44c23bc0f0d75b2",
            bytes: 2_194_430,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "it_IT",
        aff_path: "it_IT.aff",
        dic_path: "it_IT.dic",
        license_spdx_expression: "GPL-3.0-only",
        requires_tolerant_import: false,
        aff_sha256: "db9a85df9ef3f88ad131f6ffb96ce4b78bbe8c0772f0bfc6d858e94546d58da7",
        dic_sha256: "9c782e41dad74f9d7ad464393bc776df5b63bb4f8ac8a5dfdf43a9728b54354d",
        archive: DictionaryArchive {
            locale: "it_IT",
            sha256: "7db769e3b034bc56131bd33eabc0c73cb6834ea9336945b2e6bf0b00ce3beaf7",
            bytes: 1_523_534,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "pt_BR",
        aff_path: "pt_BR.aff",
        dic_path: "pt_BR.dic",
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
        aff_path: "pt_PT.aff",
        dic_path: "pt_PT.dic",
        license_spdx_expression: "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "97cdc96fa5ff0fd9415b7f25b0a72addf62e68b6f633a63c57343adb6409e98f",
        dic_sha256: "02564824d2f6cb771adb812bd0b458df8835f28e803d2eedfd6645e8fed538d2",
        archive: DictionaryArchive {
            locale: "pt_PT",
            sha256: "67c3933424b5971882ec634646e2ca4328484db43450873261c93b1eec5cbdcb",
            bytes: 1_656_214,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "nl_NL",
        aff_path: "nl_NL.aff",
        dic_path: "nl_NL.dic",
        license_spdx_expression: "BSD-3-Clause OR CC-BY-3.0",
        requires_tolerant_import: false,
        aff_sha256: "ebc18c991282bfd52ea11d0b3ee2f178e1024704f98736755ccfd533dede8e5c",
        dic_sha256: "a9d488ae54e1a9ac5db5f8ee68173d0b9ab2d6e496a97759fa164fc288c96bdb",
        archive: DictionaryArchive {
            locale: "nl_NL",
            sha256: "3c023c0b24983d09ee8236be62563f1682f62b9131a97c9355cedb7c5b8c9d38",
            bytes: 2_721_596,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "pl_PL",
        aff_path: "pl_PL.aff",
        dic_path: "pl_PL.dic",
        license_spdx_expression: "Apache-2.0 OR CC-BY-4.0 OR MPL-1.1 OR LGPL-2.1-only OR GPL-2.0-only",
        requires_tolerant_import: false,
        aff_sha256: "a4e0155f95d45683834eedf6a486850ce0f04efbb2ed43156333f83d54319deb",
        dic_sha256: "cba903cf6cb518fc70ebd67ee83751971b3db0de0b20c872c910c68d542a5951",
        archive: DictionaryArchive {
            locale: "pl_PL",
            sha256: "ed2a698cd3baa76d2a2dc8ba509090fb182a41e42b6ec8ebb17f6def548cd5ef",
            bytes: 6_456_046,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "ru_RU",
        aff_path: "ru_RU.aff",
        dic_path: "ru_RU.dic",
        license_spdx_expression: "BSD-3-Clause",
        requires_tolerant_import: false,
        aff_sha256: "8e18ab641f0217e6eccbc8764a5f9c7a615ff347c7839f1f07138d661aa2228c",
        dic_sha256: "802e1b65b55aebf5dc36c46011bb0021e26765bd1d07723f66c0958c55ed7f59",
        archive: DictionaryArchive {
            locale: "ru_RU",
            sha256: "8bd334292cbb2b73cd9e5f45920d35f8584a8369699871ca83ab3fd85bffa3cb",
            bytes: 5_569_613,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "tr_TR",
        aff_path: "tr_TR.aff",
        dic_path: "tr_TR.dic",
        license_spdx_expression: "MPL-2.0",
        requires_tolerant_import: false,
        aff_sha256: "99348fe028a056816619e6b73987086fd6f20a767d7f6765857780abaef1c9d5",
        dic_sha256: "7b91bafa481bf8f9f812df262934a273c866d6d41c3405fd4269a96ea9b9c34e",
        archive: DictionaryArchive {
            locale: "tr_TR",
            sha256: "1991823a95bb248ac8b6c6c4ec9ebf115e814bc9ab2618f4245cae059c42e118",
            bytes: 39_624_390,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "ar",
        aff_path: "ar.aff",
        dic_path: "ar.dic",
        license_spdx_expression: "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "ccaa5cb9d1b8b8fae95d17dc59088edc3dfa5a563f7f20eb01ba2aecf7eaa740",
        dic_sha256: "9132bf1ad0bfabeec183f74ed29c3cd0cb0e56e20404cf5d3e432d2e3a2faf47",
        archive: DictionaryArchive {
            locale: "ar",
            sha256: "94362254a4a06821c6463e8caca7aa9474fe2866393c360419cda1f7fb20234a",
            bytes: 7_377_668,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "uk_UA",
        aff_path: "uk_UA.aff",
        dic_path: "uk_UA.dic",
        license_spdx_expression: "MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "795e8458b72ffaa2b024c3e8eb845b6e8a8a1455b83e3d6a0fb64466de5aeb19",
        dic_sha256: "a4da2fe541fa0a9b583cdecaf77abfd1cc8a5226e6a68f96d9b0ef7302321191",
        archive: DictionaryArchive {
            locale: "uk_UA",
            sha256: "2e48c5c3c5545c41305b6925d0731a8210d1545b58cf761319aea56ef84f7435",
            bytes: 9_159_645,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "id_ID",
        aff_path: "id_ID.aff",
        dic_path: "id_ID.dic",
        license_spdx_expression: "LGPL-3.0-only",
        requires_tolerant_import: false,
        aff_sha256: "62b5119ba4c5646a34d7e09e9de3939a90c3e8d1e00b23d8a93ef9312a8572d8",
        dic_sha256: "b6fa8ea63ce15d8ab3097569181cab1a1a5b29d863a83cf9b60eb89bdc0dd913",
        archive: DictionaryArchive {
            locale: "id_ID",
            sha256: "61127a24c47d1273a103e6ecb27bd5f0700e3510a7e694f473ad8f47cf7d6982",
            bytes: 525_754,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "hi_IN",
        aff_path: "hi_IN.aff",
        dic_path: "hi_IN.dic",
        license_spdx_expression: "GPL-2.0-only",
        requires_tolerant_import: false,
        aff_sha256: "04f537ead41831d22c7a3400063edd178912741809b320b0a8ce3325e13e46f0",
        dic_sha256: "cc9da93d511858f7059a06bea7b19bd241653d9a7b75921c18e04a07fa1364b6",
        archive: DictionaryArchive {
            locale: "hi_IN",
            sha256: "ad6a86139a8d0add42bd47341ba051f70a32809498cc174f61459e16690d412f",
            bytes: 5_059_690,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "bn_BD",
        aff_path: "bn_BD.aff",
        dic_path: "bn_BD.dic",
        license_spdx_expression: "GPL-2.0-only",
        requires_tolerant_import: true,
        aff_sha256: "5285a15868950ffcf6075460ce2bfecf5c42113d53ff18b95795e8225b8e0679",
        dic_sha256: "a0a1dce25007d19816ec6d5ba6320df1ee3d81bd52f61c213de0d12a28e34dfc",
        archive: DictionaryArchive {
            locale: "bn_BD",
            sha256: "0172a0b873984ac21327d839fcf26eefd4a19444ef0caed0fedf8a30a21f7f63",
            bytes: 2_401_648,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "cs_CZ",
        aff_path: "cs_CZ.aff",
        dic_path: "cs_CZ.dic",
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
        aff_path: "da_DK.aff",
        dic_path: "da_DK.dic",
        license_spdx_expression: "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "95ffc1ceba399b877b98ccf2eb59b3de4475a139bd898899461377ea845e52da",
        dic_sha256: "ce1bb0c71955af70558e318063cdf68ebf40d0357ec8a1b9c2bd343581a8065c",
        archive: DictionaryArchive {
            locale: "da_DK",
            sha256: "e92804c2851e56862f38a8d22bf95ad00e0ed4bea8d5baa5ddee250c65b0e551",
            bytes: 4_049_815,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "el_GR",
        aff_path: "el_GR.aff",
        dic_path: "el_GR.dic",
        license_spdx_expression: "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "5d79c07cba54c25a3c8e5ff1b55607551efee896a82870cf06286a1a886543a3",
        dic_sha256: "98b975e05a840ca6c3db4b4d57d0d92c231b67831032869eaa241de7e7ccb8ac",
        archive: DictionaryArchive {
            locale: "el_GR",
            sha256: "14554d1803572188c8af64b6025d248da28df59a58ea795028b6afdd6934fa21",
            bytes: 19_516_727,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "fa_IR",
        aff_path: "fa_IR.aff",
        dic_path: "fa_IR.dic",
        license_spdx_expression: "Apache-2.0",
        requires_tolerant_import: false,
        aff_sha256: "9f9293094becdca90f9f54d117732f85b1156964daaf529a0b45a9bfaabf99b9",
        dic_sha256: "61ee63deb77ee91369f8ce99e6d1c72d48ee8e08330aab6663cfc125b03a920c",
        archive: DictionaryArchive {
            locale: "fa_IR",
            sha256: "1e042dcce32a4a017d76e72bff50e51f56650a1a230108b4075c570234e56bf3",
            bytes: 2_596_848,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "ko_KR",
        aff_path: "ko_KR.aff",
        dic_path: "ko_KR.dic",
        license_spdx_expression: "GPL-3.0-or-later",
        requires_tolerant_import: false,
        aff_sha256: "8cf1c5c744f71533baa2d7abdd01cfb3f7738bde14eaf2eb186ea566c485290b",
        dic_sha256: "5885a73bb5c47e620a567aa89068978335e7f81ab79ef832c0e96638bf3b74c2",
        archive: DictionaryArchive {
            locale: "ko_KR",
            sha256: "33b4f243ba2ed6face4086782d49946fb3a29e8913e32ca0bd033653df47911d",
            bytes: 30_032_076,
        },
        sources: sources::KO_KR,
    },
    CatalogDictionary {
        locale: "ro_RO",
        aff_path: "ro_RO.aff",
        dic_path: "ro_RO.dic",
        license_spdx_expression: "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "506adeecc994dca3139bc0428f855234826fc702ecc04227553283cf852a84fc",
        dic_sha256: "8727fe64cac527f50f68f82628e6cdc6eff1cf88167f833104a0076c46080b54",
        archive: DictionaryArchive {
            locale: "ro_RO",
            sha256: "cd6d4fca4ed69a652ff82db540fa1bcad7e093ab3f8a6f63b0ec75476d1a92b4",
            bytes: 2_331_762,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "vi_VN",
        aff_path: "vi_VN.aff",
        dic_path: "vi_VN.dic",
        license_spdx_expression: "GPL-2.0-only",
        requires_tolerant_import: false,
        aff_sha256: "f2d65d3483dcbb6ebe603e086b7f7a93e10e2441971a3131d720ee4a0dc4ffc0",
        dic_sha256: "fed33a90006462f4dfb86b7fb9c9ec6bd4ffbf69951a598e67b335ea344d7b8d",
        archive: DictionaryArchive {
            locale: "vi_VN",
            sha256: "c3fa41834d53840213cff77369a83afb7647ea87ccfbeffcfb5d0a25fb8b1bfe",
            bytes: 61_663,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "lb_LU",
        aff_path: "lb_LU.aff",
        dic_path: "lb_LU.dic",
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
        license_spdx_expression: "GPL-2.0-only AND CC-BY-4.0 AND LicenseRef-CLARIN-PUB-BY",
        requires_tolerant_import: false,
        aff_sha256: "525eec7c5f4b86b639a91afa2d66dced905b37f46a2a335fcfc294abe05e56ea",
        dic_sha256: "f2d19b15032c0f9a1257ad540d651147832267e7e821a22a54851cab1131cba7",
        archive: DictionaryArchive {
            locale: "nb_NO",
            sha256: "930379fec044dd69d814d47899d78c89463dba9c29ad13639644330b061918b7",
            bytes: 9_416_946,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "nn_NO",
        aff_path: "nn_NO.aff",
        dic_path: "nn_NO.dic",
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
        license_spdx_expression: "CC-BY-4.0",
        requires_tolerant_import: false,
        aff_sha256: "2dc49e77389b991e890b65e326f490a86a08e56471c06f6be95de8ab899195f9",
        dic_sha256: "c0aae64aed6164aa62be992fda6b9c357a5fe69127e7da3b27690437c2a05830",
        archive: DictionaryArchive {
            locale: "sv_SE",
            sha256: "2ce0d66df20accedec63303e397c59feb7f06465601b23dbed254fc610cee16b",
            bytes: 11_538_151,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "bg_BG",
        aff_path: "bg_BG.aff",
        dic_path: "bg_BG.dic",
        license_spdx_expression: "GPL-2.0-only",
        requires_tolerant_import: false,
        aff_sha256: "1c587103e9d4b5e1393e7f72d3111599ca8e91514a691cc0ca9788d38e92f7b7",
        dic_sha256: "5608db6a9d1bdc8070265a4d00e225f5c87bca3176b283d94976833203745634",
        archive: DictionaryArchive {
            locale: "bg_BG",
            sha256: "096967941e469c3efca0d4d967b6043bc66510171980cc036ff477698bbe5086",
            bytes: 1_663_469,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "hr_HR",
        aff_path: "hr_HR.aff",
        dic_path: "hr_HR.dic",
        license_spdx_expression: "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1",
        requires_tolerant_import: false,
        aff_sha256: "f6faad74d52dbcbf66350277716c15d30efcbd4defc0ee3a64cd640b64932e6d",
        dic_sha256: "883080a219c39acd04a6e3e71f5761af44d4811c5406f9b9b2c9e030d4d899f9",
        archive: DictionaryArchive {
            locale: "hr_HR",
            sha256: "11f89496c44d5ad36686c45d230cc69652fe3a1175b800b0e21ca0b91bbdcd0b",
            bytes: 900_173,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "lt_LT",
        aff_path: "lt_LT.aff",
        dic_path: "lt_LT.dic",
        license_spdx_expression: "BSD-3-Clause",
        requires_tolerant_import: false,
        aff_sha256: "a8f39504f866548bc95e864e0d6f8a9cbd26c2be7afe908c2611549098a66408",
        dic_sha256: "b6524ed32be29236b770eec8be230091d8627e1805da7a43c5d18a162ab13306",
        archive: DictionaryArchive {
            locale: "lt_LT",
            sha256: "4490fdaa37de93fde3e7fd33e8f0cc36ff56593a62ad5a5b664a4ed0fb09247e",
            bytes: 1_288_468,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "lv_LV",
        aff_path: "lv_LV.aff",
        dic_path: "lv_LV.dic",
        license_spdx_expression: "LGPL-2.1-or-later",
        requires_tolerant_import: false,
        aff_sha256: "ae5b78083e7a87f8d301c1e3eb5fff9848c60f45d8915487d44ebc22103ac043",
        dic_sha256: "f7d91555885f108bea4a68768297f6c811d2f5916f3be95441baa48159fa3869",
        archive: DictionaryArchive {
            locale: "lv_LV",
            sha256: "ed85683cd7a26c893ccc76fbae3b16a44cdcbd85606c2c076a99c195ad111a90",
            bytes: 2_033_436,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "sl_SI",
        aff_path: "sl_SI.aff",
        dic_path: "sl_SI.dic",
        license_spdx_expression: "LGPL-2.1-only",
        requires_tolerant_import: false,
        aff_sha256: "498f17228aa02a2ee20a025db15741644ff44151f6f481efa45260368f050dbc",
        dic_sha256: "b74c1a23630238404be9aecec1856e2fca7387c86cbb0d7b20fe9f0578e699ae",
        archive: DictionaryArchive {
            locale: "sl_SI",
            sha256: "b9a50abdb72ea3d242e14ede740d19ab7c7ec4e1924b503401648813d0c8e3d3",
            bytes: 3_130_636,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "et_EE",
        aff_path: "et_EE.aff",
        dic_path: "et_EE.dic",
        license_spdx_expression: "LGPL-2.1-only AND LicenseRef-EKI",
        requires_tolerant_import: false,
        aff_sha256: "6036bb75e55d1d52290e1d9af4dcff90413663ab8b3e3d287c39840048290469",
        dic_sha256: "b1d1ee3c54dc31f68567f063f2065c6a540c6d6972fcfc4007d38d6ed64619eb",
        archive: DictionaryArchive {
            locale: "et_EE",
            sha256: "5911e61cee3cb5cfefd27f6d076bf7df3316c470b9c59b51ddcd45ff1e5ec459",
            bytes: 4_782_794,
        },
        sources: &[],
    },
    CatalogDictionary {
        locale: "fi_FI",
        aff_path: "fi_FI.aff",
        dic_path: "fi_FI.dic",
        license_spdx_expression: "CC0-1.0",
        requires_tolerant_import: false,
        aff_sha256: "8af869d273ad39a7185431abfec2bdb6f3fb637a0004e98498442bb0dc7624b5",
        dic_sha256: "e73976fb3ef79712461189a7486b6ebdbdebc094d22d07bc9f3500be8e5f3cf2",
        archive: DictionaryArchive {
            locale: "fi_FI",
            sha256: "49e0b79c9d28f72acea0a719fa7dfea573a639832203eedfc6ebd183aa4cfb24",
            bytes: 15_671_022,
        },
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

fn file_name(path: &'static str) -> &'static str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}
