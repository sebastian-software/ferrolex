#!/usr/bin/env bash
# Build exclusion lists for the external reserve.
set -euo pipefail
root=${1:?catalog study root}
curl -fsSL --retry 3 https://huggingface.co/datasets/lang-uk/WikiEdits-MultiGEC/resolve/e97c87e8caa49c12999cdf498252406a2115eae2/wikiedits_multi_gec.parquet -o "$root/wikiedits.parquet"
cargo run --manifest-path tools/Cargo.toml --release --features datasets --locked -- wiki "$root"
