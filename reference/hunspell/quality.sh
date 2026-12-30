#!/usr/bin/env bash
# Score the pinned native Hunspell on the same pairs as tests/suggestion_quality.rs.
set -euo pipefail

directory=${1:?usage: quality.sh <directory with dictionaries>}
root=$(cd "$(dirname "$0")/../.." && pwd)
# shellcheck source=reference/hunspell/common.sh
source "$root/reference/hunspell/common.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

score() {
  local locale=$1 dataset=$2 prefix=$3
  awk -F '\t' -v locale="$locale" '$1 == locale { print $2 "\t" $3 }' \
    "$root/tests/data/$dataset.tsv" > "$work/pairs"
  cut -f1 "$work/pairs" | "$hunspell_check" all \
    "$directory/$locale.aff" "$directory/$locale.dic" > "$work/results"
  test -s "$work/pairs"
  test "$(wc -l < "$work/results")" -eq "$(wc -l < "$work/pairs")"
  paste "$work/pairs" "$work/results" | awk -F '\t' -v locale="$locale" -v prefix="$prefix" '
    {
      for (i = 3; i <= NF; i++) {
        if ($i != $2) continue
        first += (i == 3)
        top += (i <= 5)
        found++
        break
      }
    }
    END { printf "| %sHunspell %s | %d | %d | %d | %d |\n", prefix, locale, NR, first, top, found }'
}

for locale in en_US de_DE de_AT; do
  score "$locale" misspellings ""
  score "$locale" misspellings-holdout "Holdout "
  score "$locale" misspellings-independent "Independent "
  score "$locale" misspellings-blind "Blind "
  score "$locale" phrases "Phrases "
  score "$locale" regional "Regional "
  score "$locale" swaps "Swaps "
done
