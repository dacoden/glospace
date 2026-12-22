# Source and dependency notes

This preview contains the Rust workspace, local tests and validation script, an optional observer unit, one keyboard illustration with its drawing script, documentation and two project test files. The dependency list is pinned in [Cargo.lock](../Cargo.lock). Dependency source packages, compiled executables, font files, device recordings, firmware, vendor applications, vendor images and personal settings are absent.

- The protocol implementation describes interoperability behavior. The [source map](CONTRIBUTOR-MAP.md#research-provenance) identifies comparative research. Effect identifiers, key positions, timing approximations, short protocol fields and expected checksums describe behavior. They do not establish device compatibility.
- The [inspection references](../crates/glospace-core/src/firmware/inspection/reference.rs) include sizes, version fields, offsets and digests for comparison only. The [fixture text](fixtures/release-metadata/artifact.txt) and [review record](fixtures/release-metadata/review.record) exercise metadata parsing. They are test material and convey no vendor authority. The matching public verification data is in the test policy. No signing key is supplied.
- Cargo resolves third-party packages separately. Their own terms apply. For local review use `cargo metadata --locked --offline --format-version 1 --filter-platform x86_64-unknown-linux-gnu` after populating the cache. Keep that output private because it contains local paths.
- A downstream binary package needs a separate inventory. Check the actual target and features, including native HIDAPI sources compiled by hidapi, bundled egui default fonts (Hack, Noto Emoji, Ubuntu Light and the emoji icon font), ring and its native code, Unicode data and webpki-roots. Review the upstream licenses and notices in those packages. The source preview does not distribute those build products.

## Original materials and interface images

See the [project notice](../NOTICE) and [MPL-2.0 license](../LICENSE). The six PNGs and Rainbow GIF show the real editor rendered offscreen in the preview policy with synthetic data. The GIF samples the local renderer at 12 frames per second. No desktop capture, vendor art or redistributable font binary is needed. [Regenerate them](../crates/glospace-ui/src/app/snapshots.rs) with `SNAPSHOT_DIR=/some/folder cargo test --locked -p glospace-ui snapshots -- --ignored`. The notices in the font packages cover font software separately.

The [device card illustration](../crates/glospace-ui/assets/gmmk3-pro-he-75-iso.png) is original project artwork. [One script](../scripts/artwork/gmmk3_pro_he_75_iso.py) draws it from the editor's own key geometry using Python and Pycairo. Case proportions are approximate. No photograph, vendor render or third-party drawing was traced or included. The build does not run the script.

GloSpace was developed with AI assistance. The project attribution covers rights in original materials to the extent held. It makes no claim of exclusive copyright in every generated fragment, public protocol fact or third-party work. Review provenance and licenses before incorporating external code.

## Downstream review

The locked Linux x86-64 graph contains 269 external packages. For any future executable, assemble notices from the exact selected package archives and native inputs. In particular retain both sets for dpi, the Unicode terms for unicode-ident and data packages, ring's bundled native notices, and the CDLA terms for webpki-roots data. Check hidapi-rs separately from the native HIDAPI backend, including the selected upstream license. Check Hack's derivative notices, OFL, Ubuntu Font Licence and the emoji font MIT notice. Preserve any required Apache notices. These dependencies retain their own licenses. The project license alone cannot cover a binary bundle.
