#!/usr/bin/env bash
set -euo pipefail
root=${1:?study directory}
tables=${2:?frequencies directory}
folder="$root/wiki"
uv run --no-project --with pyarrow==27.0.0 python -B scripts/wiki_inputs.py "$root"
for locale in de_DE it_IT; do
  target/release/examples/catalog_probes "$root/all35" "$folder/core/input" "$locale"
  uv run --no-project --with rapidfuzz==4.0.1 python -B scripts/catalog_vectors.py \
    "$folder" "$root" "$tables" "$locale" --recover >"$folder/$locale"
done
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1
uv run --no-project --with scikit-learn==1.7.2 --with rapidfuzz==4.0.1 python -B scripts/wiki_report.py "$root" "$tables"
