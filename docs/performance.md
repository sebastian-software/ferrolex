# Performance

## Compared with Lucene and Hunspell

ferrolex checks words and finds suggestions faster than Apache Lucene and Hunspell for
every dictionary of the [catalog](dictionary-fetching.md). In the median, it checks words
3.7 times as fast as Lucene and 3.2 times as fast as Hunspell, and it finds suggestions 4.2
and 7.9 times as fast. It also loads every dictionary faster than Lucene. Hunspell loads
most of them faster than ferrolex.

Each cell shows ferrolex / Lucene / Hunspell. Lower is better.

| Dictionary | Check a word (µs) | Suggest (ms) | Load (ms) |
| --- | ---: | ---: | ---: |
| `ar` | 4.39 / 10.20 / 10.60 | 5.3 / 33.0 / 63.8 | 148 / 761 / 236 |
| `bn_BD` | 11.81 / 30.23 / 23.74 | 12.8 / 38.8 / 60.6 | 39 / 255 / 27 |
| `cs_CZ` | 2.47 / 4.57 / 7.09 | 14.9 / 64.1 / 78.7 | 89 / 414 / 76 |
| `da_DK` | 34.40 / 53.41 / 825.92 | 5.8 / 407.9 / 69.5 | 71 / 387 / 61 |
| `de_DE` | 4.94 / 12.53 / 18.73 | 17.6 / 39.3 / 76.3 | 98 / 336 / 58 |
| `el_GR` | 0.62 / 1.98 / 1.38 | 14.4 / 108.2 / 236.2 | 313 / 572 / 208 |
| `en_US` | 0.69 / 2.63 / 2.07 | 1.8 / 4.4 / 7.6 | 13 / 156 / 9 |
| `es_ES` | 0.73 / 3.13 / 2.31 | 2.5 / 51.2 / 25.1 | 20 / 210 / 20 |
| `fa_IR` | 0.89 / 5.53 / 3.01 | 12.3 / 28.6 / 28.9 | 37 / 280 / 34 |
| `fr_FR` | 0.94 / 3.71 / 7.44 | 3.0 / 477.9 / 93.0 | 36 / 241 / 26 |
| `hi_IN` | 0.60 / 2.51 / 1.61 | 2.7 / 16.0 / 25.7 | 92 / 364 / 49 |
| `hu_HU` | 6.43 / 29.07 / 60.41 | 8.6 / 33.7 / 44.8 | 82 / 460 / 88 |
| `id_ID` | 0.48 / 3.77 / 0.77 | 1.2 / 3.8 / 7.0 | 11 / 151 / 6 |
| `it_IT` | 0.77 / 2.22 / 2.21 | 4.0 / 45.3 / 36.7 | 30 / 234 / 24 |
| `ko_KR` | 3.08 / 6.14 / 15.82 | 19.7 / 42.4 / 120.9 | 167 / 808 / 364 |
| `nl_NL` | 2.77 / 10.47 / 175.02 | 43.1 / 146.1 / 63.4 | 60 / 317 / 42 |
| `pl_PL` | 1.63 / 6.74 / 7.69 | 10.6 / 58.9 / 110.2 | 127 / 454 / 82 |
| `pt_BR` | 1.07 / 5.26 / 7.14 | 7.8 / 239.0 / 87.2 | 123 / 446 / 182 |
| `pt_PT` | 0.53 / 1.92 / 1.35 | 2.0 / 8.0 / 15.3 | 21 / 222 / 16 |
| `ro_RO` | 0.96 / 4.28 / 3.20 | 4.5 / 24.8 / 30.2 | 54 / 328 / 49 |
| `ru_RU` | 0.64 / 2.34 / 2.20 | 3.7 / 14.5 / 25.4 | 63 / 290 / 43 |
| `tr_TR` | 0.62 / 1.54 / 1.20 | 1.6 / 5.3 / 56.9 | 412 / 1000 / 434 |
| `uk_UA` | 1.21 / 4.00 / 6.13 | 7.9 / 32.8 / 65.1 | 182 / 461 / 179 |
| `vi_VN` | 0.22 / 0.87 / 0.36 | 0.3 / 6.0 / 5.9 | 1 / 96 / 1 |

The times are averages over the words of the
[compatibility tests](compatibility-testing.md#what-is-compared): 6,700 to 13,300 words
to check and up to 300 misspelled words for each language. Between a quarter and a half
of the words to check are misspelled, much more than in real texts, and misspelled words
take longest. The table uses unlimited searches for the words on which Lucene finished
within five seconds. For Danish, that leaves 96 of the 300 misspellings.

Across all 300 Danish misspellings, ferrolex completed 294 and 296 searches in two
runs with the default 250 ms limit. The median was 12 and 14 ms, respectively.
Each run used one dictionary and included the first search that builds the index.

- All programs run in one thread and go through the words twice. Only the second round
  counts, so that Java has compiled its code and the index for suggestions exists.
- Measured on 2026-12-25 on an Apple M1 Ultra with macOS 27.2, Rust 1.98.1, Java 25,
  and Clang with `-O2`. Danish was measured on 2026-12-28 on the same processor
  model with macOS 27.3.1. Lucene is version 10.6.1, Hunspell is commit
  [`5c3bd546`](https://github.com/hunspell/hunspell/commit/5c3bd54650936e0546b843f0d99be7fe8033a3a8).

To repeat it, let Lucene write down its results first
([Compatibility testing](compatibility-testing.md#running-the-comparison)), then run:

```sh
reference/measure.sh target/compatibility/results/catalog
```

## What to expect

- **Loading** happens once. Keep the dictionary instead of loading it again for every
  text. A dictionary can be used by several threads at the same time.
- **The first suggestion** takes up to 0.2 seconds longer, because it builds an index of
  the dictionary. For most languages, it is less than 0.05 seconds.
- **Single suggestions** can take much longer than the average, most of all for long
  words in languages with compounds, such as Dutch and German. By default, the search
  stops after 250 ms and returns what it has found. See
  [Suggestions](suggestions.md) for how to change that.
- **Texts**: on the same machine, `ferrolex check` reads an English text of 4.8 MB with
  600,000 words in 0.2 seconds, including the time to load the dictionary.
- **Node.js**: a call of `check` takes about half a microsecond for English words, so
  there is no need to pass several words at once.

## Benchmarks

```sh
cargo bench -p ferrolex-hunspell
cargo bench -p ferrolex-suggest
cargo bench -p ferrolex-core
cargo bench -p ferrolex-compiler
```

The benchmarks use generated words, so they need no dictionary. To measure a real one as
well, set `FERROLEX_BENCH_DICTIONARY` to its path without the extension, for example
`dictionaries/de_DE` for `de_DE.aff` and `de_DE.dic`. CI only compiles the benchmarks,
because measurements on shared machines are not reliable.

To see what a change does, measure the version without it first:

```sh
cargo bench -p ferrolex-hunspell --bench hunspell -- --save-baseline before
```

Then measure the version with the change. The output names the differences:

```sh
cargo bench -p ferrolex-hunspell --bench hunspell -- --baseline before
```

Differences of a few percent also occur without any change. Real languages have more
different letters and affixes than the generated words, so confirm the result with
`reference/measure.sh`.
