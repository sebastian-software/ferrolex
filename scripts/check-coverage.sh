#!/usr/bin/env bash

# Runs the tests of the workspace and fails if they cover too few lines. Needs
# cargo-llvm-cov 0.9 and the llvm-tools component.
set -euo pipefail

# The badge in README.md.src shows this number.
minimum=92
# These tests need downloads and only run in the comparison with Lucene.
ignored='ferrolex-hunspell/src/(lucene_tests/hunspell_suite\.rs|parallel\.rs|parity\.rs)'

cd "$(dirname "$0")/.."
cargo llvm-cov --workspace --all-features --locked --no-report

# Without `--workspace`, the report only covers the root package.
report=(cargo llvm-cov report --workspace --ignore-filename-regex "$ignored")
"${report[@]}"
percent=$("${report[@]}" --json --summary-only |
  python3 -c 'import json, sys; print("%.2f" % json.load(sys.stdin)["data"][0]["totals"]["lines"]["percent"])')
echo "Line coverage: $percent% (at least $minimum%)" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
"${report[@]}" --fail-under-lines "$minimum" >/dev/null
