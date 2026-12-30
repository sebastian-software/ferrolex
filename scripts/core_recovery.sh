#!/usr/bin/env bash
# Run after core_study.sh with the same frozen inputs.
set -euo pipefail
export root=${1:?study directory}
export tables=${2:?ferrolex-words frequencies directory}
mkdir -p "$root/core/recovery"
for file in "$root"/core/input/*.cases; do basename "$file" .cases; done |
  xargs -P 5 -n1 bash -euo pipefail -c '
    uv run --no-project --with rapidfuzz==4.0.1 python -B scripts/catalog_vectors.py "$root" "$root" "$tables" "$0" --recover >"$root/core/recovery/$0"
  '
OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 uv run --no-project --with scikit-learn==1.7.2 \
  python -B scripts/score_recovery.py "$root" >"$root/core/recovered"
python3 -B scripts/core_report.py --recovery <"$root/core/recovered"
