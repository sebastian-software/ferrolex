# Dictionary fetching

ferrolex contains no dictionaries. The [catalog](#catalog) offers reviewed ones from the
collection of LibreOffice as ZIP archives. You can download them yourself or let the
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
The files are then in the same place as after `install`:

```sh
unzip pl_PL.zip -d .ferrolex-dictionaries
ferrolex check --hunspell .ferrolex-dictionaries/pl_PL/pl_PL.aff słowami
```

An archive contains the `.aff` and the `.dic` file exactly as LibreOffice has them, the
notices of the authors, the license texts, and a short text about the origin. The files also
work with Hunspell and other programs that read this format.

## Catalog

All files come from revision
[`f2ff9905`](https://github.com/LibreOffice/dictionaries/tree/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d)
of LibreOffice/dictionaries. A new revision is a reviewed change in a release of
ferrolex.

| Locale | Language | Download | License | Notice |
| --- | --- | --- | --- | --- |
| `en_US` | English (US) | [en_US.zip](https://assets.ferrolex.dev/dictionaries/en_US/51f5d57269765833/en_US.zip), 212&nbsp;KB | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/en/license.txt) |
| `de_DE` | German | [de_DE.zip](https://assets.ferrolex.dev/dictionaries/de_DE/f1bbaaffaa23c0b9/de_DE.zip), 1.2&nbsp;MB | `GPL-2.0-only OR GPL-3.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/de/README_de_DE_frami.txt) |
| `hu_HU` | Hungarian | [hu_HU.zip](https://assets.ferrolex.dev/dictionaries/hu_HU/807212a6f7c83ead/hu_HU.zip), 889&nbsp;KB | `MPL-2.0 OR LGPL-3.0-or-later` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/hu_HU/README_hu_HU.txt) |
| `es_ES` | Spanish | [es_ES.zip](https://assets.ferrolex.dev/dictionaries/es_ES/6d948cd5a128b855/es_ES.zip), 272&nbsp;KB | `GPL-3.0-or-later OR LGPL-3.0-or-later OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/es/LICENSE.md) |
| `fr_FR` | French | [fr_FR.zip](https://assets.ferrolex.dev/dictionaries/fr_FR/c3f2671ddfa19e1f/fr_FR.zip), 348&nbsp;KB | `MPL-2.0` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/fr_FR/dictionaries/README_dict_fr.txt) |
| `it_IT` | Italian | [it_IT.zip](https://assets.ferrolex.dev/dictionaries/it_IT/77954552ba54e4fd/it_IT.zip), 384&nbsp;KB | `GPL-3.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/it_IT/README_it_IT.txt) |
| `pt_BR` | Portuguese (Brazil) | [pt_BR.zip](https://assets.ferrolex.dev/dictionaries/pt_BR/f542ff6f41382bed/pt_BR.zip), 1.4&nbsp;MB | `LGPL-3.0-only OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/pt_BR/README_pt_BR.txt) |
| `pt_PT` | Portuguese (Portugal) | [pt_PT.zip](https://assets.ferrolex.dev/dictionaries/pt_PT/85c236e62493fa65/pt_PT.zip), 257&nbsp;KB | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/pt_PT/LICENSES.txt) |
| `nl_NL` | Dutch | [nl_NL.zip](https://assets.ferrolex.dev/dictionaries/nl_NL/47a078ac77bfb227/nl_NL.zip), 840&nbsp;KB | `BSD-3-Clause OR CC-BY-3.0` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/nl_NL/LICENSE.txt) |
| `pl_PL` | Polish | [pl_PL.zip](https://assets.ferrolex.dev/dictionaries/pl_PL/1b4f09d4da36f309/pl_PL.zip), 1.3&nbsp;MB | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1 OR Apache-2.0 OR CC-BY-4.0` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/pl_PL/README_pl_PL.txt) |
| `ru_RU` | Russian | [ru_RU.zip](https://assets.ferrolex.dev/dictionaries/ru_RU/1d39d941bec73514/ru_RU.zip), 604&nbsp;KB | `BSD-3-Clause` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/ru_RU/README_ru_RU.txt) |
| `tr_TR` | Turkish | [tr_TR.zip](https://assets.ferrolex.dev/dictionaries/tr_TR/747751aa5ed3d8e5/tr_TR.zip), 14.6&nbsp;MB | `MPL-2.0` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/tr_TR/LICENSE) |
| `ar` | Arabic | [ar.zip](https://assets.ferrolex.dev/dictionaries/ar/2ea0c6d2decd07bd/ar.zip), 1.6&nbsp;MB | `GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/ar/COPYING.txt) |
| `uk_UA` | Ukrainian | [uk_UA.zip](https://assets.ferrolex.dev/dictionaries/uk_UA/2baa4b1e70e0f8d4/uk_UA.zip), 1.6&nbsp;MB | `MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/uk_UA/README_uk_UA.txt) |
| `id_ID` | Indonesian | [id_ID.zip](https://assets.ferrolex.dev/dictionaries/id_ID/04520ad8252f4ab6/id_ID.zip), 205&nbsp;KB | `LGPL-3.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/id/LICENSE-dict) |
| `hi_IN` | Hindi | [hi_IN.zip](https://assets.ferrolex.dev/dictionaries/hi_IN/7cfe70a328b77143/hi_IN.zip), 1.3&nbsp;MB | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/hi_IN/COPYING) |
| `bn_BD` | Bengali | [bn_BD.zip](https://assets.ferrolex.dev/dictionaries/bn_BD/b28638372bed1714/bn_BD.zip), 441&nbsp;KB | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/bn_BD/COPYING) |
| `cs_CZ` | Czech | [cs_CZ.zip](https://assets.ferrolex.dev/dictionaries/cs_CZ/005f2305d964d834/cs_CZ.zip), 1.0&nbsp;MB | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/cs_CZ/README_cs.txt) |
| `da_DK` | Danish | [da_DK.zip](https://assets.ferrolex.dev/dictionaries/da_DK/8c8d952711128b49/da_DK.zip), 938&nbsp;KB | `GPL-2.0-only OR LGPL-2.1-only OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/da_DK/README_da_DK.txt) |
| `el_GR` | Greek | [el_GR.zip](https://assets.ferrolex.dev/dictionaries/el_GR/98140511694725fb/el_GR.zip), 2.2&nbsp;MB | `GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/el_GR/README_el_GR.txt) |
| `fa_IR` | Persian | [fa_IR.zip](https://assets.ferrolex.dev/dictionaries/fa_IR/0ce28b9bfd0022d9/fa_IR.zip), 373&nbsp;KB | `Apache-2.0` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/fa_IR/LICENSE) |
| `ko_KR` | Korean | [ko_KR.zip](https://assets.ferrolex.dev/dictionaries/ko_KR/9e5b78585e9fd2e8/ko_KR.zip), 868&nbsp;KB | `GPL-3.0-or-later` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/ko_KR/README_ko_KR.txt) |
| `ro_RO` | Romanian | [ro_RO.zip](https://assets.ferrolex.dev/dictionaries/ro_RO/f6b34c4f70038a92/ro_RO.zip), 621&nbsp;KB | `GPL-2.0-or-later OR LGPL-2.1-or-later OR MPL-1.1` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/ro/README_EN.txt) |
| `vi_VN` | Vietnamese | [vi_VN.zip](https://assets.ferrolex.dev/dictionaries/vi_VN/081187198c36cb33/vi_VN.zip), 25&nbsp;KB | `GPL-2.0-only` | [notice](https://github.com/LibreOffice/dictionaries/blob/f2ff99058268502bdcf4cad25c1ca2935ad8aa7d/vi/LICENSES-en.txt) |

### Source files

Some dictionaries were generated from other files, and their licenses ask us to offer
those files as well. They are unchanged copies from the projects:

- `en_US`: [scowl-2020.12.07.tar.gz](https://assets.ferrolex.dev/dictionaries/en_US/5587667caa20c489/scowl-2020.12.07.tar.gz), 2.6&nbsp;MB
- `de_DE`: [igerman98-20161207.tar.bz2](https://assets.ferrolex.dev/dictionaries/de_DE/17296f03c5fea62d/igerman98-20161207.tar.bz2), 470&nbsp;KB
- `de_DE`: [frami-20170108.tar.bz2](https://assets.ferrolex.dev/dictionaries/de_DE/3efd84ea2cc684bf/frami-20170108.tar.bz2), 610&nbsp;KB, with the words that the
  `frami` version adds
- `ko_KR`: [hunspell-dict-ko-0.7.94.tar.gz](https://assets.ferrolex.dev/dictionaries/ko_KR/8c80596ad5108448/hunspell-dict-ko-0.7.94.tar.gz), 16.0&nbsp;MB

### Licenses

The license expressions were reviewed for the exact files. They are no legal advice.
`OR` means that you can choose one of the licenses. If you pass a dictionary on, you
have to comply with its license; the license of ferrolex does not cover it.

### Languages

[Compatibility](compatibility.md) shows how well each dictionary works. The Bengali one
is slightly malformed. `install` takes care of that; other commands need `--tolerant`.

The catalog covers the 20 languages that
[most websites use](https://w3techs.com/technologies/overview/content_language), except for
Chinese, Japanese, and Swedish. These languages are missing:

- Chinese and Japanese: ferrolex cannot split texts without spaces into words.
- Swedish: [hunspell-sv](https://github.com/yeager/hunspell-sv) publishes its
  source dictionary and build script. Its [copyright notes](https://github.com/yeager/hunspell-sv/blob/be3019cda05ae52822f6554e6e368cfb09979147/debian/copyright)
  leave the terms for some contributions unresolved. We still need to verify
  redistribution rights, including those for the SAOL 15 additions.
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

Neither the `ferrolex` crate nor the [Node.js package](bindings.md) downloads anything. Get
the files in one of the two ways above, and load them:

```rust,no_run
use ferrolex::dictionaries::find_locale;
use ferrolex::{catalog_import_options, import_with_options};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let source = find_locale("de_DE").ok_or("de_DE is not in the catalog")?;
let affix = std::fs::read(".ferrolex-dictionaries/de_DE/de_DE_frami.aff")?;
let words = std::fs::read(".ferrolex-dictionaries/de_DE/de_DE_frami.dic")?;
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
