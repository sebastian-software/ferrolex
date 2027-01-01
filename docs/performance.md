# Performance

## Default ranking

On 2026-12-29 we measured the three dictionaries used in the
[suggestion quality test](suggestions.md#quality) on an Apple M1 Ultra.
The timing sample uses generated words from the compatibility suite, including
300 suggestion searches per dictionary. It is separate from the quality cases.
Each cell shows ferrolex / Apache Lucene / native Hunspell. Lower is better.

| Dictionary | Check a word (µs) | Suggest (ms) | Load (ms) |
| --- | ---: | ---: | ---: |
| `en_US` | 0.66 / 3.06 / 1.97 | 1.4 / 4.2 / 7.3 | 13 / 211 / 10 |
| `de_DE` | 5.37 / 13.01 / 20.64 | 9.2 / 35.1 / 65.1 | 102 / 445 / 64 |
| `de_AT` | 4.96 / 12.28 / 17.82 | 9.1 / 35.8 / 74.1 | 99 / 367 / 66 |

These are single runs with a warm-up, without the ferrolex suggestion deadline.
Other work ran on the machine during parts of the benchmark. Treat the results
as indicative. To repeat them after generating the compatibility data, run:

```sh
reference/measure.sh target/compatibility/results/catalog en_US de_DE de_AT
```

### Cost of the default ranking

We ran the Rust benchmark four more times, in default, Lucene, Lucene, default
order. Averaging the two runs per mode, the default took 1.33, 8.74 and 9.43 ms
per suggestion search for `en_US`, `de_DE` and `de_AT`. Lucene mode in the same
Rust binary took 1.35, 8.70 and 9.43 ms. The differences are too small to draw
a conclusion about individual searches, especially those with a successful
`REP` replacement.

### Screening cached dictionary entries in batches

In a five-second macOS sample of the German benchmark, affix removal and word
lookup accounted for 667 and 573 of 3,449 leaf samples. The cached entry scan
accounted for 553 and the two trigram scoring paths for 513 combined. These
are sample counts from one run, not portable estimates.

The prototype batches the upper bounds used to skip unpromising entries.
For a query of up to 16 characters, a 4 KiB table maps each byte of a candidate's
character set to query positions. Combining those masks gives the same bound as
the scalar search. LLVM can vectorize the bit counting across candidates.
Longer queries and incomplete batches use the scalar calculation. Candidates are
still visited in dictionary order and the threshold is updated after each one.

We compared release binaries from `b5fe1be` and the prototype on an Apple M1 Ultra
using Rust 1.98.1. Each binary ran twice in baseline, prototype, prototype,
baseline order. Each run warmed up before timing the same 300 searches per locale
with no deadline. The table shows the mean time per search, including table setup.

| Dictionary | Baseline (ms) | Prototype (ms) | Time saved |
| --- | ---: | ---: | ---: |
| `en_US` | 1.293 | 1.145 | 11.4% |
| `de_DE` | 8.457 | 7.790 | 7.9% |
| `de_AT` | 9.349 | 8.219 | 12.1% |

This measures batching and the table together. It does not isolate the effect of
SIMD. The ARM64 build emitted NEON instructions. We cross-compiled for x86-64
with AVX2 enabled and checked the assembly, but did not time it on x86 hardware.
To repeat the comparison, build the example at both revisions, save the two
executables separately and run each with the same arguments:

```sh
cargo build --release -p ferrolex-hunspell --example measure_speed
target/release/examples/measure_speed target/compatibility/results/catalog en_US de_DE de_AT
```

On an AVX2-capable x86-64 host, set `RUSTFLAGS="-C target-feature=+avx2"` for
both builds to test the 16-entry batches. Other builds use eight entries.

## Catalog comparison in Lucene mode

These measurements predate ferrolex-words v0.3.0. See the [current quality comparison](catalog-quality.md) for all 39 locales.
In Lucene mode, ferrolex checked words and found suggestions faster than Apache Lucene and Hunspell for
every dictionary measured here. In the median, it checks words
3.5 times as fast as Lucene and 2.9 times as fast as Hunspell, and it finds suggestions 4.2
and 7.7 times as fast. It also loads every dictionary faster than Lucene. Hunspell loads
most of them faster than ferrolex.

These timings exclude the additional search and ranking used by default.
Each cell shows ferrolex / Lucene / Hunspell. Lower is better.

| Dictionary | Check a word (µs) | Suggest (ms) | Load (ms) |
| --- | ---: | ---: | ---: |
| `ar` | 4.39 / 10.20 / 10.60 | 5.3 / 33.0 / 63.8 | 148 / 761 / 236 |
| `bn_BD` | 11.81 / 30.23 / 23.74 | 12.8 / 38.8 / 60.6 | 39 / 255 / 27 |
| `cs_CZ` | 2.47 / 4.57 / 7.09 | 14.9 / 64.1 / 78.7 | 89 / 414 / 76 |
| `da_DK` | 34.40 / 53.41 / 825.92 | 5.8 / 407.9 / 69.5 | 71 / 387 / 61 |
| `de_AT` | 9.92 / 14.60 / 25.74 | 23.3 / 45.7 / 139.5 | 121 / 711 / 88 |
| `de_CH` | 6.55 / 14.05 / 24.29 | 10.9 / 41.0 / 103.5 | 108 / 425 / 91 |
| `de_DE` | 5.80 / 12.98 / 26.02 | 9.9 / 67.4 / 107.0 | 104 / 464 / 100 |
| `el_GR` | 0.62 / 1.98 / 1.38 | 14.4 / 108.2 / 236.2 | 313 / 572 / 208 |
| `en_GB` | 1.03 / 3.72 / 3.57 | 2.8 / 9.0 / 84.1 | 36 / 431 / 31 |
| `en_US` | 1.30 / 4.58 / 2.35 | 1.7 / 4.8 / 8.2 | 16 / 244 / 11 |
| `es_ES` | 0.91 / 8.13 / 2.84 | 4.2 / 43.0 / 29.2 | 22 / 681 / 25 |
| `fa_IR` | 0.89 / 5.53 / 3.01 | 12.3 / 28.6 / 28.9 | 37 / 280 / 34 |
| `fr_FR` | 1.30 / 7.07 / 8.67 | 5.1 / 436.8 / 108.6 | 40 / 617 / 32 |
| `hi_IN` | 0.60 / 2.51 / 1.61 | 2.7 / 16.0 / 25.7 | 92 / 364 / 49 |
| `hu_HU` | 6.43 / 29.07 / 60.41 | 8.6 / 33.7 / 44.8 | 82 / 460 / 88 |
| `id_ID` | 0.48 / 3.77 / 0.77 | 1.2 / 3.8 / 7.0 | 11 / 151 / 6 |
| `it_IT` | 0.98 / 11.51 / 2.41 | 7.8 / 60.6 / 44.4 | 37 / 461 / 27 |
| `ko_KR` | 3.08 / 6.14 / 15.82 | 19.7 / 42.4 / 120.9 | 167 / 808 / 364 |
| `nl_NL` | 4.18 / 13.41 / 194.19 | 49.9 / 159.1 / 93.9 | 85 / 447 / 59 |
| `pl_PL` | 3.76 / 9.32 / 8.99 | 10.3 / 68.7 / 139.3 | 186 / 706 / 134 |
| `pt_BR` | 0.55 / 10.58 / 1.38 | 2.8 / 55.5 / 28.0 | 18 / 326 / 12 |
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
  and Clang with `-O2`. Danish and the eleven ferrolex-words dictionaries were measured
  on 2026-12-28 on the same processor model with macOS 27.3.1. Some measurements
  for different locales ran concurrently. Lucene is version 10.6.1, Hunspell is commit
  [`5c3bd546`](https://github.com/hunspell/hunspell/commit/5c3bd54650936e0546b843f0d99be7fe8033a3a8).

To repeat it, let Lucene write down its results first
([Compatibility testing](compatibility-testing.md#running-the-comparison)), then run:

```sh
FERROLEX_LUCENE_ORDER=1 reference/measure.sh target/compatibility/results/catalog
```

## What to expect

- **Loading** happens once. Keep the dictionary instead of loading it again for every
  text. A dictionary can be used by several threads at the same time.
- **The first suggestion** takes up to 0.2 seconds longer, because it builds an index of
  the dictionary. For most languages, it is less than 0.05 seconds. After 32 suggestions,
  the next one takes up to 0.3 seconds longer to
  [speed up all later ones](#suggestions-without-ranking-data).
- **Single suggestions** can take much longer than the average, most of all for long
  words in languages with compounds, such as Dutch and German. By default, the search
  stops after 250 ms and returns what it has found. See
  [Suggestions](suggestions.md) for how to change that.
- **Texts**: on the same machine, `ferrolex check` reads an English text of 4.8 MB with
  600,000 words in 0.2 seconds, including the time to load the dictionary.
- **Node.js**: a call of `check` takes about half a microsecond for English words, so
  there is no need to pass several words at once.

## Loading dictionaries with ranking data

These measurements include the frequency table, error model and expanded
search indexes from [the three ranking bundles](suggestions.md#dictionary-bundles-with-learned-ranking).
The earlier Lucene comparison uses plain dictionaries. The table compares
commit `ad0237f` with compact indexes on the same Mac. Each value is the
median of five fresh release processes. Peak RSS covers the whole process,
including input buffers. Timing starts after reading the affix and dictionary
bytes and includes reading both ranking files.

| Locale | Load (ms) | Peak RSS at load (MiB) | Load through first result (ms) | Peak RSS through first result (MiB) |
| --- | ---: | ---: | ---: | ---: |
| en_US | 52.4 → 38.4 | 22.2 → 18.4 | 63.3 → 50.2 | 25.1 → 24.3 |
| de_DE | 292.2 → 195.1 | 76.9 → 65.5 | 342.5 → 249.8 | 101.8 → 89.1 |
| de_AT | 288.8 → 195.2 | 77.2 → 63.7 | 349.2 → 253.7 | 100.5 → 91.2 |

The loader borrows frequency keys from one buffer and builds the affix
index alongside the root index for dictionaries of at least 256 KiB when
it can start a worker. Prefix IDs use three bytes. Multi-edit search scans
contiguous masks before looking up text by ID. The indexes are ready when
loading returns. The first suggestion still initializes the Hunspell caches.
The first query alone took 11.8 → 11.8 ms for English and 56.6 → 55.8 ms
and 57.2 → 59.9 ms for the two German locales. One query per process
does not measure steady-state throughput.

In the CLI, only `suggest` and `analyze --suggest` load this data. Checking one
word used to load it as well. We compared release builds of `5c96685` and
the change on an Apple M1 Ultra. Each value is the median of 12 processes
in alternating order, on a machine that was busy with other work.

| Dictionary | Check one word (ms) | Peak RSS (MiB) |
| --- | ---: | ---: |
| `en_US` | 53.0 → 20.8 | 46 → 10 |
| `de_DE` | 232.2 → 112.3 | 137 → 30 |
| `de_AT` | 239.5 → 113.7 | 137 → 31 |

Build the example and run it with each unpacked bundle. On macOS,
`/usr/bin/time -l` reports peak RSS in bytes. The example prints import
and first-query times separately in microseconds. Omit the query to measure
loading only. Use `advertisment` for English and `Vorschalg` for German.

```sh
cargo build --release -p ferrolex-hunspell --example measure_bundle
bin=target/release/examples/measure_bundle
aff=target/bundles/de_DE/de_DE.aff
/usr/bin/time -l "$bin" "$aff"
/usr/bin/time -l "$bin" "$aff" Vorschalg
"$bin" "$aff" tests/data/misspellings-blind.tsv > target/de_DE.order
```

With a TSV argument the example prints complete ordered lists without a
timeout. Using the same driver for both revisions, the outputs matched byte
for byte for 1,080 synthetic errors and 4,096 observed errors.

## Suggestions without ranking data

Dictionaries with ranking data build an index of similar words while loading. The others
now get the same index after 32 searches. Building it takes about as long as it saves in
20 to 40 more searches, so a program that only needs a few suggestions does not pay for it.
The suggestions stay the same.

We compared release builds of `eb5d49b` and the change, which also builds the index on
several threads, on an Apple M1 Ultra. Each process searched suggestions for 100 synthetic
errors without a time limit. The median covers the searches after the index was built. The
one-time cost is that of search 33. Times are the fastest of seven processes, because the
machine was busy with other work. Peak RSS is their median.

| Dictionary | Median search (ms) | One-time cost (ms) | Peak RSS (MiB) |
| --- | ---: | ---: | ---: |
| `en_US` | 0.88 → 0.07 | 12 | 11 → 24 |
| `de_DE` | 2.78 → 0.21 | 67 | 56 → 118 |
| `cs_CZ` | 4.06 → 0.43 | 89 | 54 → 135 |
| `fr_FR` | 1.62 → 0.37 | 30 | 23 → 47 |
| `pl_PL` | 3.43 → 0.35 | 140 | 78 → 208 |
| `hu_HU` | 2.79 → 1.42 | 30 | 42 → 65 |
| `ar` | 1.94 → 1.02 | 59 | 58 → 95 |
| `nn_NO` | 8.07 → 0.97 | 186 | 90 → 273 |
| `nb_NO` | 9.67 → 3.77 | 228 | 128 → 328 |

All 19 dictionaries that we compared returned the same suggestions as before for 150
errors each.

## Experimental search

### Original index

On an Apple M1 Ultra, we measured the 360 synthetic blind cases per locale
with ferrolex-words v0.2.0 and the [frequency tables](suggestions.md#blind-evaluation-of-frequency-ranking).
These inputs differ from the generated timing sample above. Each row averages
two fresh release processes, with the mode order reversed on the second pass.
Setup includes loading the dictionary and any tables and building the optional
index. We warmed the suggestion cache with one query before timing. The p95
column averages the two runs' 95th percentiles. RSS includes the whole process.

| Locale | Mode | Setup (ms) | Mean (ms) | p95 (ms) | Peak RSS (MiB) |
| --- | --- | ---: | ---: | ---: | ---: |
| en_US | default | 12 | 0.99 | 1.40 | 9.4 |
| en_US | roots | 61 | 1.50 | 2.35 | 23.2 |
| en_US | forms | 60 | 1.58 | 2.51 | 21.1 |
| de_DE | default | 100 | 2.90 | 6.97 | 51.5 |
| de_DE | roots | 251 | 3.87 | 8.80 | 88.4 |
| de_DE | forms | 277 | 4.77 | 12.98 | 89.7 |
| de_AT | default | 100 | 5.04 | 11.32 | 57.0 |
| de_AT | roots | 243 | 6.22 | 13.49 | 88.0 |
| de_AT | forms | 242 | 7.14 | 16.87 | 85.5 |

The default runs without a deadline for this comparison. The `roots` mode adds
the frequency table, error model and two-edit index. Roots sharing the same
seven-character prefix now share one set of deletion keys. The `forms` mode
also checks inflected words and compounds on demand. This mostly affects
slower queries. Small RSS differences between the two experiments vary by run.

### Compact index

The index now borrows dictionary roots and groups prefix IDs into contiguous
buckets in two passes. The first counts entries and the second fills each
bucket. This avoids sorting all deletion keys and retaining a key alongside
each ID. We still verify the full distance, so hash collisions only add work.
The old and new indexes returned identical ordered root lists on all 1,466 inputs.

We repeated the comparison on the same machine and inputs. Each locale ran
in the order old, forms, ranked, ranked, forms, old. Here `old` means the
`forms` binary from #380. The new `forms` mode isolates the index change.
The `ranked` mode also uses the new [ranking weights](suggestions.md#ranking-the-expanded-list).
Small timing differences between these last two modes may be noise.

| Locale | Mode | Setup (ms) | Mean (ms) | p95 (ms) | Peak RSS (MiB) |
| --- | --- | ---: | ---: | ---: | ---: |
| en_US | old | 63.2 | 1.59 | 2.54 | 21.9 |
| en_US | forms | 38.2 | 1.16 | 1.70 | 19.1 |
| en_US | ranked | 39.5 | 1.19 | 1.73 | 20.7 |
| de_DE | old | 250.9 | 4.54 | 11.92 | 86.2 |
| de_DE | forms | 187.2 | 3.81 | 10.50 | 74.9 |
| de_DE | ranked | 190.5 | 3.73 | 9.96 | 74.5 |
| de_AT | old | 247.4 | 7.39 | 17.25 | 89.2 |
| de_AT | forms | 189.1 | 6.25 | 16.34 | 77.9 |
| de_AT | ranked | 188.3 | 5.89 | 15.82 | 76.6 |

To measure the current modes on macOS or Linux, start in the workspace root with the three
dictionaries and the frequency tables already downloaded.

```sh
cargo build --release -p ferrolex-hunspell --example frequency_rank
cargo xtask measure-search target/dictionaries ../ferrolex-words/frequencies
```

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
