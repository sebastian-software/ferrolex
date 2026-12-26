#!/usr/bin/env bash

# Downloads the test suite of Hunspell at a pinned commit. The files have other
# licenses than ferrolex, so they are never written into the repository.
set -euo pipefail

target=${1:?usage: fetch-hunspell-suite.sh <directory>}
revision=5c3bd54650936e0546b843f0d99be7fe8033a3a8

mkdir -p "$target"
git -C "$target" init --quiet
git -C "$target" fetch --quiet --depth 1 https://github.com/hunspell/hunspell.git "$revision"
git -C "$target" -c advice.detachedHead=false checkout --quiet FETCH_HEAD -- tests

echo "Test with: FERROLEX_HUNSPELL_SUITE=$(cd "$target" && pwd)/tests cargo test --release -p ferrolex-hunspell --lib -- --ignored hunspell_suite"
