# shellcheck shell=bash
# Shared by the scripts that run Hunspell. Source it, do not run it.
#
# Compiles Hunspell at the pinned revision together with check.cxx and sets
# `hunspell_check`.

hunspell_revision=5c3bd54650936e0546b843f0d99be7fe8033a3a8
hunspell_root=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
hunspell_build=$(dirname "$(dirname "$hunspell_root")")/target/hunspell
hunspell_source="$hunspell_build/source"
hunspell_check="$hunspell_build/check"

if [[ ! -d "$hunspell_source/src" ]]; then
  mkdir -p "$hunspell_source"
  git -C "$hunspell_source" init --quiet
  git -C "$hunspell_source" fetch --quiet --depth 1 \
    https://github.com/hunspell/hunspell.git "$hunspell_revision"
  git -C "$hunspell_source" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
fi
if [[ ! "$hunspell_check" -nt "$hunspell_root/check.cxx" ]]; then
  libraries=()
  [[ $(uname) == Darwin ]] && libraries=(-liconv)
  "${CXX:-c++}" -std=c++17 -O2 -DHUNSPELL_STATIC -DBUILDING_LIBHUNSPELL \
    -I "$hunspell_source/src/hunspell" -o "$hunspell_check" \
    "$hunspell_root/check.cxx" "$hunspell_source"/src/hunspell/*.cxx \
    ${libraries[@]+"${libraries[@]}"}
fi
