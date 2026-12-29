# Dictionary quality across 39 locales

On December 29, 2026, we ran the [ferrolex-words v0.3.0](https://github.com/sebastian-software/ferrolex-words/releases/tag/v0.3.0)
regression pairs through both engines with the same dictionary files. The target
came first 1,491 times in ferrolex and 1,486 times in native Hunspell out of
1,575 cases. Each found 1,551 targets somewhere in its lists. The first-place
counts favored ferrolex in seven locales and Hunspell in two, with 30 ties.

These are dictionary regression tests. They target known gaps and share cases
across regional variants. The 21 newly packaged locales have just 55 typos
between them. A one-word difference can change a score by 50 percentage points.
See the [independent and blind evaluations](suggestions.md#quality) for larger
held-out samples in US English and German.

## Intended corrections

We used the default ferrolex ranking and 250 ms budget, and native Hunspell
[5c3bd546](https://github.com/hunspell/hunspell/commit/5c3bd54650936e0546b843f0d99be7fe8033a3a8)
with its own defaults. A timeout counts the suggestions available at the deadline.
Timing can change the results. All four Finnish searches and six Dutch searches
hit the limit. Check those searches before attributing misses to vocabulary.
The [older compatibility table](compatibility.md) measures agreement, including
cases where both engines picked the wrong word.

| Locale | Typos | ferrolex first | Hunspell first | ferrolex anywhere | Hunspell anywhere | ferrolex timeouts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `ar` | 2 | 2 | 2 | 2 | 2 | 0 |
| `bg_BG` | 4 | 4 | 4 | 4 | 4 | 0 |
| `bn_BD` | 2 | 2 | 2 | 2 | 2 | 0 |
| `cs_CZ` | 3 | 3 | 3 | 3 | 3 | 0 |
| `da_DK` | 2 | 2 | 2 | 2 | 2 | 0 |
| `de_AT` | 173 | 160 | 161 | 169 | 170 | 0 |
| `de_CH` | 174 | 165 | 164 | 171 | 170 | 0 |
| `de_DE` | 123 | 116 | 116 | 121 | 122 | 0 |
| `el_GR` | 2 | 2 | 2 | 2 | 2 | 0 |
| `en_GB` | 66 | 63 | 63 | 64 | 64 | 0 |
| `en_US` | 91 | 91 | 90 | 91 | 91 | 0 |
| `es_ES` | 123 | 114 | 113 | 120 | 120 | 0 |
| `et_EE` | 4 | 4 | 4 | 4 | 4 | 0 |
| `fa_IR` | 1 | 1 | 1 | 1 | 1 | 0 |
| `fi_FI` | 4 | 3 | 3 | 3 | 4 | 4 |
| `fr_FR` | 131 | 126 | 125 | 131 | 131 | 0 |
| `hi_IN` | 2 | 2 | 2 | 2 | 2 | 0 |
| `hr_HR` | 4 | 4 | 4 | 4 | 4 | 0 |
| `hu_HU` | 2 | 2 | 2 | 2 | 2 | 0 |
| `id_ID` | 2 | 2 | 2 | 2 | 2 | 0 |
| `it_IT` | 151 | 148 | 147 | 150 | 150 | 0 |
| `ko_KR` | 2 | 1 | 0 | 2 | 1 | 0 |
| `lb_LU` | 2 | 1 | 1 | 2 | 2 | 0 |
| `lt_LT` | 4 | 4 | 4 | 4 | 4 | 0 |
| `lv_LV` | 4 | 4 | 4 | 4 | 4 | 0 |
| `nb_NO` | 2 | 2 | 2 | 2 | 2 | 0 |
| `nl_NL` | 181 | 159 | 159 | 173 | 172 | 6 |
| `nn_NO` | 2 | 1 | 1 | 2 | 2 | 0 |
| `pl_PL` | 131 | 124 | 123 | 131 | 131 | 0 |
| `pt_BR` | 147 | 145 | 146 | 147 | 147 | 0 |
| `pt_PT` | 2 | 2 | 2 | 2 | 2 | 0 |
| `ro_RO` | 2 | 2 | 2 | 2 | 2 | 0 |
| `ru_RU` | 2 | 2 | 2 | 2 | 2 | 0 |
| `sk_SK` | 3 | 3 | 3 | 3 | 3 | 0 |
| `sl_SI` | 4 | 4 | 4 | 4 | 4 | 0 |
| `sv_SE` | 14 | 14 | 14 | 14 | 14 | 0 |
| `tr_TR` | 3 | 3 | 3 | 3 | 3 | 0 |
| `uk_UA` | 2 | 2 | 2 | 2 | 2 | 0 |
| `vi_VN` | 2 | 2 | 2 | 2 | 2 | 0 |

To repeat the comparison, use a checkout of ferrolex-words at v0.3.0 with
Node.js 24, Rust, Git and a C++17 compiler. The script downloads the pinned
archives, checks their hashes and reads the local and inherited test pairs.

```sh
reference/hunspell/catalog-quality.sh ../ferrolex-words
```

## Source age and word recognition

The year is the last known upstream word update reported in the
[release inventory](https://github.com/sebastian-software/ferrolex-words/blob/v0.3.0/README.md).
It excludes our additions. Unknown means the date could not be established.

On December 29 the original affix and dictionary files for all 28 LibreOffice
locales matched [the current tree](https://github.com/LibreOffice/dictionaries/tree/79195b017e6d70151337856c59e7d13d311d6630).
That includes an [Estonian source from 2004](https://github.com/LibreOffice/dictionaries/blob/79195b017e6d70151337856c59e7d13d311d6630/et_EE/README_et_EE.txt).
The Finnish [0.2 release](https://github.com/fginter/hunspell-fi/releases/tag/0.2)
dates from 2023. [Swedish SALDOM](https://spraakbanken.gu.se/resurser/saldom)
dates from 2017. Dutch needs a source review because
[OpenTaal's later snapshot](https://github.com/OpenTaal/opentaal-hunspell/tree/ad0351b7c1a862f05d88131046a054f1cc84944a)
has different files under the same 2.20.23 version.

The last column compares the original with the packaged dictionary, using the
[release's wordfreq sample and methodology](https://github.com/sebastian-software/ferrolex-words/blob/v0.3.0/reviews/quality-2026-12-29.md).
A dash means no list was available. Review tokenization, names and inflection
before treating misses as gaps, especially in Vietnamese, Korean and Indonesian.

| Locale | Upstream year | Recognized out of 5,000, original → packaged |
| --- | ---: | ---: |
| `ar` | unknown | 4887 → 4887 |
| `bg_BG` | unknown | 4848 → 4854 |
| `bn_BD` | unknown | 4681 → 4769 |
| `cs_CZ` | 2021 | 4930 → 4930 |
| `da_DK` | unknown | 4933 → 4933 |
| `de_AT` | 2017 | 4791 → 4812 |
| `de_CH` | 2017 | 4859 → 4880 |
| `de_DE` | 2017 | 4791 → 4812 |
| `el_GR` | unknown | 4702 → 4702 |
| `en_GB` | 2026 | 4950 → 4955 |
| `en_US` | 2026 | 4959 → 4963 |
| `es_ES` | 2025 | 4874 → 4886 |
| `et_EE` | 2004 | — |
| `fa_IR` | unknown | 4550 → 4551 |
| `fi_FI` | 2023 | 4860 → 4865 |
| `fr_FR` | 2025 | 4943 → 4943 |
| `hi_IN` | unknown | 4752 → 4766 |
| `hr_HR` | 2018 | — |
| `hu_HU` | unknown | 4780 → 4780 |
| `id_ID` | unknown | 4387 → 4390 |
| `it_IT` | 2026 | 4858 → 4887 |
| `ko_KR` | unknown | 3892 → 3893 |
| `lb_LU` | 2023 | — |
| `lt_LT` | 2020 | 4931 → 4931 |
| `lv_LV` | 2020 | 4913 → 4913 |
| `nb_NO` | 2026 | 4873 → 4874 |
| `nl_NL` | 2022 | 4924 → 4924 |
| `nn_NO` | 2026 | — |
| `pl_PL` | 2026 | 4929 → 4932 |
| `pt_BR` | 2025 | 4951 → 4951 |
| `pt_PT` | unknown | 4737 → 4737 |
| `ro_RO` | unknown | 4865 → 4865 |
| `ru_RU` | unknown | 4936 → 4936 |
| `sk_SK` | 2024 | 4914 → 4914 |
| `sl_SI` | unknown | 4946 → 4946 |
| `sv_SE` | 2017 | 4881 → 4881 |
| `tr_TR` | 2023 | 4843 → 4847 |
| `uk_UA` | unknown | 4880 → 4881 |
| `vi_VN` | unknown | 3078 → 3092 |

## Frequency ranking

The two optional Tatoeba tables cover German and English across regions. They
are separate from the wordfreq recognition sample and the shipped ranking.
The [blind experiment](suggestions.md#blind-evaluation-of-frequency-ranking)
improved first place from 782 to 860 of 1,080 without adding candidates.
Spanish, French and Italian each have at least 120 regression pairs and make
practical next pilots. Collect separate held-out errors and check frequency
coverage before deciding whether to ship ranking changes for each language.
