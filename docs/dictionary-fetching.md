# Dictionary fetching

ferrolex contains no dictionaries. The [catalog](#catalog) offers reviewed ones from
ferrolex-words and LibreOffice as ZIP archives. You can download them yourself or let the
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
This overwrites local edits to the two dictionary files. Both new files must match
the catalog before either is written. If the update stops between files, repeat the command.

Nothing is downloaded implicitly. Checking words, tests, and builds work offline.

## By hand

Download an archive from the [catalog](#catalog) and unpack it into the directory for
your dictionaries. This is also the way for CI, where online services are not available.
For ferrolex-words, create a directory named after the locale and unpack the ZIP
there. For LibreOffice, unpack into the cache root because the ZIP already contains
the locale directory.

```sh
mkdir -p .ferrolex-dictionaries/pl_PL
unzip pl_PL.zip -d .ferrolex-dictionaries/pl_PL
ferrolex check --hunspell .ferrolex-dictionaries/pl_PL/pl_PL.aff słowami
```

Lithuanian uses `lt_LT/lt.aff` and `lt_LT/lt.dic`, the file names from LibreOffice.

Each archive includes the dictionary, the authors' notices, and license information.
The files also work with Hunspell and other programs that read this format.

## Catalog

[ferrolex-words v0.2.0](https://github.com/sebastian-software/ferrolex-words/releases/tag/v0.2.0)
supplies `cs_CZ`, `de_AT`, `de_CH`, `de_DE`, `en_GB`, `en_US`, `es_ES`, `fr_FR`,
`it_IT`, `lb_LU`, `nb_NO`, `nl_NL`, `nn_NO`, `pl_PL`, `pt_BR`, `sk_SK`, `sv_SE`,
and `tr_TR`. Report missing words for these dictionaries
[in ferrolex-words](https://github.com/sebastian-software/ferrolex-words/issues).
The other dictionaries come from [LibreOffice revision f2ff9905](https://github.com/LibreOffice/dictionaries/tree/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d).

When updating from LibreOffice, change paths ending in `de_DE_frami.aff` or
`fr.aff` to `de_DE.aff` or `fr_FR.aff`, respectively. The same applies to
`.dic` files. The old files remain in the cache.

| Locale | Language | Download | License | Notice |
| --- | --- | --- | --- | --- |
| `en_GB` | English (UK) | [en_GB.zip](https://assets.ferrolex.dev/dictionaries/en_GB/556212605dcfd542/en_GB.zip), 1.5&nbsp;MB | `LGPL-3.0-or-later AND LGPL-2.1-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/en_GB) |
| `de_CH` | German (Switzerland) | [de_CH.zip](https://assets.ferrolex.dev/dictionaries/de_CH/df08b79f081d2d53/de_CH.zip), 5.7&nbsp;MB | `GPL-2.0-only OR GPL-3.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/de_CH) |
| `de_AT` | German (Austria) | [de_AT.zip](https://assets.ferrolex.dev/dictionaries/de_AT/c7d0dba1cbb47a97/de_AT.zip), 5.7&nbsp;MB | `GPL-2.0-only OR GPL-3.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/de_AT) |
| `en_US` | English (US) | [en_US.zip](https://assets.ferrolex.dev/dictionaries/en_US/c05eda6794e8203b/en_US.zip), 562&nbsp;KB | `LicenseRef-SCOWL` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/en_US) |
| `de_DE` | German (Germany) | [de_DE.zip](https://assets.ferrolex.dev/dictionaries/de_DE/3cf5d5a352113e2b/de_DE.zip), 5.7&nbsp;MB | `GPL-2.0-only OR GPL-3.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/de_DE) |
| `hu_HU` | Hungarian | [hu_HU.zip](https://assets.ferrolex.dev/dictionaries/hu_HU/807212a6f7c83ead/hu_HU.zip), 889&nbsp;KB | `MPL-2.0 OR LGPL-3.0-or-later` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/hu_HU/README_hu_HU.txt) |
| `es_ES` | Spanish | [es_ES.zip](https://assets.ferrolex.dev/dictionaries/es_ES/7e1f509cf40d728e/es_ES.zip), 1.0&nbsp;MB | `GPL-3.0-or-later OR LGPL-3.0-or-later OR MPL-1.1+` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/es_ES) |
| `fr_FR` | French | [fr_FR.zip](https://assets.ferrolex.dev/dictionaries/fr_FR/2613415bd0d7dda6/fr_FR.zip), 1.5&nbsp;MB | `MPL-2.0` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/fr_FR) |
| `it_IT` | Italian | [it_IT.zip](https://assets.ferrolex.dev/dictionaries/it_IT/d932b31bdc0dadb1/it_IT.zip), 1.5&nbsp;MB | `GPL-3.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/it_IT) |
| `pt_BR` | Portuguese (Brazil) | [pt_BR.zip](https://assets.ferrolex.dev/dictionaries/pt_BR/5b928d1c19220d30/pt_BR.zip), 764&nbsp;KB | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/pt_BR) |
| `pt_PT` | Portuguese (Portugal) | [pt_PT.zip](https://assets.ferrolex.dev/dictionaries/pt_PT/85c236e62493fa65/pt_PT.zip), 257&nbsp;KB | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/pt_PT/LICENSES.txt) |
| `nl_NL` | Dutch | [nl_NL.zip](https://assets.ferrolex.dev/dictionaries/nl_NL/2b3740858ba96e2a/nl_NL.zip), 2.7&nbsp;MB | `BSD-3-Clause OR CC-BY-3.0` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/nl_NL) |
| `pl_PL` | Polish | [pl_PL.zip](https://assets.ferrolex.dev/dictionaries/pl_PL/e4eef68701e94a82/pl_PL.zip), 6.1&nbsp;MB | `Apache-2.0 OR CC-BY-4.0 OR MPL-1.1 OR LGPL-2.1-only OR GPL-2.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/pl_PL) |
| `ru_RU` | Russian | [ru_RU.zip](https://assets.ferrolex.dev/dictionaries/ru_RU/1d39d941bec73514/ru_RU.zip), 604&nbsp;KB | `BSD-3-Clause` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/ru_RU/README_ru_RU.txt) |
| `tr_TR` | Turkish | [tr_TR.zip](https://assets.ferrolex.dev/dictionaries/tr_TR/102e35e4434a941a/tr_TR.zip), 38.5&nbsp;MB | `MPL-2.0` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/tr_TR) |
| `ar` | Arabic | [ar.zip](https://assets.ferrolex.dev/dictionaries/ar/2ea0c6d2decd07bd/ar.zip), 1.6&nbsp;MB | `GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/ar/COPYING.txt) |
| `uk_UA` | Ukrainian | [uk_UA.zip](https://assets.ferrolex.dev/dictionaries/uk_UA/2baa4b1e70e0f8d4/uk_UA.zip), 1.6&nbsp;MB | `MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/uk_UA/README_uk_UA.txt) |
| `id_ID` | Indonesian | [id_ID.zip](https://assets.ferrolex.dev/dictionaries/id_ID/04520ad8252f4ab6/id_ID.zip), 205&nbsp;KB | `LGPL-3.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/id/LICENSE-dict) |
| `hi_IN` | Hindi | [hi_IN.zip](https://assets.ferrolex.dev/dictionaries/hi_IN/7cfe70a328b77143/hi_IN.zip), 1.3&nbsp;MB | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/hi_IN/COPYING) |
| `bn_BD` | Bengali | [bn_BD.zip](https://assets.ferrolex.dev/dictionaries/bn_BD/b28638372bed1714/bn_BD.zip), 441&nbsp;KB | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/bn_BD/COPYING) |
| `cs_CZ` | Czech | [cs_CZ.zip](https://assets.ferrolex.dev/dictionaries/cs_CZ/a807cfc15a9f3cc6/cs_CZ.zip), 3.9&nbsp;MB | `GPL-2.0-only` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/cs_CZ) |
| `da_DK` | Danish | [da_DK.zip](https://assets.ferrolex.dev/dictionaries/da_DK/8c8d952711128b49/da_DK.zip), 938&nbsp;KB | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/da_DK/README_da_DK.txt) |
| `el_GR` | Greek | [el_GR.zip](https://assets.ferrolex.dev/dictionaries/el_GR/98140511694725fb/el_GR.zip), 2.2&nbsp;MB | `GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/el_GR/README_el_GR.txt) |
| `fa_IR` | Persian | [fa_IR.zip](https://assets.ferrolex.dev/dictionaries/fa_IR/0ce28b9bfd0022d9/fa_IR.zip), 373&nbsp;KB | `Apache-2.0` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/fa_IR/LICENSE) |
| `ko_KR` | Korean | [ko_KR.zip](https://assets.ferrolex.dev/dictionaries/ko_KR/9e5b78585e9fd2e8/ko_KR.zip), 868&nbsp;KB | `GPL-3.0-or-later` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/ko_KR/README_ko_KR.txt) |
| `ro_RO` | Romanian | [ro_RO.zip](https://assets.ferrolex.dev/dictionaries/ro_RO/f6b34c4f70038a92/ro_RO.zip), 621&nbsp;KB | `GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/ro/README_EN.txt) |
| `vi_VN` | Vietnamese | [vi_VN.zip](https://assets.ferrolex.dev/dictionaries/vi_VN/081187198c36cb33/vi_VN.zip), 25&nbsp;KB | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/vi/LICENSES-en.txt) |
| `lb_LU` | Luxembourgish | [lb_LU.zip](https://assets.ferrolex.dev/dictionaries/lb_LU/de340cc0e4b90afb/lb_LU.zip), 3.8&nbsp;MB | `EUPL-1.1` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/lb_LU) |
| `nb_NO` | Norwegian Bokmål | [nb_NO.zip](https://assets.ferrolex.dev/dictionaries/nb_NO/6f4acc90fd19cfe6/nb_NO.zip), 9.4&nbsp;MB | `GPL-2.0-only AND CC-BY-4.0 AND LicenseRef-CLARIN-PUB-BY` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/nb_NO) |
| `nn_NO` | Norwegian Nynorsk | [nn_NO.zip](https://assets.ferrolex.dev/dictionaries/nn_NO/edcd92b17fe0bd65/nn_NO.zip), 6.5&nbsp;MB | `GPL-2.0-only AND CC-BY-4.0 AND LicenseRef-CLARIN-PUB-BY` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/nn_NO) |
| `sk_SK` | Slovak | [sk_SK.zip](https://assets.ferrolex.dev/dictionaries/sk_SK/7999f695166a269a/sk_SK.zip), 3.7&nbsp;MB | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/sk_SK) |
| `sv_SE` | Swedish | [sv_SE.zip](https://assets.ferrolex.dev/dictionaries/sv_SE/7616276643090c0b/sv_SE.zip), 11.5&nbsp;MB | `CC-BY-4.0` | [notice](https://github.com/sebastian-software/ferrolex-words/tree/v0.2.0/languages/sv_SE) |
| `bg_BG` | Bulgarian | [bg_BG.zip](https://assets.ferrolex.dev/dictionaries/bg_BG/990d4e272852cca7/bg_BG.zip), 311&nbsp;KB | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/bg_BG/COPYING) |
| `hr_HR` | Croatian | [hr_HR.zip](https://assets.ferrolex.dev/dictionaries/hr_HR/0dc108ffc0e2503a/hr_HR.zip), 249&nbsp;KB | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/hr_HR/README_hr_HR.txt) |
| `lt_LT` | Lithuanian | [lt_LT.zip](https://assets.ferrolex.dev/dictionaries/lt_LT/5cd2869ba3a774ba/lt_LT.zip), 331&nbsp;KB | `BSD-3-Clause` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/lt_LT/COPYING) |
| `lv_LV` | Latvian | [lv_LV.zip](https://assets.ferrolex.dev/dictionaries/lv_LV/cfc0cf5d2df0d3ea/lv_LV.zip), 374&nbsp;KB | `LGPL-2.1-or-later` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/lv_LV/README_lv_LV.txt) |
| `sl_SI` | Slovenian | [sl_SI.zip](https://assets.ferrolex.dev/dictionaries/sl_SI/83bba5c1aa655ae0/sl_SI.zip), 1.2&nbsp;MB | `LGPL-2.1-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/sl_SI/README_sl_SI.txt) |

### Source files

All three German ZIPs include the original igerman98 and frami source archives.
For Korean, download the source archive separately.

- `ko_KR`: [hunspell-dict-ko-0.7.94.tar.gz](https://assets.ferrolex.dev/dictionaries/ko_KR/8c80596ad5108448/hunspell-dict-ko-0.7.94.tar.gz), 16.0&nbsp;MB

### Licenses

The license expressions were reviewed for the exact files. They are no legal advice.
`OR` means that you can choose one of the licenses. `AND` means both apply.
The US English archive describes `LicenseRef-SCOWL` in `README_en_US.txt`.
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
- Finnish and Urdu: the collection has no dictionaries for them.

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
- A file that is already in the cache and has the right checksum is used without a
  download. A file with other content stops the command unless you use `install --replace`. The command also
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
