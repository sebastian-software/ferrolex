# Performance

## Compared with Lucene

The engine is a port of Apache Lucene's, so the two can be compared directly. The programs
`crates/ferrolex-hunspell/examples/measure_speed.rs` and
`reference/lucene/java/org/apache/lucene/analysis/hunspell/MeasureSpeed.java` load a
dictionary, check the same words, and search suggestions for the same misspellings.

## Benchmarks

```sh
cargo bench -p ferrolex-hunspell
cargo bench -p ferrolex-suggest
cargo bench -p ferrolex-core
cargo bench -p ferrolex-compiler
```

The benchmarks use generated words, so they need no dictionary. Set
`FERROLEX_BENCH_DICTIONARY` to the path of an affix file to measure a real one as well.
CI only compiles the benchmarks, because measurements on shared machines are not reliable.
