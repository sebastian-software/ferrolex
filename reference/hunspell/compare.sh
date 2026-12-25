#!/usr/bin/env bash

# Shows how often Hunspell itself disagrees with Lucene, and so with ferrolex.
#
# Needs the results of reference/lucene/run.sh for the dictionaries, for example
# `target/parity/catalog`. Prints a table with the share of words that only one of
# the two accepts, and the share of misspelled words with the same first suggestion.
set -euo pipefail
export LC_ALL=C

results=${1:?usage: compare.sh <results of a set of dictionaries>}
workspace_root=$(cd "$(dirname "$0")/../.." && pwd)
build="$workspace_root/target/hunspell"
revision=5c3bd54650936e0546b843f0d99be7fe8033a3a8

if [[ ! -x "$build/check" ]]; then
  mkdir -p "$build/source"
  git -C "$build/source" init --quiet
  git -C "$build/source" fetch --quiet --depth 1 \
    https://github.com/hunspell/hunspell.git "$revision"
  git -C "$build/source" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
  libraries=()
  [[ $(uname) == Darwin ]] && libraries=(-liconv)
  "${CXX:-c++}" -std=c++17 -O2 -DHUNSPELL_STATIC -DBUILDING_LIBHUNSPELL \
    -I "$build/source/src/hunspell" -o "$build/check" \
    "$workspace_root/reference/hunspell/check.cxx" "$build"/source/src/hunspell/*.cxx \
    ${libraries[@]+"${libraries[@]}"}
fi

compare() {
  local name=$1 dictionary="$results/dictionaries/$1" expected="$results/expected/$1"
  local recognition suggestions
  recognition=$(cut -f1 "$expected/check.tsv" |
    "$build/check" spell "$dictionary.aff" "$dictionary.dic" |
    paste "$expected/check.tsv" - |
    awk -F '\t' '
      $2 == 1 && $3 == 0 { only_lucene++ }
      $2 == 0 && $3 == 1 { only_hunspell++ }
      END {
        printf "%d | %.2f %% | %d | %d", NR, 100 * (only_lucene + only_hunspell) / NR,
          only_lucene, only_hunspell
      }')
  suggestions=$(grep -v $'\ttimeout' "$expected/suggest.tsv" | cut -f1 |
    "$build/check" suggest "$dictionary.aff" "$dictionary.dic" |
    paste <(grep -v $'\ttimeout' "$expected/suggest.tsv") - |
    awk -F '\t' '
      { split($3, words, "\037"); same += words[1] == $4 }
      END { printf "%.0f %%", 100 * same / NR }')
  echo "| \`$name\` | $recognition | $suggestions |"
}

echo '| Dictionary | Words | Different | Only ferrolex accepts | Only Hunspell accepts | Same first suggestion |'
echo '| --- | ---: | ---: | ---: | ---: | ---: |'
rows=$(mktemp -d)
trap 'rm -rf "$rows"' EXIT
for expected in "$results"/expected/*/; do
  name=$(basename "$expected")
  compare "$name" > "$rows/$name" &
done
wait
cat "$rows"/*
