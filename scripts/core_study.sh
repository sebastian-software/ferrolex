#!/usr/bin/env bash
# Run after the catalog and MERLIN exports described in docs/core-ranking.md.
set -euo pipefail
export root=${1:?study directory}
prior=${2:?prior catalog run}
export tables=${3:?ferrolex-words frequencies directory}
mkdir -p "$root/core/vectors"
curl -fsSL --retry 3 https://huggingface.co/datasets/chirunder/github_typo_corrections/resolve/main/data/train-00000-of-00001-aeb59e07ad0a4436.parquet -o "$root/core/github.parquet"
uv run --no-project --with pyarrow==27.0.0 --with lingua-language-detector==2.2.0 \
  python -B scripts/core_github.py "$root/core/github.parquet" >"$root/core/github.tsv"
bash scripts/core_reference.sh "$root" "$prior"
for file in "$root"/core/input/*.cases; do basename "$file" .cases; done |
  xargs -P 5 -n1 bash -euo pipefail -c '
    python3 -B scripts/catalog_vectors.py "$root" "$prior" "$tables" "$0" --core >"$root/core/vectors/$0"
  '
OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 uv run --no-project --with scikit-learn==1.7.2 \
  python -B scripts/core_ranking.py "$root" >"$root/core/scores"
python3 -B scripts/core_report.py <"$root/core/scores"
