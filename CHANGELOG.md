# Changelog

## GloSpace v0.1.0-alpha.2 — First color change

GloSpace can now change one thing on the keyboard: the shared Solid color. All other settings are still edited and saved on your computer only. This version does not replace CORE.

It works with the wired GMMK 3 PRO HE 75% ISO, USB `342d:e3f0`, that reports KBv103, RFv200 and LEDv101. With any other version it does not send the color.

**Read this before the first change.** The keyboard saves the color by rewriting part of its settings. If the cable or power fails during that, stored settings can be lost, including key assignments and macros. GloSpace cannot read or restore them, and it cannot verify what was stored. [Guide to the first color change](docs/FIRST-COLOR.md).

**Upgrading?** Replace the app, the command line tool and the observer together. [Upgrade, go back or uninstall](docs/UPGRADE.md).

- Apply one Solid color from the Lighting page or with `glospace-cli preset apply … --confirm`. Keys with their own color keep it. Every profile that uses Solid shows it.
- A notice before the first change, visible progress, and a check that the keyboard reported the start and end of processing.
- "Keyboard access is paused" when a result is unclear, with guided steps to get access back. Tested once on one keyboard, with the command line tool and a made-up stop.
- Nothing is sent automatically, repeated or restored.
- New dark palette, outlined workspaces, a small `alpha` badge, sliders filled in the same color as that badge and device cards with an original ink illustration. The light theme and saved preferences are kept.
- Key legends stay black on every lit color and light on dim or unlit keys, without flickering during animations.
- Brightness and speed controls offer only the steps the keyboard can represent. Existing presets keep their stored values until you edit that field.
- The logo badge beside the knob is drawn as a flat plate in the case. Its light is still selected and colored as before.
- Connected devices share rows of two equal cards when both fit, and stack in narrow or enlarged windows.
- Pointing at tabs, options and list entries recolors them without moving or resizing anything.
- `Unsaved` appears beside the preset name. Save confirmations are brief and stay with the preset they belong to.
- alpha.1 cannot read the safety record while a stop is open or after a recovery. It then refuses the keyboard. See [going back](docs/UPGRADE.md#go-back-to-v010-alpha1).
- Explain the travel display and switch calibration. Both remain unavailable.

## GloSpace v0.1.0-alpha.1 — Developer Preview

GloSpace is a native Linux editor and observer for the GMMK 3 PRO HE 75% wired ISO. This source-only preview helps developers test and improve local configuration workflows. It cannot change the keyboard or replace CORE.

Build from the [source instructions](README.md#build-from-source). Without a device, try the preset CLI and [offline tests](CONTRIBUTING.md#start-without-hardware). Device-specific GUI workspaces require a connected matching keyboard. Observation sends USB queries. Close incompatible clients before use and preserve existing transaction state across upgrades.

- Preview onboard lighting, per-key and badge settings, and shared strip animations. Edit travel, Rapid Trigger, sensitivity, deadzone, latency and polling preferences locally.
- Create mappings, record and edit macros in a focused session, and draft Mod Tap, Toggle and Dynamic Keystrokes. No hardware assignment, upload or macro playback.
- Discover the wired ISO device and observe profile, layer and firmware versions. No automatic replay. Selection cannot establish the state of individual keys.
- Use configuration v7 and private local backups. Back up before first save. Earlier readers may refuse the new file or lose fields.
- Hardware configuration, calibration, reset, visualization, vendor archive retrieval and firmware installation are unavailable in the alpha. Existing command names and operation previews do not authorize execution.

See [limitations and recovery](docs/ALPHA.md). There is no general compatibility claim for other models.

Build with `cargo build --workspace --locked --release` and validate with `sh scripts/check-preview.sh` after fetching the locked dependencies. Original project materials use [MPL-2.0](LICENSE).

The next [qualification target](docs/ROADMAP.md) is a Solid base edit that preserves overrides. Reliable revision identification, command completion and recovery still need evidence. Contributions to the [device-free tests and open questions](docs/ALPHA-ISSUES.md) are welcome.
