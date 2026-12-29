# Dictionary quality across 39 locales

On December 29, 2026, we tested the [v0.3.0 dictionaries](https://github.com/sebastian-software/ferrolex-words/releases/tag/v0.3.0)
with [expanded regression pairs](https://github.com/sebastian-software/ferrolex-words/tree/29b5a89b06cd4d8e3ceb142d41aab3b125106873).
Of 1,827 targets, ferrolex ranked 1,693 first and native Hunspell ranked
1,682 first. They returned 1,802 and 1,786 targets anywhere in the list,
respectively. First place favored ferrolex in 11 locales and Hunspell in six,
with 22 ties.

The 21 locales added in v0.3.0 now have 307 pairs. Of these, 252 are synthetic
swaps, deletions and duplications of graphemes in accepted test words.
Some regional variants share cases. Small samples and selected vocabulary
limit what these scores tell us about everyday writing.
See the [independent and blind evaluations](suggestions.md#quality) for larger
held-out samples in US English and German.

## Intended corrections

We used the default ferrolex ranking and 250 ms budget, and native Hunspell
[5c3bd546](https://github.com/hunspell/hunspell/commit/5c3bd54650936e0546b843f0d99be7fe8033a3a8)
with its own defaults. A timeout counts the suggestions available at the deadline.
Timing can change the results. On the original 181 Dutch and four Finnish
cases, the previous build hit the limit six and four times respectively.
The new build completed all 185 and ranked 168 targets first, up from 162.
The table includes 12 additional Finnish pairs.
The [older compatibility table](compatibility.md) measures agreement, including
cases where both engines picked the wrong word.

| Locale | Typos | ferrolex first | Hunspell first | ferrolex anywhere | Hunspell anywhere | ferrolex timeouts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `ar` | 14 | 10 | 10 | 14 | 14 | 0 |
| `bg_BG` | 16 | 14 | 14 | 16 | 16 | 0 |
| `bn_BD` | 14 | 7 | 7 | 11 | 9 | 0 |
| `cs_CZ` | 3 | 3 | 3 | 3 | 3 | 0 |
| `da_DK` | 14 | 11 | 11 | 14 | 12 | 0 |
| `de_AT` | 173 | 160 | 161 | 169 | 170 | 0 |
| `de_CH` | 174 | 165 | 164 | 171 | 171 | 0 |
| `de_DE` | 123 | 116 | 116 | 121 | 122 | 0 |
| `el_GR` | 14 | 14 | 14 | 14 | 14 | 0 |
| `en_GB` | 66 | 63 | 63 | 64 | 64 | 0 |
| `en_US` | 91 | 91 | 90 | 91 | 91 | 0 |
| `es_ES` | 123 | 114 | 113 | 120 | 120 | 0 |
| `et_EE` | 16 | 16 | 15 | 16 | 16 | 0 |
| `fa_IR` | 13 | 9 | 10 | 13 | 13 | 0 |
| `fi_FI` | 16 | 15 | 12 | 16 | 13 | 0 |
| `fr_FR` | 131 | 126 | 125 | 131 | 131 | 0 |
| `hi_IN` | 14 | 7 | 7 | 11 | 11 | 0 |
| `hr_HR` | 16 | 14 | 14 | 16 | 16 | 0 |
| `hu_HU` | 14 | 14 | 14 | 14 | 14 | 0 |
| `id_ID` | 14 | 12 | 13 | 14 | 14 | 0 |
| `it_IT` | 151 | 148 | 147 | 150 | 150 | 0 |
| `ko_KR` | 14 | 10 | 8 | 14 | 10 | 0 |
| `lb_LU` | 2 | 1 | 1 | 2 | 2 | 0 |
| `lt_LT` | 16 | 13 | 14 | 16 | 16 | 0 |
| `lv_LV` | 16 | 13 | 13 | 16 | 16 | 0 |
| `nb_NO` | 2 | 2 | 2 | 2 | 2 | 0 |
| `nl_NL` | 181 | 164 | 159 | 178 | 172 | 0 |
| `nn_NO` | 2 | 1 | 1 | 2 | 1 | 0 |
| `pl_PL` | 131 | 124 | 123 | 131 | 131 | 0 |
| `pt_BR` | 147 | 145 | 146 | 147 | 147 | 0 |
| `pt_PT` | 14 | 10 | 10 | 14 | 14 | 0 |
| `ro_RO` | 14 | 12 | 14 | 14 | 14 | 0 |
| `ru_RU` | 14 | 12 | 12 | 14 | 14 | 0 |
| `sk_SK` | 3 | 3 | 3 | 3 | 3 | 0 |
| `sl_SI` | 16 | 13 | 12 | 16 | 16 | 0 |
| `sv_SE` | 14 | 14 | 14 | 14 | 14 | 0 |
| `tr_TR` | 3 | 3 | 3 | 3 | 3 | 0 |
| `uk_UA` | 14 | 13 | 13 | 14 | 14 | 0 |
| `vi_VN` | 14 | 11 | 11 | 13 | 13 | 0 |

To repeat the comparison, use ferrolex-words at `29b5a89` with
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
dates from 2017. The [proposed Dutch refresh](https://github.com/sebastian-software/ferrolex-words/pull/29) uses
[OpenTaal's later snapshot](https://github.com/OpenTaal/opentaal-hunspell/tree/ad0351b7c1a862f05d88131046a054f1cc84944a)
under the same 2.20.23 version. The table still measures v0.3.0.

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

The [blind experiment](suggestions.md#blind-evaluation-of-frequency-ranking)
improved first place from 782 to 860 of 1,080 in English and German.
We tested three additional Tatoeba tables with the same frequency scoring.
This experiment only reorders suggestions and leaves the shipped defaults unchanged.

| Locale | Regression cases | Default first | Frequency first | Common targets | Default first | Frequency first |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| es_ES | 123 | 114 | 110 | 100 | 78 | 95 |
| fr_FR | 131 | 126 | 125 | 100 | 84 | 92 |
| it_IT | 151 | 148 | 147 | 100 | 77 | 91 |

Across the regression cases, first place fell from 388 to 382 and top three
rose from 399 to 400. On synthetic errors in frequent words, first place rose
from 239 to 278 and top three from 272 to 293. Selecting targets by wordfreq
favors frequency ranking even though Tatoeba supplies the counts. We need
observed errors before choosing a default for these languages.

After running the catalog comparison above, use the same words checkout
with its dependencies installed and uv available. Run each sample separately.

```sh
words=../ferrolex-words
(cd "$words" && node scripts/frequency-cases.mjs) >target/frequent.tsv
for locale in es_ES fr_FR it_IT; do
  awk -v locale="$locale" '{print locale "\t" $0}' "target/catalog-quality/$locale.tsv"
  cp "target/catalog-quality/$locale/$locale.aff" target/catalog-quality/
  cp "target/catalog-quality/$locale/$locale.dic" target/catalog-quality/
done >target/regression.tsv
for cases in target/regression.tsv target/frequent.tsv; do
  cargo run --release -p ferrolex-hunspell --example frequency_rank -- \
    target/catalog-quality "$words/frequencies" "$cases"
done
```
