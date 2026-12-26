#!/usr/bin/env bash

# Runs every fuzz target for a moment, to see that all of them still work. Needs
# cargo-fuzz and the nightly Rust that scripts/fuzz-toolchain.py prints.
set -euo pipefail

cd "$(dirname "$0")/.."
RUSTUP_TOOLCHAIN=$(python3 scripts/fuzz-toolchain.py)
export RUSTUP_TOOLCHAIN
host_target=$(rustc --version --verbose | sed -n 's/^host: //p')
# If the list is part of the loop, Bash ignores that the command has failed.
targets=$(cargo fuzz list)
if [[ -z $targets ]]; then
  echo "There are no fuzz targets." >&2
  exit 1
fi
new_inputs=$(mktemp -d)
trap 'rm -rf "$new_inputs"' EXIT
for target in $targets; do
  # New inputs go to the first directory, so the corpus in the repository stays as it is.
  mkdir "$new_inputs/$target"
  # The names of new functions are not needed, and looking them up can hang on macOS.
  cargo fuzz run "$target" --target "$host_target" \
    "$new_inputs/$target" "fuzz/corpus/$target" -- -runs=256 -print_funcs=0
done
