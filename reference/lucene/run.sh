#!/usr/bin/env bash

# Lets Lucene write down what it does, so that ferrolex can be compared with it.
#
# The results for Lucene's own test dictionaries are always written. More sets are
# directories with `.aff` and `.dic` files. FERROLEX_LUCENE_SAMPLE sets how many
# dictionary entries and how many misspelled words of each dictionary are used.
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "usage: run.sh <output> [<name>=<directory with dictionaries>]..." >&2
  exit 2
fi
mkdir -p "$1"
output=$(cd "$1" && pwd)
shift
# shellcheck source=reference/lucene/common.sh
source "$(dirname "$0")/common.sh"
read -r -a sample <<< "${FERROLEX_LUCENE_SAMPLE:-1500 300}"

run_java() {
  local program=$1
  shift
  java -cp "$classpath" "org.apache.lucene.analysis.hunspell.$program" "$@"
}

run_java WritePrimitives "$output/primitives"
for set in "lucene=$workspace_root/crates/ferrolex-hunspell/fixtures/lucene" \
  "regression=$reference_root/fixtures" "$@"; do
  name=${set%%=*}
  directory=${set#*=}
  mkdir -p "$output/$name/dictionaries"
  # With `+`, a failed copy is an error of `find`.
  # shellcheck disable=SC2016 # expanded by the inner shell
  find "$directory" -maxdepth 1 -type f \
    \( -name '*.aff' -o -name '*.dic' -o -name '*.good' -o -name '*.wrong' \) \
    -exec sh -c 'target=$1; shift; cp "$@" "$target"' copy "$output/$name/dictionaries" {} +
  run_java WriteExpectations "$output/$name/dictionaries" "$output/$name/expected" "${sample[@]}"
done

echo "Compare with: FERROLEX_LUCENE_PARITY=$output cargo test --release -p ferrolex-hunspell --lib -- --ignored parity"
