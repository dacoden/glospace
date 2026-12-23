# Alpha compatibility, installation and recovery

## Hardware and evidence

`0.1.0-alpha.2` permits **observation, local files and one hardware change: the shared Solid color**. [Guide](FIRST-COLOR.md). It refuses every other hardware configuration through the UI, CLI, backend and transport. Legacy command names remain for help, input validation and planning. There is no runtime switch to unlock them. This scope applies only to the reviewed alpha source set.

| Capability | Prior evidence on wired ISO | Alpha behavior |
|---|---|---|
| Device selection and status | USB `342d:e3f0`, configuration interface 2, usage page `ffff`, usage 2. Matching a name alone is insufficient. | Unique endpoint required. Device discovery, context and version queries available. Optional observer uses associated notifications. |
| Profile and layer | Supervised switch between P1/L1 and P2/L1 recalled their distinctive lighting both ways. Independent P1 layer cycling and return were observed. | Follow selectors. No software switching or automatic restoration. Events and repeated matching selectors cannot certify fresh settings. |
| Lighting | Manual tests covered base effects, individual key colors, steady and breathing overrides, a separate badge, and shared outer animations behind static keys. Exact cadence and some combinations remain approximate. | Edit, save, preview and exchange presets locally. **Apply one shared Solid color.** No other lighting transmission. No independent left/right strips. Surmount remains unresolved. |
| Shared lighting properties | Owner observed shared color across profiles using the same effect and independent brightness and speed. Caps Lock can blink on the side strips and clear late in reactive modes. | Previews cannot read these values. No corrective writes. Off can mask existing overrides. Zero base brightness and Off are distinct. |
| Performance | Manual testing covered ordinary actuation, Rapid Trigger, sensitivities, deadzone, latency and high polling rates. Effective recall across profiles or layers remains unresolved. | Edit locally. Guarded rates 125–1000 Hz previously stopped input on the tested board. No rate changes, calibration, reset or live travel mode. |
| Mapping and advanced actions | Limited page association evidence. Unknown freshness, effective HE state and restoration. Macro page spacing can overlap the next slot. | Local bindings, macro library, explicit focused recording, Mod Tap, Toggle and DKS models only. No onboard import, transmission or playback. |
| Firmware | Version identifiers cannot establish a full installed-image match. | Optional online version check. No vendor archive retrieval, bootloader entry or flashing. |
| Other keyboards | No qualification by shared branding, matrix size or alternate USB ID. | Unsupported. No host emulation of Snap Tap or other unqualified modes. |

**Firmware history on the reference unit.** A November 3, 2026 CLI observation recorded KBv103 / RFv100 / LEDv100. Following owner-reported official recovery, the November 5 installation record documented KBv103 / RFv200 / LEDv101 on the Firmware page. A read-only query on December 22, 2026 reported the same three labels. That is the last identified observation. Labels are what the controllers report. The installed firmware bytes have not been verified. Package filenames, including the 104 label, do not identify installed bytes. These observations neither identify the current revision nor qualify all boards sharing the USB ID.

Prior physical successes describe normal operation of particular development builds. A settings save interrupted inside the keyboard may affect multiple configuration groups. A damaged lighting override marker may cause all nine travel contexts to initialize. The fault frequency and service recovery boundary are unknown. This is why the alpha shows a notice before the first Solid color and withholds all other setters, even previously tested ones.

## Travel display and switch calibration

Both exist in the vendor's software. Both stay **unavailable** here. The descriptions come from reading one archived firmware version (RFv200) and the vendor application. Neither has been tested on hardware by this project.

| | What it is | What to know |
|---|---|---|
| Actuation setting | The depth at which a key registers, 0.1–3.7 mm. An ordinary editable preference. | Does not measure or calibrate anything. |
| Travel display ("visualization") | A temporary mode in which the keyboard reports how far a moving key is pressed, from 0 to 40 steps. The percentage is that step divided by 40. | A processed position, neither a raw sensor reading nor a measured distance in mm. The report does not say which key moved. Rest-position tracking pauses while it is on. |
| Switch calibration | The keyboard records each sensor's rest position with all keys released, then its deepest reading while you press keys fully. It stores both and uses them to work out travel. | Replaces the stored references. No backup or undo is known. Typing is ignored while a capture step is open. |

**Typing and the travel display.** An early development build was reported to stop typing until the keyboard was reconnected, with lighting still working. In the archived firmware the travel display alone does not block typing. An unfinished calibration step does, with the same symptoms. The cause of that report is not established, so the display stays disabled. The mode is held in memory only, but a program that is killed cannot switch it off.

**Who needs calibration?** The vendor suggests it after replacing switches, after a firmware update or when keys stop responding. If your keys work normally there is no reason to run it, and changing actuation or Rapid Trigger does not require it. Use the vendor's application and complete every step.

## Before use

1. Follow the [upgrade steps](UPGRADE.md). Close other versions first, including an older observation service and desktop autostarts. If a submission may be pending, stop here and follow the recovery section. Do not mix builds. Keep the existing transaction state across any upgrade.
2. Use the same non-root desktop account and home throughout. Back up any existing settings to a new file under a private existing directory. `glospace-cli config-backup --output PATH` copies validated file bytes offline. Use `--config PATH` for a specific source. Never upload the result. It can contain device IDs, personal labels and macros.
3. Build all three components from one source revision as in the [README](../README.md). Check the CLI and observer versions with `--version`. Use exact paths. The CLI help must name the shared Solid color as the only change. If a component is missing or mismatched, keep all stopped. The observer is optional. No privileged installer, package update or service activation is part of the build.
4. For actual observation obtain only the required per-session hidraw permissions for the matching USB interfaces. Interface 2 carries queries and the color change. Interface 1 supplies associated events. Applying a color and recovery need both. Unplugging the keyboard ends a permission that you gave by hand. Queries can require write permission at OS level because they submit a request. Never run as root, grant blanket input access or bypass a permission failure. Local files, previews and offline tests need no HID rights.
5. The first save of an older supported configuration can upgrade it to v7. A byte-preserving `.pre-v7` sibling is required before replacement. A conflicting backup blocks the change. Keep all copies and resolve differences offline. A successful Save stores desired values. It cannot certify which settings are installed.

## Interruption and recovery

**"Keyboard access is paused" after a color change:** follow the [recovery guide](FIRST-COLOR.md#keyboard-access-is-paused). It is the only reviewed way out, and it asks you to unplug the keyboard at the right moment. It exists for the shared Solid color alone.

**In every other case,** and until the guide asks for it: if an earlier operation may be in flight, leave it alone. Keep stable power. Stop changes, switch movements and follow-up queries. Use independent input. Inspect only `glospace-cli transaction-status`, which reads local state. Do not try another configurator, reset, unplug, retry or delete safety files.

- **Prepared** precedes the first possible transfer. **Submitting**, **Submitted** and **Ambiguous** after interruption require a stop. A malformed record also requires investigation. All matching boards in the same home are protected because a moved serial-less keyboard cannot reliably be distinguished from another one.
- **Completed** describes the prior host sequence. It cannot prove successful device storage or a separate local save. Reconcile local file conflicts offline without resending. Missing state provides no proof of safety.
- Preserve the entire `$HOME/.local/state/glospace` directory privately. This includes `342d-e3f0.json` and the `342d-e3f0.initialized` marker where present. The marker detects loss of an established record. Loss of both files or use of a different home is indistinguishable from first use. Never carry on after suspected state loss. Older clients may ignore this protection. A reboot or released lock does not clear uncertainty. Seek manufacturer service guidance for readiness, communication loss and factory data preservation. Apart from the shared Solid color, no safe unlock procedure has been established.
- For a failed application upgrade keep all components stopped. Preserve the newer settings separately. Roll back binaries and the matching file as a set only when compatible with the safety mechanism. Keep older incompatible programs offline, including those unable to enforce the missing-record check. Never replace the journal from backup. No local copy restores unknown device contents.
- To go back to an older version or uninstall, follow [these steps](UPGRADE.md). Keep the transaction state in both cases. The alpha requires no new persistent permission grants.

## Privacy

Online version checks contact an external service. Device listings and Debug may contain paths or unique identities. Trace output can include raw reports. Record macros only from deliberate test inputs. Share a small synthetic reproducer and [report safety issues privately](../SECURITY.md).
