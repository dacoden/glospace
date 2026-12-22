#!/bin/sh
# Copyright (c) 2026 dacoden
# SPDX-License-Identifier: MPL-2.0
# Run from the root of the source preview. No device, service or network required.
set -eu
policy=crates/glospace-protocol/src/distribution.rs
expected='pub const MANUAL_CONFIGURATION: bool = false;
pub const SHARED_SOLID: bool = false;'
if [ "$(sed '/^\/\//d' "$policy")" != "$expected" ]; then
    echo "Expected the fixed observation-only developer preview." >&2
    exit 1
fi
export CARGO_NET_OFFLINE=true
cargo fmt --all -- --check
cargo test --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo build --workspace --locked --offline
cargo build --locked --offline -p glospace-core --no-default-features
# Check the actual binary, including clients that share the same planner.
help=$(cargo run --quiet --locked --offline -p glospace-cli -- --help)
printf '%s\n' "$help" | grep -Fq 'Hardware changes are disabled'
printf '%s\n' 'Developer preview checks passed.'
