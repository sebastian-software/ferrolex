#!/usr/bin/env bash

# Compares ferrolex with Lucene and with the test suite of Hunspell.
#
# Without locales, all dictionaries of the catalog are compared. Needs Java 25, Git,
# and network access. See docs/compatibility-testing.md.
set -euo pipefail

directory=${1:?usage: check-hunspell-compatibility.sh <directory> [<locale>...]}
shift
mkdir -p "$directory"
directory=$(cd "$directory" && pwd)
cd "$(dirname "$0")/.."

scripts/fetch-hunspell-suite.sh "$directory/suite"
scripts/fetch-dictionaries.sh "$directory/dictionaries" "$@"
reference/lucene/run.sh "$directory/results" \
  "hunspell=$directory/suite/tests" "catalog=$directory/dictionaries"

FERROLEX_HUNSPELL_SUITE="$directory/suite/tests" \
  FERROLEX_LUCENE_PARITY="$directory/results" \
  cargo test --release -p ferrolex-hunspell --lib -- --nocapture
