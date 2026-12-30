#!/usr/bin/env bash
# Start from the first-choice study with its frozen source files.
set -euo pipefail
root=${1:?study directory}
tables=${2:?ferrolex-words frequencies directory}
python3 -B scripts/choice_reserve.py "$root"
target/release/examples/catalog_probes "$root/all35" "$root/choice-test/core/input" en_US
uv run --no-project --with rapidfuzz==4.0.1 python -B scripts/catalog_vectors.py \
  "$root/choice-test" "$root" "$tables" en_US --recover >"$root/choice-test/vectors"
uv run --no-project --with pyarrow==27.0.0 python -B scripts/first_context.py \
  "$root" --fresh >"$root/core/choice-context.jsonl"
OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 uv run --no-project \
  --with scikit-learn==1.7.2 --with rapidfuzz==4.0.1 python -B scripts/choice_challenger.py \
  "$root" >"$root/core/choice-models.jsonl"
python3 -B scripts/choice_report.py "$root" "$tables"
