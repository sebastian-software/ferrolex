#!/usr/bin/env bash

# Compares ferrolex with Lucene and with the test suite of Hunspell.
#
# Lucene and ferrolex use the dictionaries of the catalog, those of Hunspell's test suite,
# and 100 small dictionaries with random directives.
#
# In addition, it measures the quality of the suggestions for en_US, de_DE, and de_AT
# with and without their ranking data when all three dictionaries are present.
#
# Without locales, all dictionaries of the catalog are compared. Needs Java 25,
# Git, and network access. See docs/compatibility-testing.md.
set -euo pipefail

directory=${1:?usage: check-hunspell-compatibility.sh <directory> [<locale>...]}
shift
mkdir -p "$directory"
directory=$(cd "$directory" && pwd)
cd "$(dirname "$0")/.."

scripts/fetch-hunspell-suite.sh "$directory/suite"
scripts/fetch-dictionaries.sh "$directory/dictionaries" "$@"
cargo xtask random "$directory/random" 100
reference/lucene/run.sh "$directory/results" \
  "hunspell=$directory/suite/tests" "catalog=$directory/dictionaries" \
  "random=$directory/random"

FERROLEX_HUNSPELL_SUITE="$directory/suite/tests" \
  FERROLEX_LUCENE_PARITY="$directory/results" \
  cargo test --release -p ferrolex-hunspell --lib -- --include-ignored --nocapture

if [[ -e "$directory/dictionaries/en_US.dic" && -e "$directory/dictionaries/de_DE.dic" && -e "$directory/dictionaries/de_AT.dic" ]]; then
  FERROLEX_DICTIONARIES="$directory/dictionaries" \
    FERROLEX_BUNDLES="$directory/dictionaries" \
    cargo test --release --no-fail-fast -p ferrolex -p ferrolex-hunspell \
    --test suggestion_quality --test bundles -- --ignored --nocapture
fi
