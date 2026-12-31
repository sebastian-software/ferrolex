#!/usr/bin/env bash

# Downloads dictionaries of the reviewed catalog into one directory. Both files of a
# dictionary are also in a directory with the name of its locale, together with the
# ranking data if there is any. The files have other licenses than ferrolex, so they
# are never written into the repository.
set -euo pipefail

target=${1:?usage: fetch-dictionaries.sh <directory> [<locale>...]}
shift
mkdir -p "$target"
target=$(cd "$target" && pwd)
cd "$(dirname "$0")/.."

cache=$(mktemp -d)
trap 'rm -rf "$cache"' EXIT
cargo run --quiet -p ferrolex-dictionaries --example dictionary_archives -- fetch "$cache" "$@"
cp -R "$cache"/* "$target"
mv "$cache"/*/*.aff "$cache"/*/*.dic "$target"
