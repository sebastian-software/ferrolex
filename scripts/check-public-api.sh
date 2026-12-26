#!/usr/bin/env bash

# Fails if a public API changes incompatibly although no commit says so.
#
# Release Please derives the next version from the commits. Without a `!` after the type
# of a breaking commit, the release would get a version that Cargo considers compatible.
# Needs jq and cargo-semver-checks, which finds most incompatible changes, but not all.
set -euo pipefail

base=${1:?usage: check-public-api.sh <commit to compare with>}
cd "$(dirname "$0")/.."

announced=$(git log --format=%s "$base..HEAD" | grep -E '^[a-z]+(\([^)]*\))?!: .' || true)
if [[ -n "$announced" ]]; then
  echo "These commits announce a breaking change, so every change is allowed:"
  echo "$announced"
  exit
fi

baseline=$(mktemp -d)
trap 'git worktree remove --force "$baseline"' EXIT
git worktree add --quiet --detach "$baseline" "$base"

# The published libraries of a workspace.
libraries() {
  cargo metadata --no-deps --format-version 1 --manifest-path "$1/Cargo.toml" |
    jq -r '.packages[] | select(.publish != [] and any(.targets[].kind[]; . == "lib")) | .name' |
    LC_ALL=C sort
}
before=$(libraries "$baseline")
after=$(libraries .)

removed=$(LC_ALL=C comm -23 <(echo "$before") <(echo "$after"))
if [[ -n "$removed" ]]; then
  echo "error: no commit announces that these libraries are not published any more:" >&2
  echo "$removed" >&2
  exit 1
fi
packages=()
for library in $before; do
  packages+=(--package "$library")
done
cargo semver-checks "${packages[@]}" --baseline-root "$baseline" --release-type minor
