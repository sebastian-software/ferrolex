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
  catalog=$(ferrolex dictionary list)
  if [[ -z "$catalog" ]]; then
    echo "the catalog is empty" >&2
    exit 1
  fi
  while read -r locale _; do
    locales+=("$locale")
  done <<< "$catalog"
fi

# The server sometimes answers with an error although the file exists.
fetch() {
  local attempt
  for attempt in 1 2 3 4; do
    if ferrolex dictionary fetch "$1" --cache "$cache"; then
      return
    fi
    sleep $((attempt * 10))
  done
  ferrolex dictionary fetch "$1" --cache "$cache"
}

cache=$(mktemp -d)
trap 'rm -rf "$cache"' EXIT
for locale in "${locales[@]}"; do
  fetch "$locale"
  mv "$cache/$locale"/*.aff "$cache/$locale"/*.dic "$target"
done
