# Contributing to GloSpace

## Start without hardware

Use a current stable Rust toolchain with rustfmt and Clippy. See the [build requirements](README.md#build-from-source). Populate the Cargo cache once with `cargo fetch --locked` if needed. From the source root run `sh scripts/check-preview.sh`. This offline entry point also checks the fixed policy and CLI help, and hides your home folder from the tests. Its main checks can be run separately.

```sh
cargo fmt --all -- --check
cargo test --workspace --locked --offline
cargo build --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo build -p glospace-core --no-default-features --locked --offline
```

For one area, use `cargo test --offline --locked -p glospace-protocol` or substitute a package from the [source map](docs/CONTRIBUTOR-MAP.md). UI tests render to memory. Use temporary files, synthetic identities and project-owned fixtures. Do not run device discovery, the GUI or the service as part of routine CI. The built app and CLI can change the color of a connected keyboard. Include the failing case, smallest fix and regression test. Keep unrelated refactors separate.

## Hardware testing and safety policy

- Keep saved intent, an operation plan, host submission, physical observation and independently verified readback distinct. A plausible reply or matching default cannot prove freshness.
- The alpha may change the shared Solid color and nothing else. Keep `MANUAL_CONFIGURATION` in `distribution.rs` off. Never turn it on to try another operation. Never add retries for ambiguous transfers, reset-based recovery, automatic replay or raw report escape hatches. Preserve exact model and interface checks, exclusive ownership, quarantine and polling restrictions.
- An issue, PR or maintainer review does not authorize an experiment. Start with an offline test or existing redacted observations. Do not ask contributors to interrupt power, erase settings or run unreviewed commands.
- Any future physical investigation needs a separate reviewed plan, informed device-owner authorization, one-use supervision, a known baseline, independent input, bounded queries and writes, deadlines, stop rules and a supported recovery method. Read-only requests still need side-effect review. A failed stage stops with no retry. Preserve completed evidence privately. Use the same confirmation grammar at every step, `ok` or `not ok` with an optional free-text observation or explanation. Never interpret its contents as authorization for more steps.
- Offer original code and synthetic test vectors with provenance. Cite references and applicable licenses. Do not submit proprietary binaries, copied vendor code, raw captures, real macros, private configurations or personal paths. Keep confidential findings out of public issues. See [SECURITY](SECURITY.md).

## Contribution license

Submit original contributions under the same [Mozilla Public License 2.0](LICENSE) as GloSpace. You retain your copyright. Preserve existing notices and use the MPL-2.0 SPDX identifier for new source files. Identify third-party material, its source, permission and required attribution. There is no contributor agreement or copyright assignment.
