#!/usr/bin/env bash
set -euo pipefail
root=${1:?study directory}
tables=${2:?frequencies directory}
folder="$root/reserve-run"
python3 -B scripts/reserve_inputs.py "$root"
cargo build --release -p ferrolex-hunspell --example catalog_probes
cargo build --release -p ferrolex-suggest --example form_search
python3 -B scripts/reserve_context.py "$root" "$tables"
probe() {
  local locale=$1
  target/release/examples/catalog_probes "$root/all35" "$folder/core/input" "$locale" --audit-external
  uv run --no-project --with rapidfuzz==4.0.1 python -B scripts/catalog_vectors.py \
    "$folder" "$root" "$tables" "$locale" --recover >"$folder/$locale"
}
probe de_DE &
pid=$!
probe it_IT
wait "$pid"
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1
uv run --no-project --with scikit-learn==1.7.2 --with rapidfuzz==4.0.1 python -B scripts/reserve_report.py "$root" "$tables"
