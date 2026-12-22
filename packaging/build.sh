#!/usr/bin/env bash
# Builds the bar and every pill, and lays them out under ROOT the way they're installed (packaging/lay-out.sh).
# Used by install.sh when it builds, and by the release on GitHub (.github/workflows/release.yml).
#
#   packaging/build.sh ROOT      CARGO_TARGET_DIR: where cargo builds
set -euo pipefail
root=$(mkdir -p "$1" && cd "$1" && pwd)
cd "$(dirname "${BASH_SOURCE[0]}")/.."
cargo build --release --locked
out=${CARGO_TARGET_DIR:-target}/release
python3 packaging/pills.py catalogue --built >"$out/pills.json"
python3 packaging/licences.py >"$out/crates.txt"
packaging/lay-out.sh "$out" "$root"
