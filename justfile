set shell := ["bash", "-eu", "-o", "pipefail", "-c"]

toolchain := `python3 scripts/workspace-rust-version.py`
fuzz_toolchain := `python3 scripts/fuzz-toolchain.py`
coverage_min_lines := `grep -m1 -oE "COVERAGE_MIN_LINES: '?[0-9]+" .github/workflows/ci.yml | tr -dc '0-9'`

# Fast feedback for the product crates most commonly changed together.
quick:
    cargo +{{toolchain}} fmt --all -- --check
    cargo +{{toolchain}} clippy --workspace --all-targets -- -D warnings
    cargo +{{toolchain}} test -p ferrolex-cli -p ferrolex-core -p ferrolex-hunspell -p ferrolex-suggest

# Deterministic CI parity. Network-, credential-, and licensed-fixture-dependent
# jobs remain explicit workflow/local commands rather than hidden prerequisites.
gate: quick
    RUSTDOCFLAGS="-D warnings" cargo +{{toolchain}} doc --workspace --no-deps
    cargo +{{toolchain}} test --workspace
    cargo +{{toolchain}} bench -p ferrolex-core --no-run
    cargo +{{toolchain}} bench -p ferrolex-compiler --no-run
    cargo +{{toolchain}} bench -p ferrolex-suggest --no-run
    cargo +{{toolchain}} bench -p ferrolex-hunspell --no-run
    FERROLEX_SUGGESTION_QUALITY_REQUIRE_APPROVED=1 cargo +{{toolchain}} test -p ferrolex-suggest --test suggestion_quality -- --nocapture
    cmp LICENSE crates/ferrolex-hunspell/LICENSE
    cmp NOTICE crates/ferrolex-hunspell/NOTICE
    cargo deny check
    python3 scripts/workspace-rust-version.py --check
    python3 scripts/check-release-version-contract.py
    python3 scripts/publish-crates.py --check
    python3 scripts/mirror-readme-footer.py --check

# The line-coverage gate exactly as CI enforces it. Stays out of `gate` because
# it needs cargo-llvm-cov and the llvm-tools-preview component; the threshold is
# read from the workflow, which is the single place that declares it.
coverage:
    cargo +{{toolchain}} llvm-cov --workspace --all-features --fail-under-lines {{coverage_min_lines}}

# Re-render the generated README surfaces. Needs Node.js and network access: the
# family block comes from the pinned Ferramenta registry, so this stays out of
# `gate`. See CONTRIBUTING.md#readme-family-block.
readme:
    mise run readme:write
    node scripts/readme-family.mjs --write
    python3 scripts/mirror-readme-footer.py

# Compare with Lucene and Hunspell's test suite. Needs Java 25 and network access.
# Name locales to compare only their dictionaries, for example `just parity en_US`.
parity *locales:
    scripts/check-hunspell-compatibility.sh target/compatibility {{locales}}

# Optional local smoke coverage; install cargo-fuzz for the pinned nightly first.
fuzz-smoke:
    for target in hunspell_import compiled_loader suggestion_input compound_evaluation analyze_source project_config word_list; do RUSTUP_TOOLCHAIN={{fuzz_toolchain}} cargo fuzz run "$$target" -- -runs=256; done
