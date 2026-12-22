# Developer roadmap

## Source preview

The first release targets local editing and observation on the [wired ISO model](ALPHA.md). Improve offline workflows, recovery diagnostics and tests first. The [initial issues](ALPHA-ISSUES.md) are independent contribution opportunities. No feature below is a condition for this preview.

## First physical configuration candidate

Prioritize **one shared Solid base change that retains existing overrides**. A base edit can affect both strips and the badge. Existing overrides can mask its appearance. A different Solid workflow also clears modes. The latter is excluded. One outbound setter can still schedule storage work across the 14 logical groups that hold lighting, selectors and other settings.

See the [shared Solid contract and fault cases](SHARED-SOLID.md) for what is implemented offline. Before considering a writer, complete the following.

The [2026-12-22 review](ALPHA-ISSUES.md#assessment-2026-12-22) judged the remaining risk against an ordinary color change, not against a firmware update.

1. **Device.** Done for Solid. The product ID belongs to one model and layout, the reported versions must match on the same connection and the report has no key index.
2. **Next command.** The rule exists offline: quiet, one report, exactly one start and end, quiet again. Anything else stops. One supervised save on a real keyboard followed it. Every Apply must still check itself.
3. **Interruption.** The likely result is a reset of settings, which can include bindings and macros. A small risk shared with every stock save remains unmeasured. Users must be told before the first Apply. Do not interrupt a working keyboard.
4. **Way out of a stop.** A missed marker must not block a healthy keyboard forever. Design and review a deliberate, operation-specific release. No timer or automatic clearing.
5. **Narrow admission.** One policy entry for this one operation across the app, CLI and library, with rejection tests, then an owner decision.

No active trial is part of this release and nothing here authorizes one.

Off, linked Breathing and the other single-report effects use the same request and save, so they follow after a check of each encoder. Clearing or replacing overrides, composition and Performance remain separate decisions.

## Other work

- **Ordinary bindings** require fresh original records, affected neighbors, effective HE mode, auxiliary banks and verifiable recovery. No complete-table fallback.
- **Macros** require slot ownership, storage bounds, reference integrity and interrupted upload recovery before qualifying Once execution. Toggle and While-held require separate timing and cancellation evidence.
- **Mod Tap, Toggle and Dynamic Keystrokes** require separate threshold, action ordering, held-output cleanup and Performance interaction evidence. Treat momentary and continuous DKS separately.
- **Selective restoration** depends on demonstrated native recall gaps, reliable observations, qualified operations, explicit permission, manual priority and safe interruption handling. Preserve native recall and never blindly replay whole profiles or macro contents.
- **Optional research** includes Fn and rotary reassignment, additional HE modes, Surmount and firmware compatibility. Investigate only specific new evidence. Physical firmware installation remains disabled. No manufacturer response or reverse-engineering campaign is required for the preview.
