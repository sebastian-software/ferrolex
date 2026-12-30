# Dictionary fetching

ferrolex contains no dictionaries. The [catalog](#catalog) offers reviewed ones from
ferrolex-words as ZIP archives. You can download them yourself or let the
command-line tool do it. Hunspell dictionaries from other places work as well.

## With the command line

ferrolex downloads a dictionary into a directory that you choose:

```sh
ferrolex dictionary list
ferrolex dictionary install pl_PL --cache .ferrolex-dictionaries
ferrolex check --hunspell .ferrolex-dictionaries/pl_PL/pl_PL.aff słowami
```

`install` downloads the archive of the dictionary, verifies it, and loads the dictionary once
to make sure that it works. `fetch` does the same without loading it. Both print the paths
of the files, the license, and the addresses of the license notice and the
[source files](#source-files).

Downloads are one of the [online services](online-services.md), which are off until you turn
them on. ferrolex asks for that when you download a dictionary on a terminal for the first
time. Without online services, both commands only accept files that are already there, and
otherwise print the address of the archive.

To update an installed dictionary, run
`ferrolex dictionary install pl_PL --cache .ferrolex-dictionaries --replace`.
This downloads the archive again even if the dictionary files match. It can overwrite
local edits to the dictionary and its [ranking files](suggestions.md#dictionary-bundles-with-learned-ranking).
Both new dictionary files must match
the catalog before either is written. If the update stops between files, repeat the command.

Nothing is downloaded implicitly. Checking words, tests, and builds work offline.

## By hand

Download an archive from the [catalog](#catalog) and unpack it into the directory for
your dictionaries. This is also the way for CI, where online services are not available.
Create a directory named after the locale and unpack the ZIP there.

```sh
mkdir -p .ferrolex-dictionaries/pl_PL
unzip pl_PL.zip -d .ferrolex-dictionaries/pl_PL
ferrolex check --hunspell .ferrolex-dictionaries/pl_PL/pl_PL.aff słowami
```

Each archive includes the dictionary, the authors' notices, and license information.
The files also work with Hunspell and other programs that read this format.

## Catalog

[ferrolex-words v0.6.0](https://github.com/sebastian-software/ferrolex-words/releases/tag/v0.6.0)
supplies all 39 dictionaries. [Report missing words there](https://github.com/sebastian-software/ferrolex-words/issues).
When upgrading, use `<locale>/<locale>.aff` and `<locale>/<locale>.dic`, including
`lt_LT/lt_LT.aff` and `lt_LT/lt_LT.dic`. Old files remain in the cache.

| Locale | Language | Download | License | Notice |
| --- | --- | --- | --- | --- |
| `en_GB` | English (UK) | [en_GB.zip](https://assets.ferrolex.dev/dictionaries/en_GB/556212605dcfd542/en_GB.zip), 1.5&nbsp;MB | `LGPL-3.0-or-later AND LGPL-2.1-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/en_GB) |
| `de_CH` | German (Switzerland) | [de_CH.zip](https://assets.ferrolex.dev/dictionaries/de_CH/b8cf54ed40409254/de_CH.zip), 5.7&nbsp;MB | `GPL-2.0-only OR GPL-3.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/de_CH) |
| `de_AT` | German (Austria) | [de_AT.zip](https://assets.ferrolex.dev/dictionaries/de_AT/47be31e847c286f6/de_AT.zip), 9.9&nbsp;MB | `GPL-2.0-only OR GPL-3.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/de_AT) |
| `en_US` | English (US) | [en_US.zip](https://assets.ferrolex.dev/dictionaries/en_US/2c58614ed2038e15/en_US.zip), 6.3&nbsp;MB | `LicenseRef-SCOWL` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/en_US) |
| `de_DE` | German (Germany) | [de_DE.zip](https://assets.ferrolex.dev/dictionaries/de_DE/a16ba1a8f1daae4d/de_DE.zip), 9.9&nbsp;MB | `GPL-2.0-only OR GPL-3.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/de_DE) |
| `hu_HU` | Hungarian | [hu_HU.zip](https://assets.ferrolex.dev/dictionaries/hu_HU/18349d1edd592976/hu_HU.zip), 4.2&nbsp;MB | `MPL-2.0 OR LGPL-3.0-or-later` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/hu_HU) |
| `es_ES` | Spanish | [es_ES.zip](https://assets.ferrolex.dev/dictionaries/es_ES/c29855a2e42b1e54/es_ES.zip), 1.6&nbsp;MB | `GPL-3.0-or-later OR LGPL-3.0-or-later OR MPL-1.1+` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/es_ES) |
| `fr_FR` | French | [fr_FR.zip](https://assets.ferrolex.dev/dictionaries/fr_FR/b166c1936ff497e5/fr_FR.zip), 2.2&nbsp;MB | `MPL-2.0` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/fr_FR) |
| `it_IT` | Italian | [it_IT.zip](https://assets.ferrolex.dev/dictionaries/it_IT/7db769e3b034bc56/it_IT.zip), 1.5&nbsp;MB | `GPL-3.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/it_IT) |
| `pt_BR` | Portuguese (Brazil) | [pt_BR.zip](https://assets.ferrolex.dev/dictionaries/pt_BR/5b928d1c19220d30/pt_BR.zip), 764&nbsp;KB | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/pt_BR) |
| `pt_PT` | Portuguese (Portugal) | [pt_PT.zip](https://assets.ferrolex.dev/dictionaries/pt_PT/67c3933424b59718/pt_PT.zip), 1.7&nbsp;MB | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/pt_PT) |
| `nl_NL` | Dutch | [nl_NL.zip](https://assets.ferrolex.dev/dictionaries/nl_NL/3c023c0b24983d09/nl_NL.zip), 2.7&nbsp;MB | `BSD-3-Clause OR CC-BY-3.0` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/nl_NL) |
| `pl_PL` | Polish | [pl_PL.zip](https://assets.ferrolex.dev/dictionaries/pl_PL/ed2a698cd3baa76d/pl_PL.zip), 6.5&nbsp;MB | `Apache-2.0 OR CC-BY-4.0 OR MPL-1.1 OR LGPL-2.1-only OR GPL-2.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/pl_PL) |
| `ru_RU` | Russian | [ru_RU.zip](https://assets.ferrolex.dev/dictionaries/ru_RU/8bd334292cbb2b73/ru_RU.zip), 5.6&nbsp;MB | `BSD-3-Clause` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/ru_RU) |
| `tr_TR` | Turkish | [tr_TR.zip](https://assets.ferrolex.dev/dictionaries/tr_TR/1991823a95bb248a/tr_TR.zip), 39.6&nbsp;MB | `MPL-2.0` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/tr_TR) |
| `ar` | Arabic | [ar.zip](https://assets.ferrolex.dev/dictionaries/ar/94362254a4a06821/ar.zip), 7.4&nbsp;MB | `GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/ar) |
| `uk_UA` | Ukrainian | [uk_UA.zip](https://assets.ferrolex.dev/dictionaries/uk_UA/2e48c5c3c5545c41/uk_UA.zip), 9.2&nbsp;MB | `MPL-1.1` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/uk_UA) |
| `id_ID` | Indonesian | [id_ID.zip](https://assets.ferrolex.dev/dictionaries/id_ID/61127a24c47d1273/id_ID.zip), 526&nbsp;KB | `LGPL-3.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/id_ID) |
| `hi_IN` | Hindi | [hi_IN.zip](https://assets.ferrolex.dev/dictionaries/hi_IN/ad6a86139a8d0add/hi_IN.zip), 5.1&nbsp;MB | `GPL-2.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/hi_IN) |
| `bn_BD` | Bengali | [bn_BD.zip](https://assets.ferrolex.dev/dictionaries/bn_BD/0172a0b873984ac2/bn_BD.zip), 2.4&nbsp;MB | `GPL-2.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/bn_BD) |
| `cs_CZ` | Czech | [cs_CZ.zip](https://assets.ferrolex.dev/dictionaries/cs_CZ/a807cfc15a9f3cc6/cs_CZ.zip), 3.9&nbsp;MB | `GPL-2.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/cs_CZ) |
| `da_DK` | Danish | [da_DK.zip](https://assets.ferrolex.dev/dictionaries/da_DK/e92804c2851e5686/da_DK.zip), 4.0&nbsp;MB | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/da_DK) |
| `el_GR` | Greek | [el_GR.zip](https://assets.ferrolex.dev/dictionaries/el_GR/14554d1803572188/el_GR.zip), 19.5&nbsp;MB | `GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/el_GR) |
| `fa_IR` | Persian | [fa_IR.zip](https://assets.ferrolex.dev/dictionaries/fa_IR/1e042dcce32a4a01/fa_IR.zip), 2.6&nbsp;MB | `Apache-2.0` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/fa_IR) |
| `ko_KR` | Korean | [ko_KR.zip](https://assets.ferrolex.dev/dictionaries/ko_KR/33b4f243ba2ed6fa/ko_KR.zip), 30.0&nbsp;MB | `GPL-3.0-or-later` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/ko_KR) |
| `ro_RO` | Romanian | [ro_RO.zip](https://assets.ferrolex.dev/dictionaries/ro_RO/cd6d4fca4ed69a65/ro_RO.zip), 2.3&nbsp;MB | `GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/ro_RO) |
| `vi_VN` | Vietnamese | [vi_VN.zip](https://assets.ferrolex.dev/dictionaries/vi_VN/c3fa41834d538402/vi_VN.zip), 62&nbsp;KB | `GPL-2.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/vi_VN) |
| `lb_LU` | Luxembourgish | [lb_LU.zip](https://assets.ferrolex.dev/dictionaries/lb_LU/de340cc0e4b90afb/lb_LU.zip), 3.8&nbsp;MB | `EUPL-1.1` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/lb_LU) |
| `nb_NO` | Norwegian Bokmål | [nb_NO.zip](https://assets.ferrolex.dev/dictionaries/nb_NO/930379fec044dd69/nb_NO.zip), 9.4&nbsp;MB | `GPL-2.0-only AND CC-BY-4.0 AND LicenseRef-CLARIN-PUB-BY` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/nb_NO) |
| `nn_NO` | Norwegian Nynorsk | [nn_NO.zip](https://assets.ferrolex.dev/dictionaries/nn_NO/edcd92b17fe0bd65/nn_NO.zip), 6.5&nbsp;MB | `GPL-2.0-only AND CC-BY-4.0 AND LicenseRef-CLARIN-PUB-BY` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/nn_NO) |
| `sk_SK` | Slovak | [sk_SK.zip](https://assets.ferrolex.dev/dictionaries/sk_SK/7999f695166a269a/sk_SK.zip), 3.7&nbsp;MB | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/sk_SK) |
| `sv_SE` | Swedish | [sv_SE.zip](https://assets.ferrolex.dev/dictionaries/sv_SE/2ce0d66df20acced/sv_SE.zip), 11.5&nbsp;MB | `CC-BY-4.0` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/sv_SE) |
| `bg_BG` | Bulgarian | [bg_BG.zip](https://assets.ferrolex.dev/dictionaries/bg_BG/096967941e469c3e/bg_BG.zip), 1.7&nbsp;MB | `GPL-2.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/bg_BG) |
| `hr_HR` | Croatian | [hr_HR.zip](https://assets.ferrolex.dev/dictionaries/hr_HR/11f89496c44d5ad3/hr_HR.zip), 900&nbsp;KB | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/hr_HR) |
| `lt_LT` | Lithuanian | [lt_LT.zip](https://assets.ferrolex.dev/dictionaries/lt_LT/4490fdaa37de93fd/lt_LT.zip), 1.3&nbsp;MB | `BSD-3-Clause` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/lt_LT) |
| `lv_LV` | Latvian | [lv_LV.zip](https://assets.ferrolex.dev/dictionaries/lv_LV/ed85683cd7a26c89/lv_LV.zip), 2.0&nbsp;MB | `LGPL-2.1-or-later` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/lv_LV) |
| `sl_SI` | Slovenian | [sl_SI.zip](https://assets.ferrolex.dev/dictionaries/sl_SI/b9a50abdb72ea3d2/sl_SI.zip), 3.1&nbsp;MB | `LGPL-2.1-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/sl_SI) |
| `et_EE` | Estonian | [et_EE.zip](https://assets.ferrolex.dev/dictionaries/et_EE/5911e61cee3cb5cf/et_EE.zip), 4.8&nbsp;MB | `LGPL-2.1-only AND LicenseRef-EKI` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/et_EE) |
| `fi_FI` | Finnish | [fi_FI.zip](https://assets.ferrolex.dev/dictionaries/fi_FI/49e0b79c9d28f72a/fi_FI.zip), 15.7&nbsp;MB | `CC0-1.0` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages/fi_FI) |

### Source files

All three German ZIPs include the original igerman98 and frami source archives.
The Korean ZIP includes its source archive, also available separately.

- `ko_KR`: [hunspell-dict-ko-0.7.94.tar.gz](https://assets.ferrolex.dev/dictionaries/ko_KR/8c80596ad5108448/hunspell-dict-ko-0.7.94.tar.gz), 16.0&nbsp;MB

### Licenses

The license expressions were reviewed for the exact files. They are no legal advice.
`OR` means that you can choose one of the licenses. `AND` means both apply.
The US English archive describes `LicenseRef-SCOWL` in `README_en_US.txt`.
The Estonian archive includes the EKI agreement in `README_et_EE.txt`.
Both Norwegian archives include `CLARIN-PUB-BY.html` for `LicenseRef-CLARIN-PUB-BY`.
If you pass a dictionary on, you have to comply with its license. The license of
ferrolex does not cover it.

### Languages

[Compatibility](compatibility.md) shows how well each dictionary works. The Bengali one
is slightly malformed. `install` takes care of that; other commands need `--tolerant`.

Swedish uses [SALDO’s morphology](https://doi.org/10.23695/agcm-ny22). It recognizes
listed compounds but cannot infer new ones.

The catalog covers the 20 languages that
[most websites use](https://w3techs.com/technologies/overview/content_language), except for
Chinese and Japanese. These languages are missing:

- Chinese and Japanese: ferrolex cannot split texts without spaces into words.
- Telugu: the dictionary rejects more than half of the words in correct texts.
- Urdu: the catalog has no Urdu dictionary.

## Guarantees

For the archives:

- An address always gives the same file. A new archive gets a new address, and the old one
  stays available.
- The catalog has the SHA-256 checksum of every archive. In Rust, use
  `dictionaries::find_locale("de_DE")` with `archive()` and `sources()`.

For downloads with the command line:

- Only `https://` addresses from the catalog are used, and redirects are refused.
- An archive must have the SHA-256 checksum from the catalog before it is unpacked, and
  each file before it is written.
- Unless you request `--replace`, matching dictionary files are reused without a download. A file with other content stops the command unless you use `install --replace`. The command also
  fails if the file or the directory of the dictionary is a link.
- Each file is written completely or not at all, also when several processes install the
  same dictionary at the same time. If the command fails, one of the two files can already
  be there. The next run uses it.
- A dictionary is never updated by itself.
- A download may take 60 seconds. After that, it fails and names the address.

## Rust API

`CatalogDictionary::aff_url()` and `dic_url()` now return `Option<String>`.
For ferrolex-words, both return `None` because upstream publishes the files together.
Use `archive().url()` for the verified mirror and `upstream_archive_url()` for provenance.

Neither the `ferrolex` crate nor the [Node.js package](bindings.md) downloads anything. Get
the files in one of the two ways above, and load them:

```rust,no_run
use ferrolex::dictionaries::find_locale;
use ferrolex::{catalog_import_options, import_with_options};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = find_locale("de_DE").ok_or("de_DE is not in the catalog")?;
let affix = std::fs::read(".ferrolex-dictionaries/de_DE/de_DE.aff")?;
let words = std::fs::read(".ferrolex-dictionaries/de_DE/de_DE.dic")?;
let dictionary = import_with_options(&affix, &words, catalog_import_options(source))?;
assert!(dictionary.contains("Haustür"));
# Ok(())
# }
```

`catalog_import_options` returns the options that a dictionary needs. They only differ
from the default for Bengali.

If your program gets the files in another way, `DictionaryCache` compares them with the
checksums of the catalog and stores them with the same guarantees. It also finds the
dictionaries that are already in its directory.
