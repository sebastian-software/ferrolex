#!/usr/bin/env bash
# Prepare the historical split used for exclusions. See docs/ranking-history.md for model results.
set -euo pipefail
cargo xtask prepare first-holdout "${1:?catalog study root}"
