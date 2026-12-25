# shellcheck shell=bash
# Shared by the scripts in this directory. Source it, do not run it.
#
# Compiles the Java programs against the pinned Lucene release and sets `classpath`.

lucene_version=10.6.1
reference_root=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
workspace_root=$(cd "$reference_root/../.." && pwd)
build="$workspace_root/target/lucene"

download_jar() {
  local artifact=$1 checksum=$2
  local jar="$build/jars/$artifact-$lucene_version.jar"
  if [[ ! -f "$jar" ]]; then
    local base="https://repo1.maven.org/maven2/org/apache/lucene"
    curl --fail --location --retry 3 --silent --show-error --output "$jar.part" \
      "$base/$artifact/$lucene_version/$artifact-$lucene_version.jar"
    mv "$jar.part" "$jar"
  fi
  if ! echo "$checksum  $jar" | shasum -a 256 --check --status; then
    echo "$jar does not have the expected checksum" >&2
    exit 1
  fi
}

java_version=$(java -version 2>&1 | sed -nE '1s/.*version "([0-9]+).*/\1/p')
if [[ "$java_version" != 25 ]]; then
  echo "Java 25 is required because its character tables are part of the behavior" >&2
  exit 1
fi

mkdir -p "$build/jars" "$build/classes"
download_jar lucene-core 13a83b0285b887009bc9f5c02bef91638bf762dc43a74b612cb0cbcc8fe9606c
download_jar lucene-analysis-common 5da88c28ec641d7262c18a76f45b8c0f65aefd524549168a5c0795de9098b185
javac -d "$build/classes" -cp "$build/jars/*" \
  "$reference_root"/java/org/apache/lucene/analysis/hunspell/*.java
# shellcheck disable=SC2034 # used by the scripts that source this file
classpath="$build/classes:$build/jars/*"
