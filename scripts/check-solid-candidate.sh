#!/bin/sh
# Copyright (c) 2026 dacoden
# SPDX-License-Identifier: MPL-2.0
# Test a temporary copy with only the shared Solid switch turned on. Nothing in
# this checkout changes. No device, service or network. Never run the built
# programs from the copy: they could change a connected keyboard.
set -eu
cd "$(dirname "$0")/.."
root=$PWD
copy=$(mktemp -d)
trap 'rm -r "$copy"' EXIT
tar --exclude='.*' -cf - Cargo.toml Cargo.lock README.md docs crates scripts | tar -xf - -C "$copy"
policy=$copy/crates/glospace-protocol/src/distribution.rs
sed -i 's/^pub const SHARED_SOLID: bool = false;$/pub const SHARED_SOLID: bool = true;/' "$policy"
grep -qx 'pub const SHARED_SOLID: bool = true;' "$policy"
grep -qx 'pub const MANUAL_CONFIGURATION: bool = false;' "$policy"
export CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/solid-candidate}"
# Clients must not find a real home, runtime folder or device path.
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
mkdir "$copy/home" "$copy/run"
export HOME="$copy/home" XDG_RUNTIME_DIR="$copy/run"
unset XDG_CONFIG_HOME
cd "$copy"
cargo test --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
echo 'Shared Solid candidate checks passed.'
