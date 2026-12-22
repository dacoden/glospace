# Shared Solid qualification

The public client remains observation-only. The following contract and [synthetic faults](../crates/glospace-protocol/src/solid/faults.rs) cover issues #1–4. They provide no authorization or procedure for interacting with a keyboard.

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
| Variant and operation eligibility | **No qualified combination.** Even a matching tuple has variant, retirement and recovery gaps. | Solid has no physical key index. Independent evidence of identical base handling and storage on an identified family could suffice without exact layout detection. |
| Distribution and consent | The [fixed policy](../crates/glospace-protocol/src/distribution.rs) refuses mutations. | Neither an offline assessment nor a person's confirmation changes policy. |

## Interruption and readiness

The [journal](../crates/glospace-protocol/src/transaction.rs) binds a restricted transaction to the last matching selector, one expected payload and one handle. It rejects substitutions, second sends and follow-up queries. This strengthens the shared code behind the policy. There is no public writer. Selector echoes have no fresh challenge. Operators outside this coordination domain and physical switches can race a host check.

Host completion, visible change, safe reuse and persistence are four different facts. A reference implementation processes the base request from live settings over multiple storage steps. The end status can be requested before pending state clears. Transport buffering and earlier unrelated activity can yield the same observed pair. [ProcessingTrace](../crates/glospace-protocol/src/solid.rs) distinguishes missing, out-of-order and ordered observations. Even the ordered case leaves retirement unresolved. Neither display, pacing nor selector timings establish a safe next command. A useful contribution would identify a revision-bound ordering guarantee covering delivery relative to the final use of settings, flag retirement and controller readiness.

A host journal can block other cooperating clients after interrupted submission. Its Completed state records host completion alone. A future writer must keep the lease and durable stop in effect until a justified safe-reuse boundary. Missing evidence must stop follow-ups, including queries and restoration. See [recovery guidance](ALPHA.md). Do not clear records or retry to discover what happened.

## Storage exposure

A base setter can schedule fourteen 32-byte groups containing selectors, lighting and other settings. A prefix can mix new effect selection with older colors. Startup classification of a failed group can cause broad configuration initialization. Separately, an invalid override marker can lead to initialization of nine Hall Effect contexts. The base operation does **not** request an override commit. Logical separation alone cannot prove physical isolation during a failed sector reconstruction.

Synthetic cases inject the classification and marker independently. A nonblank torn selector could also compute an out-of-range slot. The reference application does not check this byte when it loads it. One stock key action type can also store profile values above the third, so an interruption is not the only conceivable source. GloSpace neither creates nor sends that action type. The fixtures establish arithmetic and possible consequences under explicit inputs. They cannot establish controller fault behavior or damage. Seek evidence of range containment or supported recovery preserving device-specific information and communication. Local exports only contain known user settings. Never induce interruption on a working device.

For background and contribution boundaries see the [roadmap](ROADMAP.md) and [hardware testing policy](../CONTRIBUTING.md#hardware-testing-and-safety-policy).
