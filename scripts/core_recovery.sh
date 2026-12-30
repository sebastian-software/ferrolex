#!/usr/bin/env bash
# Measure shortlist coverage directly from current core exports.
set -euo pipefail
cargo xtask coverage-report "${1:?catalog study root}/core/input"
