#!/usr/bin/env bash

# Generates the Rust tables of Java's character classes and charsets.
set -euo pipefail

# shellcheck source=reference/lucene/common.sh
source "$(dirname "$0")/common.sh"
sources="$workspace_root/crates/ferrolex-hunspell/src"
java -cp "$classpath" org.apache.lucene.analysis.hunspell.GenerateTables \
  "$sources/char_data.rs" "$sources/charset_data.rs"
