# Dictionary fetching

ferrolex contains no dictionaries. It can download reviewed ones from the collection of
LibreOffice into a directory that you choose:

```sh
ferrolex dictionary list
ferrolex dictionary install pl_PL --cache .ferrolex-dictionaries
ferrolex check --hunspell .ferrolex-dictionaries/pl_PL/pl_PL.aff słowami
```

`install` downloads the dictionary, verifies it, and loads it once to make sure that it
works. `fetch` does the same without loading it. Both print the paths of the files, the
license, and the address of the license notice.

Nothing is downloaded implicitly. Checking words, tests, and builds work offline.

## Catalog

All files come from revision
[`f2ff9905`](https://github.com/LibreOffice/dictionaries/tree/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d)
of LibreOffice/dictionaries. A new revision is a reviewed change in a release of
ferrolex.

| Locale | Language | Affix file in the collection | License | Notice |
| --- | --- | --- | --- | --- |
| `en_US` | English (US) | `en/en_US.aff` | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/en/license.txt) |
| `de_DE` | German | `de/de_DE_frami.aff` | `GPL-2.0-only OR GPL-3.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/de/README_de_DE_frami.txt) |
| `hu_HU` | Hungarian | `hu_HU/hu_HU.aff` | `MPL-2.0-or-later OR LGPL-3.0-or-later` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/hu_HU/README_hu_HU.txt) |
| `es_ES` | Spanish | `es/es_ES.aff` | `GPL-3.0-or-later OR LGPL-3.0-or-later OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/es/LICENSE.md) |
| `fr_FR` | French | `fr_FR/dictionaries/fr.aff` | `MPL-2.0` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/fr_FR/dictionaries/README_dict_fr.txt) |
| `it_IT` | Italian | `it_IT/it_IT.aff` | `GPL-3.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/it_IT/README_it_IT.txt) |
| `pt_BR` | Portuguese (Brazil) | `pt_BR/pt_BR.aff` | `LGPL-3.0-only OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/pt_BR/README_pt_BR.txt) |
| `pt_PT` | Portuguese (Portugal) | `pt_PT/pt_PT.aff` | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/pt_PT/LICENSES.txt) |
| `nl_NL` | Dutch | `nl_NL/nl_NL.aff` | `BSD-3-Clause OR CC-BY-3.0` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/nl_NL/LICENSE.txt) |
| `pl_PL` | Polish | `pl_PL/pl_PL.aff` | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1 OR Apache-2.0 OR CC-BY-4.0` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/pl_PL/README_pl_PL.txt) |
| `ru_RU` | Russian | `ru_RU/ru_RU.aff` | `BSD-3-Clause` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/ru_RU/README_ru_RU.txt) |
| `tr_TR` | Turkish | `tr_TR/tr_TR.aff` | `MPL-2.0` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/tr_TR/LICENSE) |
| `ar` | Arabic | `ar/ar.aff` | `GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/ar/COPYING.txt) |
| `uk_UA` | Ukrainian | `uk_UA/uk_UA.aff` | `MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/uk_UA/README_uk_UA.txt) |
| `sv_SE` | Swedish | `sv_SE/dictionaries/sv_SE.aff` | `LGPL-3.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/sv_SE/LICENSE_sv_SE.txt) |
| `id_ID` | Indonesian | `id/id_ID.aff` | `LGPL-3.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/id/LICENSE-dict) |
| `hi_IN` | Hindi | `hi_IN/hi_IN.aff` | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/hi_IN/COPYING) |
| `bn_BD` | Bengali | `bn_BD/bn_BD.aff` | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/bn_BD/COPYING) |
| `cs_CZ` | Czech | `cs_CZ/cs_CZ.aff` | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/cs_CZ/README_cs.txt) |
| `el_GR` | Greek | `el_GR/el_GR.aff` | `GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/el_GR/README_el_GR.txt) |
| `fa_IR` | Persian | `fa_IR/fa-IR.aff` | `Apache-2.0` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/fa_IR/LICENSE) |
| `ko_KR` | Korean | `ko_KR/ko_KR.aff` | `GPL-3.0-or-later` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/ko_KR/README_ko_KR.txt) |
| `ro_RO` | Romanian | `ro/ro_RO.aff` | `GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/ro/README_EN.txt) |
| `vi_VN` | Vietnamese | `vi/vi_VN.aff` | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/vi/LICENSES-en.txt) |

The license expressions were reviewed for the exact files. They are no legal advice.
`OR` means that you can choose one of the licenses. If you pass a dictionary on, you
have to comply with its license; the license of ferrolex does not cover it.

[Compatibility](compatibility.md) shows how well each dictionary works. The Bengali one
is slightly malformed. `install` takes care of that; other commands need `--tolerant`.

The catalog covers the 20 languages that
[most websites use](https://w3techs.com/technologies/overview/content_language), except for
Chinese and Japanese: ferrolex cannot split texts without spaces into words.

These languages are missing for other reasons:

- Danish: checking works, but three of four searches for suggestions reach the time limit
  before they find anything.
- Telugu: the dictionary rejects more than half of the words in correct texts.
- Finnish and Urdu: the collection has no dictionaries for them.

## Guarantees

- Only `https://` addresses at the pinned revision are used, and redirects are refused.
- Every file must have the SHA-256 checksum from the catalog before it is written.
- A file that is already in the cache and has the right checksum is used without a
  download. A file with other content is kept, and the command fails.
- Files are written completely or not at all, also when several processes install the same
  dictionary at the same time.
- There are no retries, updates, or usage statistics.
- Connecting may take 10 seconds, the start of the answer 15 seconds, a file 60 seconds,
  and a request 75 seconds in total. After that, the command fails and names the address.

## Rust API

The `ferrolex` crate offers the same functions:

```rust,no_run
use ferrolex::{
    DictionaryInstaller, UreqFetcher, catalog_import_options, find_locale, import_with_options,
};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = find_locale("de_DE").ok_or("de_DE is not in the catalog")?;
let installed =
    DictionaryInstaller::new(UreqFetcher).install(&source.manifest()?, ".ferrolex-dictionaries")?;
let affix = std::fs::read(installed.aff_path())?;
let words = std::fs::read(installed.dic_path())?;
let dictionary = import_with_options(&affix, &words, catalog_import_options(source))?;
assert!(dictionary.contains("Haustür"));
# Ok(())
# }
```

`catalog_import_options` returns the options that a dictionary needs. They only differ
from the default for Bengali.
