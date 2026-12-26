# Robustness testing

Dictionary files and suggestion input are treated as untrusted. The regular
test suite therefore includes deterministic adversarial regression corpora;
they require no separate fuzzer installation and run on the workspace MSRV in
CI.

Property tests use `proptest` with its default persisted regression seeds. They
exercise normalization, deterministic compiled word lists, and suggestions. The
strategies are bounded so that the ordinary CI test lane remains predictable.

The corpus tests cover these boundaries:

- Hunspell dictionaries: malformed headers, counts, conditions, flags, and entries, and
  bytes that are not valid in the declared encoding. Loading either works or returns an
  error.
- Compiled dictionaries: every truncation and single-byte mutation of a valid
  artifact, followed by a fixed seeded byte corpus. Each accepted artifact is
  then fully validated and queried.
- Suggestions: empty, very long, and unusual input. The result never exceeds the
  requested number of words.

Run the focused suite with:

```sh
cargo test -p ferrolex-hunspell -p ferrolex-compiler -p ferrolex-suggest
```

## Coverage-guided fuzzing

The nightly-only `fuzz/` workspace deliberately sits outside the shipped
workspace and its MSRV contract. Its targets load arbitrary Hunspell dictionaries and
use them, check words against a dictionary with many compound rules, ask for suggestions
from mixed sources, load compiled word lists, and parse word lists, source files, and
project configurations. Minimize every finding and add it to the corpus of its target
before fixing it.

A target has to reach the code behind the first checks. Random bytes never have the right
checksum, for example, so the target for compiled word lists also repairs the header of its
input. If you add a target, look at the coverage that the fuzzer reports as `cov:`.

Run a short local smoke pass with:

```sh
fuzz_toolchain=$(python3 scripts/fuzz-toolchain.py)
rustup toolchain install "$fuzz_toolchain" --profile minimal
cargo +"$fuzz_toolchain" install cargo-fuzz --locked
scripts/fuzz-smoke.sh
```

For an investigation, run one target without `-runs` and stop it manually. CI
runs the bounded smoke pass on every change and a ten-minute-per-target matrix
every Monday. The smoke pass is evidence that every fuzz boundary builds and
executes; the weekly jobs provide sustained coverage and remain a complement
to focused local campaigns.

Run the deterministic repository gate locally with
[`just gate`](../justfile). It covers the Rust workspace checks, benchmark
compilation, dependency policy, and release/package contracts without silently
downloading fixtures or tools.
The equivalent core commands are:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI has additional jobs that need the network or other platforms, for example the
[comparison with Lucene](compatibility-testing.md), fuzzing, and the Node.js package.
They are not part of the local gate.
