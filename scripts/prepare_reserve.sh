#!/usr/bin/env bash
# Run after catalog_study.sh and the observed and pilot exports.
set -euo pipefail
root=${1:?catalog study root}
prior=${2:?catalog calibration directory}
words=${3:?built ferrolex-words checkout}
cp target/{merlin.zip,pilot.candidates,observed.tsv} "$root/"
bash scripts/core_study.sh "$root" "$prior"
for kind in first choice domain inflection wiki; do
  bash "scripts/${kind}_study.sh" "$root"
done
while IFS=$'\t' read -r digest file url; do
  curl -fsSL --retry 3 "$url" -o "$root/$file"
done <scripts/reserve_sources.tsv
cargo xtask reserve "$root" "$words" >"$root/reserve.txt"
cmp scripts/reserve_expected.txt "$root/reserve.txt"
bash scripts/reserve_study.sh "$root"
