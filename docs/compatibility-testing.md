# Compatibility testing

With extended suggestions disabled, the Hunspell engine is compared with Apache Lucene, from which it is ported, and with the
test suite of Hunspell. Normal tests cover Lucene's own test cases, which are part of
this repository. The complete comparison needs Java and downloads.

## Running the comparison

```sh
just parity en_US de_DE de_AT hu_HU ar
```

This needs Java 25, Git, and network access. Without locales, all dictionaries
of the [catalog](dictionary-fetching.md) are compared, which takes much longer. The
command runs `scripts/check-hunspell-compatibility.sh`, which

1. downloads the test suite of Hunspell and the dictionaries,
2. generates 100 small dictionaries with random directives
   (`cargo xtask random`),
3. lets Lucene write down what it does with them (`reference/lucene/run.sh`),
4. runs the tests of `ferrolex-hunspell` with the results, and
5. measures the [quality of the suggestions](suggestions.md#quality), with and without
   [ranking data](suggestions.md#dictionary-bundles-with-learned-ranking), if the
   dictionaries `en_US`, `de_DE`, and `de_AT` are there.

A difference fails the test and is printed with the dictionary, the word, and both
answers.

Java 25 is required because the character tables of Java are part of Lucene's behavior.
The tables in `char_data.rs` and `charset_data.rs` are generated from it with
`reference/lucene/generate-tables.sh`.

## What is compared

For every dictionary, the reference program selects entries, derives inflected forms from
them, changes their capitalization, joins them, and adds misspellings. The selection is
the same in every run. For these words, the test compares

- the content of the loaded dictionary,
- whether a word is accepted and from which entries it is derived,
- the complete list of suggestions,
- the generated word forms and the compact description of word lists, which are only used
  in tests, and
- the detection of impossible letter combinations.

In addition, there are tests for the conversion of malformed UTF-8 and for the conditions
of affix rules with several hundred thousand combinations.

The comparison also runs the small dictionaries in `reference/lucene/fixtures`.
The surrogate test uses an emoji prefix flag like those in Spanish. Lucene can return
one half of the flag when compressing words. In the compression report, both programs
print U+FFFD for each surrogate code unit. The entry comparison still checks the
numeric value of every flag.

The random dictionaries combine directives that no real dictionary uses together. The same
seed always gives the same dictionaries. Others are compared with

```sh
cargo xtask random target/random/dictionaries 300 2
reference/lucene/run.sh target/random/results "random=$PWD/target/random/dictionaries"
FERROLEX_LUCENE_PARITY="$PWD/target/random/results" \
  cargo test --release -p ferrolex-hunspell --lib -- --ignored parity
```

where 300 is the number of dictionaries and 2 the seed.

`FERROLEX_LUCENE_SAMPLE` sets the number of dictionary entries and misspelled words for
each dictionary, by default `1500 300`. Words on which Lucene spends more than five
seconds are skipped, and the output says how many. The comparison fails if more than a
tenth of the words were skipped, or if one of the points above was not compared at all.

## Running single steps

The comparisons are ignored by `cargo test` unless they are requested with `--ignored` or
`--include-ignored`. They read three environment variables:

| Variable | Content |
| --- | --- |
| `FERROLEX_LUCENE_PARITY` | Directory with the results of `reference/lucene/run.sh` |
| `FERROLEX_LUCENE_PARITY_ONLY` | Compares only the dictionary with this name, no matter how many of its words were skipped |
| `FERROLEX_HUNSPELL_SUITE` | Directory with the test files of Hunspell |

```sh
FERROLEX_LUCENE_PARITY="$PWD/target/compatibility/results" \
  FERROLEX_LUCENE_PARITY_ONLY=en_US \
  cargo test --release -p ferrolex-hunspell --lib -- --ignored parity --nocapture
```

## Comparing with Hunspell

`reference/hunspell/compare.sh` compiles Hunspell and prints the table in
[Compatibility](compatibility.md#dictionaries-of-the-catalog):

```sh
reference/hunspell/compare.sh target/compatibility/results/catalog
```

## In CI

The *Hunspell compatibility gate* compares four dictionaries and the random ones with a
small sample on every change to the code. All dictionaries are compared once a week and
before every release.

## Third-party files

The dictionaries and the test suite of Hunspell have other licenses than ferrolex. The
scripts download them at pinned revisions. They must not be committed. The files in
`crates/ferrolex-hunspell/fixtures/lucene` belong to the tests of Apache Lucene and have
the same license as ferrolex.
