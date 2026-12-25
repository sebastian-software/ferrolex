#!/usr/bin/env bash

# Measures ferrolex, Lucene, and Hunspell with the same dictionaries and words.
#
# Needs the results of reference/lucene/run.sh for the dictionaries, for example
# `target/compatibility/results/catalog`. Prints a table with the average time to check a
# word and to find suggestions and the time to load a dictionary, each for ferrolex,
# Lucene, and Hunspell. Names select single dictionaries.
set -euo pipefail
export LC_ALL=C

results=$(cd "${1:?usage: measure.sh <results of a set of dictionaries> [<name>]...}" && pwd)
shift
workspace_root=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=reference/lucene/common.sh
source "$workspace_root/reference/lucene/common.sh"
# shellcheck source=reference/hunspell/common.sh
source "$workspace_root/reference/hunspell/common.sh"
cargo build --quiet --release --manifest-path "$workspace_root/Cargo.toml" \
  -p ferrolex-hunspell --example measure_speed
ferrolex="${CARGO_TARGET_DIR:-$workspace_root/target}/release/examples/measure_speed"

if [[ $# -eq 0 ]]; then
  for expected in "$results"/expected/*/; do
    set -- "$@" "$(basename "$expected")"
  done
fi

echo '| Dictionary | Check a word (µs) | Suggest (ms) | Load (ms) |'
echo '| --- | ---: | ---: | ---: |'
for name in "$@"; do
  {
    "$ferrolex" "$results" "$name"
    java -cp "$classpath" org.apache.lucene.analysis.hunspell.MeasureSpeed "$results" "$name"
    "$hunspell_check" measure "$results" "$name"
  } | awk -v name="$name" '
    { time = $2 == "suggest:" ? $3 / 1000 : $3
      digits = $2 == "check:" ? 2 : $2 == "suggest:" ? 1 : 0
      times[$2] = times[$2] (times[$2] ? " / " : "") sprintf("%.*f", digits, time) }
    END { print "| `" name "` | " times["check:"] " | " times["suggest:"] " | " times["load:"] " |" }'
done
