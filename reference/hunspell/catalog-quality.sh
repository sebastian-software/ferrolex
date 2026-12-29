#!/usr/bin/env bash
# Score both engines on the same ferrolex-words release and regression pairs.
set -euo pipefail
words=$(cd "${1:?pass the ferrolex-words checkout}" && pwd)
cd "$(dirname "$0")/../.."
source reference/hunspell/common.sh
mkdir -p target/catalog-quality
cargo run --quiet --release -p ferrolex-dictionaries --example dictionary_archives -- fetch target/catalog-quality
node --input-type=module - "$words" <<'JS'
import { writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
const root = process.argv[2];
const { readLanguage, wantedLocales } = await import(pathToFileURL(root + "/scripts/languages.mjs"));
for (const locale of wantedLocales([])) {
  const { tests, included } = readLanguage(locale);
  const pairs = [...tests.typos, ...(included?.tests.typos ?? [])];
  writeFileSync("target/catalog-quality/" + locale + ".txt", pairs.map(([word]) => word).join("\n") + "\n");
  writeFileSync("target/catalog-quality/" + locale + ".tsv", pairs.map(pair => pair.join("\t")).join("\n") + "\n");
}
JS
cargo run --quiet --release --example catalog_quality -- target/catalog-quality "$hunspell_check" "${@:2}"
