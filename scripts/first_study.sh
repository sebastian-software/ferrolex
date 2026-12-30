#!/usr/bin/env bash
# Run after core_recovery.sh with the same inputs and a local MERLIN archive.
set -euo pipefail
export root=${1:?study directory}
export tables=${2:?ferrolex-words frequencies directory}
python3 -B scripts/first_holdout.py "$root"
mkdir -p "$root/first-holdout/core/recovery"
for locale in de_DE en_US; do
  target/release/examples/catalog_probes "$root/all35" "$root/first-holdout/core/input" "$locale"
  uv run --no-project --with rapidfuzz==4.0.1 python -B scripts/catalog_vectors.py \
    "$root/first-holdout" "$root" "$tables" "$locale" --recover >"$root/first-holdout/core/recovery/$locale"
done
uv run --no-project --with pyarrow==27.0.0 python -B scripts/first_context.py "$root" >"$root/core/first-context.jsonl"
OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 uv run --no-project --with scikit-learn==1.7.2 \
  python -B scripts/first_choice.py "$root" >"$root/core/first-models.jsonl"
python3 -B scripts/first_report.py "$root" "$tables"
