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

cache=$(mktemp -d)
trap 'rm -rf "$cache"' EXIT
cargo run --quiet -p ferrolex-dictionaries --example dictionary_archives -- fetch "$cache" "$@"
mv "$cache"/*/*.aff "$cache"/*/*.dic "$target"
