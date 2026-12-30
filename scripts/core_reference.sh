#!/usr/bin/env bash
set -euo pipefail
source reference/hunspell/common.sh
source reference/lucene/common.sh
export root=${1:?study directory}
prior=${2:?prior catalog run}
python3 -B scripts/core_inputs.py "$root" "$prior" >&2
cargo build --release -p ferrolex-hunspell --example catalog_probes
mkdir -p "$root/core/reference"
for file in "$root"/core/input/*.cases; do
  locale=$(basename "$file" .cases)
  head -n 100 "$file" >"$root/core/reference/$locale.cases"
done
export hunspell_check
for file in "$root"/core/input/*.cases; do basename "$file" .cases; done |
  xargs -P 5 -n1 bash -euo pipefail -c '
    target/release/examples/catalog_probes "$root/all35" "$root/core/input" "$0"
    cut -f1 "$root/core/reference/$0.cases" | "$hunspell_check" all "$root/all35/$0.aff" "$root/all35/$0.dic" >"$root/core/reference/$0.hunspell"
  '
java -Djava.util.concurrent.ForkJoinPool.common.parallelism=4 -Xmx2g -cp "$classpath" \
  org.apache.lucene.analysis.hunspell.CatalogSuggestions "$root/all35" "$root/core/reference"
