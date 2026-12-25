#!/usr/bin/env bash
# Builds the bar and every pill, and copies them to ROOT with packaging/lay-out.sh, in the same places as when they are installed.
# install.sh uses it when it builds the bar, and .github/workflows/release.yml when it makes a release.
#
#   packaging/build.sh ROOT      set CARGO_TARGET_DIR to choose where cargo builds
set -euo pipefail
root=$(mkdir -p "$1" && cd "$1" && pwd)
cd "$(dirname "${BASH_SOURCE[0]}")/.."
cargo build --release --locked
out=${CARGO_TARGET_DIR:-target}/release
python3 packaging/pills.py catalogue --without-packages >"$out/pills.json"
python3 packaging/licences.py >"$out/crates.txt"
packaging/lay-out.sh "$out" "$root"
