#!/usr/bin/env bash
# Verify the external reserve and export cases for the production bundle replay.
set -euo pipefail
root=${1:?catalog study root}
cargo xtask prepare reserve-run "$root"
cargo build --release -p ferrolex-hunspell --example catalog_probes
for locale in de_DE it_IT; do
  target/release/examples/catalog_probes "$root/all35" "$root/reserve-run/core/input" "$locale" --audit-external
done
cargo xtask coverage-report "$root/reserve-run/core/input"
