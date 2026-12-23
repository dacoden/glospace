# Architecture and protocol map

Start with a pure test. No physical board or proprietary input is required.

| Area | Entry points | Useful offline changes |
|---|---|---|
| Native GUI | [Keyboard](../crates/glospace-ui/src/keyboard.rs), [editing](../crates/glospace-ui/src/app/presets), [synchronization](../crates/glospace-ui/src/app/synchronization.rs) | Geometry, selection and time-based preview tests. Separate drafts by device and editing context. |
| Shared core | [Planner](../crates/glospace-core/src/planner.rs), [configuration](../crates/glospace-core/src/model/config.rs), [presets](../crates/glospace-core/src/presets/plan.rs) | Review dependencies and partial plans. Test conflict handling and round trips. |
| Assignments | [Mapping](../crates/glospace-core/src/mapping.rs), [advanced](../crates/glospace-core/src/mapping/advanced.rs), [macro planner](../crates/glospace-core/src/macros/planning.rs) | Keep unknown records opaque. Keep physical source, action, stable macro ID and device slot distinct. |
| Protocol | [Target](../crates/glospace-protocol/src/constants.rs), [transport](../crates/glospace-protocol/src/transport.rs), [transactions](../crates/glospace-protocol/src/transaction.rs) | Test encoding and refusal with synthetic data. Never expose a raw transport command. |
| Consumers | [CLI](../crates/glospace-cli/src/main.rs), [observer](../crates/glospace-daemon/src/runtime.rs) | Check diagnostics, compatibility, event attribution and stale-state rejection. |

## How to interpret evidence

Selector observations use a request and response. The host includes the report ID in the buffer. A valid response shape and expected context fields establish plausible association. A repeated value by itself cannot prove when those bytes were produced. Passive notifications are hints. The observer also makes active queries and must respect unresolved host transactions.

Physical switch IDs are independent of legends, logical HID usages and lighting slots. The four binding banks can have distinct roles. For Dynamic Keystrokes the reconstructed order is first press, second press, second release, first release. Only one threshold is user-programmable in the current evidence. Timing, cleanup and held outputs remain hardware questions. Macro storage is separate from bindings. The offline model checks 56-byte pages, 32-byte rounding and 256-byte spacing. A fifth page can extend past the slot. A vacant-looking record does not establish ownership.

A plan is a description, never permission to transmit. The public distribution policy rejects every mutating submission except one exact shared Solid. Protocol encoders remain for offline interoperability work. Physical qualification of a new feature requires its own safety review, including affected neighbors, effective scanner state, command retirement and restoration. No successful observation automatically unlocks a setter.

## Research provenance

GloSpace uses original Rust data models and interoperability observations. [Wheelguard](https://github.com/djshiye/wheelguard) and [Inglorious Core Linux](https://github.com/tg5ee/inglorious-core-linux) are comparative references. [OpenMouse keyboard-protocol](https://github.com/OpenMouse-Project/keyboard-protocol) is separate research with different licensing. Do not assume compatibility, copy source, or use another model's test result as physical evidence. Provide public references or original synthetic fixtures. Do not submit firmware, vendor excerpts or capture dumps.
