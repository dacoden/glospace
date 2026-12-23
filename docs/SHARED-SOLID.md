# Shared Solid qualification

Technical account of the one hardware change in alpha.2. To use it, read the [guide](FIRST-COLOR.md). The following contract and [synthetic faults](../crates/glospace-protocol/src/solid/faults.rs) cover issues #1–4. They provide no authorization for any other experiment.

## Which operation?

The [editor test](../crates/glospace-ui/src/app/presets/tests.rs) starts with the shared effect choice. The [planner](../crates/glospace-core/src/planner.rs) classifies the **whole** validated list. Only a singleton `SetZoneLighting(Keybed)` with a valid brightness qualifies as the *shape* of the candidate. A Solid label alone is ambiguous. Legacy `SetLighting` clears modes and drives both zones. Side, Both, override replacement, compositions, repeated actions and other setting categories are excluded.

The [encoder](../crates/glospace-protocol/src/solid.rs) models one 64-byte base payload with a zero report ID in front. The nine significant payload bytes are `07 07 0A level 09 R G B check`. The sum through the check byte is FF modulo 256 and the rest is zero. Level is the stored CORE percentage rounded up in steps of five, after any UI gain conversion. Keep the existing brightness curve. An active-pair observation is a separate context precondition. No side, key, badge, Performance, maintenance or restoration operation follows.

One previous supervised base change made the strips steady while steady and pulsing key overrides and a pulsing badge remained visible. A base change can affect every unmasked zone. The owner observed shared RGB across profiles using the same effect and separate brightness and speed. The reference behavior is consistent with profile-indexed parameters and one color per effect. Pure white has special handling in the reference implementation. The model tests that distinction without changing wire RGB. No isolation by layer is established.

## Device and revision evidence

| Check | Evidence it supplies | Remaining limit |
|---|---|---|
| Recognized family | Wired GMMK 3 PRO HE 75%, `342d:e3f0` | Branding and IDs alone cannot distinguish every board. |
| Observable endpoint | [Transport](../crates/glospace-protocol/src/transport.rs) requires interface 2, usage `ffff:0002`, unambiguous selection, a live connection and admission to the transaction domain. | A port can be reused. Editor ISO geometry is a default for the tested board. |
| [Version sequence](../crates/glospace-protocol/src/firmware.rs) | One handle, three complete ID-zero replies with matching command echoes, in KB/RF/LED order. Earlier `0103/0100/0100` predates recovery. Later `0103/0200/0101` agrees with a support package and was read again on 2026-12-22. | Historical labels cannot attest to today's device, installed bytes, response freshness or board revision. |
| Unobserved, incomplete, contradictory or other | No match. A failed refresh or conflict invalidates that session. A new handle starts empty. A zero version word can reflect an echoed request or a bridge failure. Zero and compact replies may remain displayable but cannot qualify a session. | Saved version strings cannot supply evidence for a new connection. |
| Variant and operation eligibility | The vendor's application lists `342d:e3f0` for the wired ISO 75% PRO HE alone. ANSI, other sizes and wireless models have other IDs. Solid has no key index, so this is narrow enough for Solid. | Only `0103/0200/0101` is eligible, read again on every connection. A silent board revision cannot be excluded. Operations that address keys need more. |
| Distribution and consent | The [fixed policy](../crates/glospace-protocol/src/distribution.rs) admits this one operation and refuses all others. | Neither an offline assessment nor a person's confirmation changes policy. |

## Interruption and readiness

The [journal](../crates/glospace-protocol/src/transaction.rs) binds a restricted transaction to the last matching selector, one expected payload and one handle. It rejects substitutions, second sends and follow-up queries. Selector echoes have no fresh challenge. Operators outside this coordination domain and physical switches can race a host check.

Host completion, visible change, safe reuse and persistence are four different facts. A reference implementation processes the base request from live settings over multiple storage steps. The end status can be requested before pending state clears. Transport buffering and earlier unrelated activity can yield the same observed pair. Neither display, pacing nor selector timings establish a safe next command.

What a wrong guess can cost is limited in the reference implementation. Its storage steps cannot be interrupted by a request, and the reviewed queries do not touch what the save reads. A query sent too early can get a stale reply. A second lighting edit can show but not be stored. This supports a proportionate rule instead of proof of an idle controller.

[SaveWindow](../crates/glospace-protocol/src/solid.rs) implements it: exclusive use, one quiet second, one report, exactly one start then one end, one more quiet second. Clients use longer intervals: three seconds before, because an earlier save could still be ending, and ten after. Any other vendor event, a missing or late marker or a read error stops. The limits only end waiting. They are not storage times. A separate reader stamps each marker on arrival, also while the report is being sent. One second is the shortest accepted interval and still an assumption. A caller can ask for a longer one. **One supervised base save on the tested keyboard followed this rule on 2026-12-22:** one start, one end about 1.6 seconds later, then ten quiet seconds. One sample proves neither idle firmware nor stored data. A useful contribution is an existing redacted timing record of these markers around an ordinary color change.

A host journal can block other cooperating clients after interrupted submission. For existing development operations its Completed state records host completion alone. The candidate path is stricter. The journal refuses Completed until the save window has settled, even if the caller reports success. Every client sends the shared Solid through that path alone. Missing evidence must stop follow-ups, including queries and restoration. See [the way out of a stop](#the-way-out-of-a-stop). Do not clear records or retry to discover what happened.

## One switch for one operation

[The policy](../crates/glospace-protocol/src/policy.rs) has a separate switch for this operation. Before every mutating report the transport asks it whether the open transaction admits only the one fixed payload and cannot finish without a settled save. The switch is on since alpha.2. Every other operation stays refused, including Side, Both, other effects, repeated actions and calibration.

The person accepts [one short notice](../crates/glospace-core/src/shared_solid.rs) before the first change. It covers possible loss of stored settings, the shared color and what happens after an unclear result. The interface then shows Applying, Processing and Applied. It says that storage is not verified. Very dark colors and zero brightness are refused, because recovery needs lights that a person can see go out and come back. While a color is being processed the window waits before it closes.

## The way out of a stop

A stop exists because a save may still be pending in the keyboard's working memory. That memory needs power and this wired model takes it from the cable. So [recovery](../crates/glospace-protocol/src/recovery.rs) is built around a real power removal:

1. The recorded keyboard must be connected and stay so for 30 seconds before GloSpace asks for the cable. This is a precaution for a save still running, not a limit known from the firmware.
2. The keyboard must then leave its USB port for ten seconds and return **to the same port** as a new connection. The hub that reports the port has to stay visible meanwhile and the port has to stay empty. A USB 3 socket has two ports. Both are checked if the kernel links them. After ten complete seconds the keyboard may take its time or connect twice while it starts. Only its last connection counts.
3. The person confirms that it is the same keyboard, that all lights went out and that it works normally. A `no` keeps the stop. The command line ignores what was typed before a question.
4. GloSpace listens for ten quiet seconds, then reads the active profile and firmware labels. An invalid profile keeps the stop. Nothing is changed or sent again.
5. The stopped record is kept as `342d-e3f0.stopped-N.json`. Only then does access return.

**What starts the steps again,** with the full 30 seconds: unplugging too early, returning too soon, another connection without a seen absence, another device in the keyboard's USB port, a hub that disappears too, or more than one second between two looks until the keyboard is back. Suspend and a paused program count as such a gap. So does restarting GloSpace, because no progress is stored.

**What ends recovery and keeps the stop:** a second keyboard of this model, another port or identity, a connection that is not new, or a failed read afterwards. A list of USB devices that cannot be read, is empty or lacks the hub is never taken as an unplugged keyboard.

| What happened | Result |
|---|---|
| Failure before sending | No stop. Trying again is allowed. |
| Sending was interrupted, a marker was missing, GloSpace ended early or the connection was lost | Stop with its own explanation. All use the steps above, because none shows what the keyboard still holds. |
| The keyboard behaves abnormally | Stays stopped. Manufacturer support. |
| Any other operation, or a damaged record | Stays stopped. No reviewed recovery. |

**Limits.**

- GloSpace looks four times a second. It does not observe continuously and cannot see power. A system that removes the device in software looks the same as a pulled cable, so the confirmed lights matter.
- That power loss clears the pending work is an inference from how such memory works. If startup left old memory in place, every ordinary plug-in would share that risk.
- GloSpace has no unique serial number to rely on. The port and the person's answer identify the keyboard. A swapped keyboard at the same port would look the same.
- If that port is no longer usable or got another number, recovery is not possible. There is no override.
- A successful recovery does not show that stored settings are intact. Check profiles, key assignments and lighting afterwards.

If the disk fails while access is released, GloSpace shows the last confirmed record again and says whether access is still paused. **One color change was made from the app on 2026-12-23,** with the release candidate, without the background observer. GloSpace sent the five queries and one color, and nothing after it. The change finished about 17.5 seconds after Apply. The side strips and ordinary keys were steady blue and the keyboard typed normally. Whether the color survives a power cycle was not tested.

**One recovery was run on a keyboard on 2026-12-23, with the command line tool and a made-up stop.** The keyboard was unplugged once for 18.6 seconds. GloSpace saw it return to the same port as a new connection, read the same firmware versions and released the stop. Only queries were sent. The color was the same before and after. A recovery after a real stop has not been tried.

## Storage exposure

A base setter can schedule fourteen 32-byte groups containing selectors, lighting and other settings. A prefix can mix new effect selection with older colors. Startup classification of a failed group can cause broad configuration initialization. Separately, an invalid override marker can lead to initialization of nine Hall Effect contexts. The base operation does **not** request an override commit. Logical separation alone cannot prove physical isolation during a failed sector reconstruction.

In the reference implementation the record being replaced is erased first and written last, and startup checks for erased records before it uses a selector. An interruption during the rebuild should therefore end in a settings reset. A synthetic case follows each step. Two moments stay open: inside the erase itself, and inside the last write of the record holding the selectors. Every stock save of that record, including a profile switch, shares them.

Synthetic cases inject the classification and marker independently. A nonblank torn selector could also compute an out-of-range slot. The reference application does not check this byte when it loads it. One stock key action type can also store profile values above the third, so an interruption is not the only conceivable source. GloSpace neither creates nor sends that action type. The fixtures establish arithmetic and possible consequences under explicit inputs. They cannot establish controller fault behavior or damage. Seek evidence of range containment or supported recovery preserving device-specific information and communication. Local exports only contain known user settings. Never induce interruption on a working device.

For background and contribution boundaries see the [roadmap](ROADMAP.md) and [hardware testing policy](../CONTRIBUTING.md#hardware-testing-and-safety-policy).
