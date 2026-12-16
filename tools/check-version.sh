#!/usr/bin/env bash
# Checks that a release tag such as v0.1.0 matches the version in the
# workspace's Cargo.toml, src-tauri/tauri.conf.json and package.json, so a
# release never carries files of another version (Task 26).
#
#   tools/check-version.sh v0.1.0
set -euo pipefail

tag="${1:?usage: tools/check-version.sh vX.Y.Z}"
cd "$(dirname "$0")/.."
want="${tag#v}"

# The version under [workspace.package], which every crate inherits.
cargo=$(awk '
  /^\[workspace\.package\]/ { inside = 1; next }
  /^\[/ { inside = 0 }
  inside && /^version *=/ { gsub(/^version *= *"|".*$/, ""); print; exit }
' Cargo.toml)
tauri=$(node -p "require('./src-tauri/tauri.conf.json').version")
npm=$(node -p "require('./package.json').version")

status=0
for entry in "Cargo.toml=$cargo" "src-tauri/tauri.conf.json=$tauri" "package.json=$npm"; do
  file="${entry%%=*}"
  version="${entry#*=}"
  if [ "$version" != "$want" ]; then
    echo "$file has version ${version:-(none)}, but the tag is $tag." >&2
    status=1
  fi
done
if [ "$status" -eq 0 ]; then
  echo "All three files have version $want."
fi
exit "$status"
