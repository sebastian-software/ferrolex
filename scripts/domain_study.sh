#!/usr/bin/env bash
# Run after choice_study.sh, with a fresh domain-test directory.
set -euo pipefail
root=${1:?study directory}
tables=${2:?ferrolex-words frequencies directory}
folder="$root/domain-test"
python3 -B scripts/choice_reserve.py "$root" --second
target/release/examples/catalog_probes "$root/all35" "$folder/core/input" en_US
uv run --no-project --with rapidfuzz==4.0.1 python -B scripts/catalog_vectors.py \
  "$folder" "$root" "$tables" en_US --recover >"$folder/vectors"
OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 uv run --no-project \
  --with scikit-learn==1.7.2 --with rapidfuzz==4.0.1 python -B scripts/choice_challenger.py \
  "$root" --second >"$folder/models.jsonl"
arrow=(uv run --no-project --with pyarrow==27.0.0 python -B)
"${arrow[@]}" scripts/first_context.py "$root" --second >"$folder/context.jsonl"
"${arrow[@]}" scripts/domain_counts.py "$root" --second >"$folder/counts.jsonl"
"${arrow[@]}" scripts/domain_counts.py "$root" >"$root/core/domain.jsonl"
python3 -B scripts/domain_report.py "$root" "$tables"
