#!/usr/bin/env bash

# Compares the first suggestions of the checkout with those of another commit.
#
# Always uses the samples in tests/data. Add other lists of pairs, such as external
# corpora or the regression tests of ferrolex-words, as arguments. The bundles are
# directories such as en_US with an unpacked dictionary and its ranking data.
# Paths are relative to the repository. See docs/ranking-workflow.md.
set -euo pipefail

base=${1:?usage: compare-ranking.sh <commit> <bundles> [<pairs.tsv>...]}
bundles=${2:?usage: compare-ranking.sh <commit> <bundles> [<pairs.tsv>...]}
shift 2
cd "$(dirname "$0")/.."

baseline=$(mktemp -d)
trap 'git worktree remove --force "$baseline"' EXIT
git worktree add --quiet --detach "$baseline" "$base"

build() {
  cargo build --quiet --locked --release --manifest-path "$1/Cargo.toml" \
    --target-dir "$2" -p ferrolex-hunspell --example measure_bundle
}
build "$baseline" target/ranking-base &
build . target
wait $!

program=release/examples/measure_bundle
cargo xtask compare-ranking "target/ranking-base/$program" "target/$program" \
  "$bundles" tests/data/*.tsv "$@"
