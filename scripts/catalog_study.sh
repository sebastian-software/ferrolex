#!/usr/bin/env bash
# Run from the repository root with a built words checkout and a prior catalog run.
set -euo pipefail
words=$(cd "${1:?ferrolex-words checkout}" && pwd)
prior=$(cd "${2:?catalog_ranking output}" && pwd)
root=${3:-target/catalog-study}
mkdir "$root"
mkdir "$root"/{bench39,all35,wf39,ud39,score,external}
source reference/hunspell/common.sh
source reference/lucene/common.sh
ln -s "$hunspell_build" "$root/hunspell"
node --input-type=module - "$words" "$root" <<'JS'
import { copyFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
const [, , words, root] = process.argv;
const { readLanguage, wantedLocales } = await import(pathToFileURL(words + "/scripts/languages.mjs"));
for (const locale of wantedLocales([])) {
  const { tests, included } = readLanguage(locale);
  const pairs = [...tests.typos, ...(included?.tests.typos ?? [])];
  writeFileSync(root + "/bench39/" + locale + ".cases", pairs.map(pair => pair.join("\t")).join("\n") + "\n");
  for (const ext of [".aff", ".dic"]) {
    copyFileSync(words + "/dist/" + locale + "/" + locale + ext, root + "/all35/" + locale + ext);
  }
}
JS
curl -fsSL --retry 3 https://dl.fbaipublicfiles.com/nllb/flores200_dataset.tar.gz -o "$root/flores.tar.gz"
python3 scripts/flores_samples.py "$root/flores.tar.gz" "$root/bench39" "$prior"
while read -r code checksum url; do
  file="$root/ud39/$code.conllu"
  curl -fsSL --retry 3 "$url" -o "$file"
  echo "$checksum  $file" | shasum -a 256 -c - >&2
done <scripts/catalog_ud.tsv
uv run --no-project --with wordfreq==3.1.1 python - "$root" <<'PY'
from itertools import islice
from pathlib import Path
import sys
from wordfreq import available_languages, iter_wordlist
root = Path(sys.argv[1])
for code in sorted({p.name[:2] for p in (root / "bench39").glob("*.cases")}):
    if code in available_languages():
        words = islice(iter_wordlist(code), 50000)
        (root / "wf39" / f"{code}.txt").write_text("\n".join(words) + "\n", encoding="utf-8")
PY
cargo build --release -p ferrolex-hunspell --example catalog_probes
java -Djava.util.concurrent.ForkJoinPool.common.parallelism=4 -Xmx2g -cp "$classpath" \
  org.apache.lucene.analysis.hunspell.CatalogSuggestions "$root/all35" "$root/bench39"
export root prior words hunspell_check
for path in "$root"/bench39/*.cases; do basename "$path" .cases; done |
  xargs -P 5 -n1 bash -euo pipefail -c '
    locale=$0
    base="$root/bench39/$locale"
    dict="$root/all35/$locale"
    cut -f1 "$base.cases" | "$hunspell_check" all "$dict.aff" "$dict.dic" >"$base.hunspell"
    target/release/examples/catalog_probes "$root/all35" "$root/bench39" "$locale"
    python3 scripts/catalog_study.py "$root" "$words/frequencies" "$locale" >"$root/score/$locale"
    python3 scripts/catalog_external.py "$root" "$prior" "$words/frequencies" "$locale" >"$root/external/$locale"
  '
python3 scripts/catalog_report.py "$root"
