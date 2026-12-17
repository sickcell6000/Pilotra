#!/bin/sh
# Offline, supplemental bench run in a new directory. Original files stay unchanged.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
base=$(CDPATH='' cd -- "$here/../.." && pwd)
tmp=$(mktemp -d)
mkdir -p "$tmp/verify/power" "$tmp/bench" "$tmp/sense"
mkdir -p "$tmp/reports/circuits"
cp "$base/reports/circuits/pp-sweep.csv" "$tmp/reports/circuits/"
cp -R "$base/bench/src" "$base/bench/geometry" "$base/bench/circuits" "$base/bench/Cargo.toml" "$tmp/bench/"
cp -R "$base/sense/src" "$base/sense/Cargo.toml" "$tmp/sense/"
cp "$here/endpoints.rs" "$here/terminals.csv" "$here/returns.csv" "$tmp/verify/power/"
printf '\n#[cfg(test)]\nmod endpoint_study { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../verify/power/endpoints.rs")); }\n' >> "$tmp/bench/src/power/study.rs"
cd "$tmp/bench"
export ENDPOINTS="$tmp/endpoints.csv"
export CARGO_TARGET_DIR="$tmp/target"
cargo generate-lockfile --offline
cargo test --locked --offline --release post_load_contacts
test -s "$ENDPOINTS"
printf 'Result in %s\n' "$ENDPOINTS"
