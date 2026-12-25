#!/usr/bin/env bash

# Downloads dictionaries of the reviewed LibreOffice catalog into one directory. The
# files have other licenses than ferrolex, so they are never written into the
# repository.
set -euo pipefail

target=${1:?usage: fetch-dictionaries.sh <directory> [<locale>...]}
shift
mkdir -p "$target"
target=$(cd "$target" && pwd)
cd "$(dirname "$0")/.."

ferrolex() {
  cargo run --quiet -p ferrolex-cli -- "$@"
}

locales=("$@")
if [[ $# -eq 0 ]]; then
  while read -r locale _; do
    locales+=("$locale")
  done < <(ferrolex dictionary list)
fi

cache=$(mktemp -d)
trap 'rm -rf "$cache"' EXIT
for locale in "${locales[@]}"; do
  ferrolex dictionary fetch "$locale" --cache "$cache"
  mv "$cache/$locale"/*.aff "$cache/$locale"/*.dic "$target"
done
