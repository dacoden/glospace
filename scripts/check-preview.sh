#!/bin/sh
# Copyright (c) 2026 dacoden
# SPDX-License-Identifier: MPL-2.0
# Run from the root of the source. No device, service or network required. Of
# the built programs only the command line help runs. Never start the others as
# a test: this version can change the color of a connected keyboard.
set -eu
policy=crates/glospace-protocol/src/distribution.rs
expected='pub const MANUAL_CONFIGURATION: bool = false;
pub const SHARED_SOLID: bool = true;'
if [ "$(sed '/^\/\//d' "$policy")" != "$expected" ]; then
    echo "Expected a policy that allows the shared Solid color only." >&2
    exit 1
fi
export CARGO_NET_OFFLINE=true
# Programs started by the tests must not find a real home or runtime folder.
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
private=$(mktemp -d)
trap 'rm -r "$private"' EXIT
mkdir "$private/home" "$private/run"
export HOME="$private/home" XDG_RUNTIME_DIR="$private/run"
unset XDG_CONFIG_HOME
cargo fmt --all -- --check
cargo test --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo build --workspace --locked --offline
cargo build --locked --offline -p glospace-core --no-default-features
# Check the actual binary, including clients that share the same planner.
help=$(cargo run --quiet --locked --offline -p glospace-cli -- --help)
printf '%s\n' "$help" | grep -Fq 'This alpha can change the shared Solid color only.'
printf '%s\n' "$help" | grep -Fq 'Other hardware changes are disabled.'
printf '%s\n' 'Source checks passed.'
