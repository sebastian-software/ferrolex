#!/usr/bin/env bash
# Build the core samples and reference exports. See docs/ranking-history.md for earlier classifiers.
set -euo pipefail
root=${1:?catalog study root}
prior=${2:?catalog calibration directory}
mkdir -p "$root/core"
curl -fsSL --retry 3 https://huggingface.co/datasets/chirunder/github_typo_corrections/resolve/main/data/train-00000-of-00001-aeb59e07ad0a4436.parquet -o "$root/core/github.parquet"
cargo run --manifest-path tools/Cargo.toml --release --features datasets --locked -- github "$root/core/github.parquet" >"$root/core/github.tsv"
bash scripts/core_reference.sh "$root" "$prior"
