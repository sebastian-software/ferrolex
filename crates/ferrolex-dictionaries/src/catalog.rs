//! The dictionaries of `LibreOffice` that ferrolex knows.

use std::path::Path;

use crate::manifest::is_safe_file_name;
use crate::{ManifestError, VerifiedDictionary, VerifiedFile, archives, sources};

/// Immutable `LibreOffice` revision used by the built-in source catalog.
pub const LIBREOFFICE_REVISION: &str = "f2ff99058268502bdcf4cad25c1ca2935ad8aa7d";

const LIBREOFFICE_RAW_BASE: &str = "https://raw.githubusercontent.com/LibreOffice/dictionaries";
const DOWNLOAD_BASE: &str = "https://assets.ferrolex.dev/dictionaries";

/// A reviewed `LibreOffice` source declaration with integrity data.
///
/// Every entry contains the SHA-256 digest of its exact upstream bytes at the
/// pinned revision. The catalog is source metadata only; it contains no
/// dictionary content.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LibreOfficeDictionary {
    locale: &'static str,
    aff_path: &'static str,
    dic_path: &'static str,
    license_notice_path: &'static str,
    license_spdx_expression: &'static str,
    license_label: &'static str,
    requires_tolerant_import: bool,
    aff_sha256: &'static str,
    dic_sha256: &'static str,
    archive: DictionaryArchive,
    sources: &'static [DictionarySource],
}

/// A ZIP archive with one dictionary, its notices, and its license texts.
///
/// The archives are offered by ferrolex itself. Their affix and word files are the
/// same bytes as in the `LibreOffice` collection. An address never changes its content:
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

impl LibreOfficeDictionary {
    /// Locale identifier, such as `de_DE`.
    #[must_use]
    pub const fn locale(self) -> &'static str {
        self.locale
    }

    /// Pinned repository revision.
    #[must_use]
    pub const fn revision(self) -> &'static str {
        LIBREOFFICE_REVISION
    }

    /// Locale-specific upstream license or attribution notice path.
    #[must_use]
    pub const fn license_notice_path(self) -> &'static str {
        self.license_notice_path
    }

    /// Reviewed SPDX license identifier or expression for this source pair.
    #[must_use]
    pub const fn license_spdx_expression(self) -> &'static str {
        self.license_spdx_expression
    }

    /// License label recorded by the source catalog.
    #[must_use]
    pub const fn license_label(self) -> &'static str {
        self.license_label
    }

    /// Whether the files are slightly malformed, so that they only load with
    /// tolerant import options.
    #[must_use]
    pub const fn requires_tolerant_import(self) -> bool {
        self.requires_tolerant_import
    }

    /// Immutable raw URL for the affix file.
    #[must_use]
    pub fn aff_url(self) -> String {
        raw_url(self.aff_path)
    }

    /// Immutable raw URL for the dictionary file.
    #[must_use]
    pub fn dic_url(self) -> String {
        raw_url(self.dic_path)
    }

    /// Immutable raw URL for the locale's license notice.
    #[must_use]
    pub fn license_notice_url(self) -> String {
        raw_url(self.license_notice_path)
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

    /// Adds reviewed content digests and yields a fetchable manifest.
    ///
    /// `aff_sha256` and `dic_sha256` must be lower or upper case hexadecimal
    /// SHA-256 digests of the bytes at this exact revision. The verifier never
    /// accepts a missing, malformed, or mismatched digest.
    ///
    /// # Errors
    ///
    /// Returns [`ManifestError::InvalidSha256`] if either digest is not exactly
    /// 64 hexadecimal characters.
    pub fn verify(
        self,
        aff_sha256: &str,
        dic_sha256: &str,
    ) -> Result<VerifiedDictionary, ManifestError> {
        Ok(VerifiedDictionary {
            locale: self.locale.to_owned(),
            revision: LIBREOFFICE_REVISION.to_owned(),
            license_spdx_expression: self.license_spdx_expression.to_owned(),
            license_label: self.license_label.to_owned(),
            license_notice_url: self.license_notice_url(),
            aff: VerifiedFile::new(file_name(self.aff_path)?, self.aff_url(), aff_sha256)?,
            dic: VerifiedFile::new(file_name(self.dic_path)?, self.dic_url(), dic_sha256)?,
        })
    }

    /// Returns this catalog entry as its reviewed, fetchable manifest.
    ///
    /// # Errors
    ///
    /// Returns [`ManifestError`] only if a built-in catalog invariant is
    /// violated. Callers receive an error rather than a panic.
    pub fn manifest(self) -> Result<VerifiedDictionary, ManifestError> {
        self.verify(self.aff_sha256, self.dic_sha256)
    }
}

/// The reviewed `LibreOffice` locale sources supported by the installer.
///
/// All entries are pinned to [`LIBREOFFICE_REVISION`] with exact SHA-256
/// digests. Use [`find_locale`] and [`LibreOfficeDictionary::manifest`] before
/// downloading. Chinese and Japanese are not included, because finding the words
/// in texts without spaces is a separate capability.
pub const LIBREOFFICE_CATALOG: [LibreOfficeDictionary; 24] = [
    LibreOfficeDictionary {
        locale: "en_US",
        aff_path: "en/en_US.aff",
        dic_path: "en/en_US.dic",
        license_notice_path: "en/license.txt",
        license_spdx_expression: "GPL-2.0-only",
        license_label: "Locale-specific notice in LibreOffice/en/license.txt",
        requires_tolerant_import: false,
        aff_sha256: "e746c882dd6f303c2c46e7452804b9201115a6942cfeb15f18f8edf774d2e24e",
        dic_sha256: "f0b1a234bd178bdd01875b2a392a9647f888b8fe879f79c52aae62c2759b3647",
        archive: archives::EN_US,
        sources: sources::EN_US,
    },
    LibreOfficeDictionary {
        locale: "de_DE",
        aff_path: "de/de_DE_frami.aff",
        dic_path: "de/de_DE_frami.dic",
        license_notice_path: "de/README_de_DE_frami.txt",
        license_spdx_expression: "GPL-2.0-only OR GPL-3.0-only",
        license_label: "Locale-specific notice in LibreOffice/de/README_de_DE_frami.txt",
        requires_tolerant_import: false,
        aff_sha256: "646bf3333ac69c23e9d794533ee5241d6f755c359e8fe10a648f87613743d594",
        dic_sha256: "4ca3c958b0e5545910999bc246f668840bf8ede3df8e5e6790d05edd5a586c38",
        archive: archives::DE_DE,
        sources: sources::DE_DE,
    },
    LibreOfficeDictionary {
        locale: "hu_HU",
        aff_path: "hu_HU/hu_HU.aff",
        dic_path: "hu_HU/hu_HU.dic",
        license_notice_path: "hu_HU/README_hu_HU.txt",
        license_spdx_expression: "MPL-2.0 OR LGPL-3.0-or-later",
        license_label: "MPL-2.0 OR LGPL-3.0-or-later (LibreOffice/hu_HU/README_hu_HU.txt)",
        requires_tolerant_import: false,
        aff_sha256: "f3a2748dd535cfde2142ab17d0f7f8e4787b03fb25a60829c69ac8d493db4802",
        dic_sha256: "97293d670ad4a3b8e7eebef7e25c6e8e939b914c64b6b4672b2bf416b768f990",
        archive: archives::HU_HU,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "es_ES",
        aff_path: "es/es_ES.aff",
        dic_path: "es/es_ES.dic",
        license_notice_path: "es/LICENSE.md",
        license_spdx_expression: "GPL-3.0-or-later OR LGPL-3.0-or-later OR MPL-1.1",
        license_label: "Locale-specific notice in LibreOffice/es/LICENSE.md",
        requires_tolerant_import: false,
        aff_sha256: "e73a9bf8e1383f4986a5dc9e2fbed49371c0c61f511c626d15586bd433c1cad9",
        dic_sha256: "6975dddec3d5d2c676069537bc67b4b5f786c65c5d4cf6703a82acf779ac9ec1",
        archive: archives::ES_ES,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "fr_FR",
        aff_path: "fr_FR/dictionaries/fr.aff",
        dic_path: "fr_FR/dictionaries/fr.dic",
        license_notice_path: "fr_FR/dictionaries/README_dict_fr.txt",
        license_spdx_expression: "MPL-2.0",
        license_label: "Locale-specific notice in LibreOffice/fr_FR/dictionaries/README_dict_fr.txt",
        requires_tolerant_import: false,
        aff_sha256: "c176610cd5dc4846806a65ddd029f422d87978bf58f224aa44222662a16a2de5",
        dic_sha256: "b78a868e31dd6e373b6c3217969afb898a9acde828a5e7ef97308da42218c88c",
        archive: archives::FR_FR,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "it_IT",
        aff_path: "it_IT/it_IT.aff",
        dic_path: "it_IT/it_IT.dic",
        license_notice_path: "it_IT/README_it_IT.txt",
        license_spdx_expression: "GPL-3.0-only",
        license_label: "Locale-specific notice in LibreOffice/it_IT/README_it_IT.txt",
        requires_tolerant_import: false,
        aff_sha256: "951afaa19272f13555b8823e8bcf9ccf78f8fe1a07835bdfb912ab3e4d537c2b",
        dic_sha256: "bae1e3501dcd2a923669592493b3fde6c02aae7c7aab83bf5e5b49077e73dd64",
        archive: archives::IT_IT,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "pt_BR",
        aff_path: "pt_BR/pt_BR.aff",
        dic_path: "pt_BR/pt_BR.dic",
        license_notice_path: "pt_BR/README_pt_BR.txt",
        license_spdx_expression: "LGPL-3.0-only OR MPL-1.1",
        license_label: "Locale-specific notice in LibreOffice/pt_BR/README_pt_BR.txt",
        requires_tolerant_import: false,
        aff_sha256: "21d8ad2a769a60e17e2b5ea4ef11d4d593a58b9e2a82d642ef82d6a4c5523865",
        dic_sha256: "a38bfb26b68ece2834e79fe83e48d5792652970ace12db89d1b9674bf9933183",
        archive: archives::PT_BR,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "pt_PT",
        aff_path: "pt_PT/pt_PT.aff",
        dic_path: "pt_PT/pt_PT.dic",
        license_notice_path: "pt_PT/LICENSES.txt",
        license_spdx_expression: "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1",
        license_label: "Locale-specific notice in LibreOffice/pt_PT/LICENSES.txt",
        requires_tolerant_import: false,
        aff_sha256: "975a209fcc892cb382fa5f34a28c391a39668661ce373ae071287809c5fcae24",
        dic_sha256: "e29ba2d7aa8a2ad43e9cb46ac6473064b661545c87002aea90e18899d98d3cc9",
        archive: archives::PT_PT,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "nl_NL",
        aff_path: "nl_NL/nl_NL.aff",
        dic_path: "nl_NL/nl_NL.dic",
        license_notice_path: "nl_NL/LICENSE.txt",
        license_spdx_expression: "BSD-3-Clause OR CC-BY-3.0",
        license_label: "Locale-specific notice in LibreOffice/nl_NL/LICENSE.txt",
        requires_tolerant_import: false,
        aff_sha256: "f0233d4f721f4661cf5f4d05ed2739549322bf3b6b66764b55a38257e1e16e6f",
        dic_sha256: "bc28af45307700a9927ad5719184da44dfd7eed4f707b8c1477f6d8a21b586a6",
        archive: archives::NL_NL,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "pl_PL",
        aff_path: "pl_PL/pl_PL.aff",
        dic_path: "pl_PL/pl_PL.dic",
        license_notice_path: "pl_PL/README_pl_PL.txt",
        license_spdx_expression: "GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1 OR Apache-2.0 OR CC-BY-4.0",
        license_label: "Locale-specific notice in LibreOffice/pl_PL/README_pl_PL.txt",
        requires_tolerant_import: false,
        aff_sha256: "82973651651aa930335c865b339b98db376ca3dbf3a661b70b9eeb71fdf41dca",
        dic_sha256: "c0848440599eb88e5aca500418d5f389e562ec2c157b63dbe39d354658ffba49",
        archive: archives::PL_PL,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "ru_RU",
        aff_path: "ru_RU/ru_RU.aff",
        dic_path: "ru_RU/ru_RU.dic",
        license_notice_path: "ru_RU/README_ru_RU.txt",
        license_spdx_expression: "BSD-3-Clause",
        license_label: "Locale-specific notice in LibreOffice/ru_RU/README_ru_RU.txt",
        requires_tolerant_import: false,
        aff_sha256: "38ce7d4af78e211e9bafe4bf7e3d6a2c420591136cb738ec6648f8fdf6524cd7",
        dic_sha256: "f6047416a0204adbecf3a451b874ec8a97ee37e2cbc714466ef04d8dbcc0d6fc",
        archive: archives::RU_RU,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "tr_TR",
        aff_path: "tr_TR/tr_TR.aff",
        dic_path: "tr_TR/tr_TR.dic",
        license_notice_path: "tr_TR/LICENSE",
        license_spdx_expression: "MPL-2.0",
        license_label: "Locale-specific notice in LibreOffice/tr_TR/LICENSE",
        requires_tolerant_import: false,
        aff_sha256: "a04a227b2ee45574000b876a1afa982e3436d49ebb97a7a796ddc5ec0cc8191b",
        dic_sha256: "48e5352c5770956b24f355265aef7649b25bcb4d933c0b254ea8b419c241f4bd",
        archive: archives::TR_TR,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "ar",
        aff_path: "ar/ar.aff",
        dic_path: "ar/ar.dic",
        license_notice_path: "ar/COPYING.txt",
        license_spdx_expression: "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1",
        license_label: "Locale-specific notice in LibreOffice/ar/COPYING.txt",
        requires_tolerant_import: false,
        aff_sha256: "cec30b8621001e49618feb05aec1984c5fcfbf7d2ec309901d5cbf66585217a3",
        dic_sha256: "2a3e5367f61c1583734db9d66734f5603e6be5c2d227cf5c5cd7e4ca586e34fe",
        archive: archives::AR,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "uk_UA",
        aff_path: "uk_UA/uk_UA.aff",
        dic_path: "uk_UA/uk_UA.dic",
        license_notice_path: "uk_UA/README_uk_UA.txt",
        license_spdx_expression: "MPL-1.1",
        license_label: "Locale-specific notice in LibreOffice/uk_UA/README_uk_UA.txt",
        requires_tolerant_import: false,
        aff_sha256: "2219dd15e9802adebc45722c60943b1472640260491af38dd3e43b07e75585e6",
        dic_sha256: "2e5a9e67be63bdb089b3459addb5d71113319d13768e277bcae20f3cc1ad5a93",
        archive: archives::UK_UA,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "sv_SE",
        aff_path: "sv_SE/dictionaries/sv_SE.aff",
        dic_path: "sv_SE/dictionaries/sv_SE.dic",
        license_notice_path: "sv_SE/LICENSE_sv_SE.txt",
        license_spdx_expression: "LGPL-3.0-only",
        license_label: "Locale-specific notice in LibreOffice/sv_SE/LICENSE_sv_SE.txt",
        requires_tolerant_import: false,
        aff_sha256: "b721c9d44bee912feb182b601a1bc2ae3e7dffef660f4130cf2751867488a9dd",
        dic_sha256: "384a2126eff333f5f6f9790ae892554546f53948d2988c600397cb5ad6ce66e8",
        archive: archives::SV_SE,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "id_ID",
        aff_path: "id/id_ID.aff",
        dic_path: "id/id_ID.dic",
        license_notice_path: "id/LICENSE-dict",
        license_spdx_expression: "LGPL-3.0-only",
        license_label: "Locale-specific notice in LibreOffice/id/LICENSE-dict",
        requires_tolerant_import: false,
        aff_sha256: "c625d5b237a489c452cf1f9c666600103e8093667dff89e7030a24217995dc79",
        dic_sha256: "775ff17a52801f3d2ee80120952fb44cc9bac6c3cf61740de775e439851a5803",
        archive: archives::ID_ID,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "hi_IN",
        aff_path: "hi_IN/hi_IN.aff",
        dic_path: "hi_IN/hi_IN.dic",
        license_notice_path: "hi_IN/COPYING",
        license_spdx_expression: "GPL-2.0-only",
        license_label: "Locale-specific notice in LibreOffice/hi_IN/COPYING",
        requires_tolerant_import: false,
        aff_sha256: "3ab96772dc3d1cdbec4141798efb8b7a091b92c9acbeb5dfd3c4998a5c508302",
        dic_sha256: "1e01f962a02638ef73e3f8de3c44bfd854f7059d31c9fa96cff0b73a2840f9d9",
        archive: archives::HI_IN,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "bn_BD",
        aff_path: "bn_BD/bn_BD.aff",
        dic_path: "bn_BD/bn_BD.dic",
        license_notice_path: "bn_BD/COPYING",
        license_spdx_expression: "GPL-2.0-only",
        license_label: "Locale-specific notice in LibreOffice/bn_BD/COPYING",
        requires_tolerant_import: true,
        aff_sha256: "6beeacefab0f691cb415c9ab8de227091a3be65510c3d8c0479513b261e61b97",
        dic_sha256: "cfc78b361861a726d22f0654d7c4e0b47f843c4a9e8b605c4c99e91ea683e116",
        archive: archives::BN_BD,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "cs_CZ",
        aff_path: "cs_CZ/cs_CZ.aff",
        dic_path: "cs_CZ/cs_CZ.dic",
        license_notice_path: "cs_CZ/README_cs.txt",
        license_spdx_expression: "GPL-2.0-only",
        license_label: "Locale-specific notice in LibreOffice/cs_CZ/README_cs.txt",
        requires_tolerant_import: false,
        aff_sha256: "7ecb20620ecd46ebd9c36f3f33e69dd4eda385cba5b2bb4e6bc396d910e297f7",
        dic_sha256: "d8e8c88c006fdae72dac8c85df11b0c99a773e05a4ab0fcbe92244876668ca74",
        archive: archives::CS_CZ,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "el_GR",
        aff_path: "el_GR/el_GR.aff",
        dic_path: "el_GR/el_GR.dic",
        license_notice_path: "el_GR/README_el_GR.txt",
        license_spdx_expression: "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1",
        license_label: "Locale-specific notice in LibreOffice/el_GR/README_el_GR.txt",
        requires_tolerant_import: false,
        aff_sha256: "868dfe13ad7d34251915a745e44d38542831463d56e60732ba3a5bc1dcca582a",
        dic_sha256: "e5b9b9c2cf05bbc59e03fe302b462dae85968f822f4fc219a8ed2879d6943720",
        archive: archives::EL_GR,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "fa_IR",
        aff_path: "fa_IR/fa-IR.aff",
        dic_path: "fa_IR/fa-IR.dic",
        license_notice_path: "fa_IR/LICENSE",
        license_spdx_expression: "Apache-2.0",
        license_label: "Locale-specific notice in LibreOffice/fa_IR/LICENSE",
        requires_tolerant_import: false,
        aff_sha256: "cf7cd88fa8658b9c1bae8196b34ee2ff52456f6ce7a44482c1f5063feb6d8768",
        dic_sha256: "314f31e059994f26e8016c834b14dfd10f74834b3f623a6040265b8f2a9dddab",
        archive: archives::FA_IR,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "ko_KR",
        aff_path: "ko_KR/ko_KR.aff",
        dic_path: "ko_KR/ko_KR.dic",
        license_notice_path: "ko_KR/README_ko_KR.txt",
        license_spdx_expression: "GPL-3.0-or-later",
        license_label: "Locale-specific notice in LibreOffice/ko_KR/README_ko_KR.txt",
        requires_tolerant_import: false,
        aff_sha256: "43a984d8f1e2309490b69cfde31832d217a0b31164c67661e293efc096083688",
        dic_sha256: "14117a72811ed6a083ed374ceb728b0846a689da6f4dbfe0a84d3b3bce124e80",
        archive: archives::KO_KR,
        sources: sources::KO_KR,
    },
    LibreOfficeDictionary {
        locale: "ro_RO",
        aff_path: "ro/ro_RO.aff",
        dic_path: "ro/ro_RO.dic",
        license_notice_path: "ro/README_EN.txt",
        license_spdx_expression: "GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1",
        license_label: "Locale-specific notice in LibreOffice/ro/README_EN.txt",
        requires_tolerant_import: false,
        aff_sha256: "0c83a02f0ac5202c068e60e1aef5ce99e13d7f6c92ae8e68ca8b9e06829edfd1",
        dic_sha256: "c26a9356f598a0ae89e7be650f6bdd9ba70acce66b41d7ab14c0c68639b6ed33",
        archive: archives::RO_RO,
        sources: &[],
    },
    LibreOfficeDictionary {
        locale: "vi_VN",
        aff_path: "vi/vi_VN.aff",
        dic_path: "vi/vi_VN.dic",
        license_notice_path: "vi/LICENSES-en.txt",
        license_spdx_expression: "GPL-2.0-only",
        license_label: "Locale-specific notice in LibreOffice/vi/LICENSES-en.txt",
        requires_tolerant_import: false,
        aff_sha256: "b58b31ba3cfbf1c5a3730f2cceb8652604180770020f291d2cf6c6fecc9721f4",
        dic_sha256: "21d59c8385d2ac8d708bc5dfe83b62753d7769a8b2c9c38d319ce5c57bfba0c7",
        archive: archives::VI_VN,
        sources: &[],
    },
];

/// Finds one built-in `LibreOffice` source entry by exact locale identifier.
#[must_use]
pub fn find_locale(locale: &str) -> Option<LibreOfficeDictionary> {
    LIBREOFFICE_CATALOG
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

fn file_name(path: &str) -> Result<&str, ManifestError> {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| is_safe_file_name(name))
        .ok_or_else(|| ManifestError::UnsafeFileName(path.to_owned()))
}
