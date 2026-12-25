#!/usr/bin/env bash

# Publishes the npm packages: first one for every platform, then the one that users
# install. Expects the built addons in crates/ferrolex-node/artifacts. Versions that npm
# already has are skipped, so an interrupted release can be repeated.
#
# With --dry-run, it only packs them. CI does that for every change, so a release does
# not run these steps for the first time.
set -euo pipefail

case "${1:-}" in
  "") is_dry_run=false ;;
  --dry-run) is_dry_run=true ;;
  *)
    echo "usage: publish-node-packages.sh [--dry-run]" >&2
    exit 2
    ;;
esac

cd "$(dirname "$0")/../crates/ferrolex-node"
npm run create-npm-dirs
npm run artifacts

packages=$(node -p 'Object.keys(require("./npm/root/package.json").optionalDependencies).join("\n")')
directories=()
for package in $packages; do
  platform=${package#@ferrolex/node-}
  test -s "npm/$platform/package.json"
  test -s "npm/$platform/ferrolex_node.$platform.node"
  directories+=("./npm/$platform")
done

for directory in "${directories[@]}" ./npm/root; do
  if $is_dry_run; then
    npm pack --dry-run "$directory"
    continue
  fi
  package=$(node -p 'const p = require(process.argv[1] + "/package.json"); p.name + "@" + p.version' "$directory")
  if [[ -n "$(npm view "$package" version 2>/dev/null)" ]]; then
    echo "$package is already published"
  else
    npm publish --access public --provenance "$directory"
  fi
done
