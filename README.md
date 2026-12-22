# GloSpace

A native Linux keyboard configuration editor and profile observer for the **Glorious GMMK 3 PRO HE 75% wired ISO**. Built in Rust with egui. Independent community work, unaffiliated with Glorious.

**v0.1.0-alpha.1 developer preview · source only.** Design effects, compare key travel settings, prepare mappings and edit macros. Save settings locally and exchange presets. **This preview cannot apply settings to the keyboard and does not replace Glorious CORE.** Hardware-aware pages require a matched connected device. Contributors can use the CLI and automated tests without one.

This page describes the developer preview source archive. Earlier installations and private development builds can have hardware writers. The CLI help states the observation-only restriction. In the GUI, Apply stays disabled and its tooltip gives the reason. Do not mix builds.

## Explore the editors

Design RGB effects on an interactive ISO keyboard. Edit Hall Effect actuation and Rapid Trigger, build key assignments and record macros during an explicit, focused session. Mod Tap, Toggle and Dynamic Keystrokes are available for local authoring.

![Rainbow lighting editor with labeled ISO keys and disabled Apply](docs/images/lighting.png)

[Watch the local Rainbow animation (GIF, 2 seconds)](docs/images/rainbow.gif) · [Device overview](docs/images/overview.png) · [Performance](docs/images/performance.png) · [Key mapping](docs/images/mapping.png) · [Macros](docs/images/macros.png) · [Mod Tap](docs/images/advanced.png)

These images show the preview interface rendered with synthetic test data. The animation shows simulated colors moving across the layout. It does not show physical LEDs or send settings.

## Compatibility

| Hardware | Alpha scope |
|---|---|
| GMMK 3 PRO HE 75% wired ISO, USB `342d:e3f0` | Exact endpoint discovery, profile and layer observation, firmware version queries and local editing |
| ANSI layouts | File and geometry support where available. No hardware qualification |
| Wireless, other sizes, other IDs and firmware revisions | No compatibility claim. Model names alone cannot authorize access |

See [capabilities, installation and recovery](docs/ALPHA.md) for what has actually been observed, including lighting and Performance limitations.

## Build from source

Use current stable Rust, a C toolchain, pkg-config, libudev development files, and a Wayland or X11 desktop with OpenGL for the GUI. On Arch start with `base-devel`, `rust` or a rustup-managed stable toolchain, `systemd-libs`, `libxkbcommon`, `wayland`, `libx11` and your normal graphics stack. No packaged release or device permission rule is supplied.

```sh
cargo build --workspace --locked --release
target/release/glospace-cli --help
```

Cargo can fetch dependencies at build time. Add `--offline` with a populated Cargo cache. Run the binaries from the build directory as your desktop user. The observer service is optional and is never installed or enabled by the build.

Try the editor without hardware using a new temporary directory. These commands create only a local example.

```sh
demo=$(mktemp -d)
target/release/glospace-cli preset --config "$demo/editor.json" create example "Desk" --kind lighting
target/release/glospace-cli preset --config "$demo/editor.json" set-rainbow example --brightness 40 --speed 60
target/release/glospace-cli preset --config "$demo/editor.json" preview example
target/release/glospace-cli preset --config "$demo/editor.json" export example "$demo/desk.json"
target/release/glospace-cli preset --config "$demo/editor.json" import second "$demo/desk.json"
```

This example uses preset files. A separate local configuration backup preserves saved settings only. Neither file reads existing device contents.

To use the ordinary GUI, read the [upgrade and permissions notes](docs/ALPHA.md#before-use) first. It discovers devices and can exchange HID queries. Firmware update checks can contact the vendor. Local edits and animated previews send no RGB stream.

```sh
cargo run -p glospace-ui --bin glospace
```

## Contribute

Start with [CONTRIBUTING](CONTRIBUTING.md) and the [architecture and protocol map](docs/CONTRIBUTOR-MAP.md). Pick a focused question from the [initial issues](docs/ALPHA-ISSUES.md). See the [security policy](SECURITY.md) before sharing diagnostics. [Release notes](CHANGELOG.md) describe this preview. See the [roadmap](docs/ROADMAP.md) and [source notes](docs/SOURCE-NOTES.md).

## License and development

Copyright (c) 2026 dacoden. Original GloSpace materials are available under the [Mozilla Public License 2.0](LICENSE). See [NOTICE](NOTICE) for scope and credits.

Commercial and noncommercial use, modification and redistribution are welcome. When distributing modified covered files, generally keep their source available to recipients under MPL-2.0. When distributing executables, tell recipients how to obtain the covered source. Independent files in a Larger Work may have other compatible terms. Private changes generally need no disclosure, and there is no obligation to contribute changes upstream. See [Mozilla’s FAQ](https://www.mozilla.org/en-US/MPL/2.0/FAQ/).

GloSpace is an independently maintained open-source project developed with the assistance of AI-powered development tools, including OpenAI Codex. Project direction, hardware testing, release decisions and maintenance are led by dacoden. Neither Glorious nor OpenAI sponsors, endorses or maintains this project.
