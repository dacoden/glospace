# Developer roadmap

## Releases so far

alpha.1 brought local editing and observation on the [wired ISO model](ALPHA.md). alpha.2 adds the first hardware change, one [shared Solid color](FIRST-COLOR.md). Offline workflows, recovery diagnostics and tests still come first. The [initial issues](ALPHA-ISSUES.md) are independent contribution opportunities.

## First physical configuration change

Released in alpha.2: **one shared Solid base change that retains existing overrides**. A base edit can affect both strips and the badge. Existing overrides can mask its appearance. A different Solid workflow also clears modes. The latter is excluded. One outbound setter can still schedule storage work across the 14 logical groups that hold lighting, selectors and other settings.

See the [shared Solid contract and fault cases](SHARED-SOLID.md) for how it works and what stays unknown. These points were settled first. Later operations have to settle them as well.

The [2026-12-22 review](ALPHA-ISSUES.md#assessment-2026-12-22) judged the remaining risk against an ordinary color change, not against a firmware update.

1. **Device.** Done for Solid. The product ID belongs to one model and layout, the reported versions must match on the same connection and the report has no key index.
2. **Next command.** Quiet, one report, exactly one start and end, quiet again. Anything else stops. Two supervised saves on one keyboard finished under this rule, the second from the app. Every Apply checks itself.
3. **Interruption.** The likely result is a reset of settings, which can include bindings and macros. A small risk shared with every stock save remains unmeasured. Users are told before the first Apply. Do not interrupt a working keyboard.
4. **Way out of a stop.** A missed marker must not block a healthy keyboard forever. There is a deliberate, guided release for this one operation. No timer or automatic clearing. It worked once on one keyboard, with the command line tool and a made-up stop. The guided steps in the app use the same code but were only tested offline.
5. **Narrow admission.** One policy entry for this one operation across the app, CLI and library, with rejection tests.

Nothing here authorizes another trial.

Off, linked Breathing and the other single-report effects use the same request and save, so they follow after a check of each encoder. Clearing or replacing overrides, composition and Performance remain separate decisions.

## Other work

- **Ordinary bindings** require fresh original records, affected neighbors, effective HE mode, auxiliary banks and verifiable recovery. No complete-table fallback.
- **Macros** require slot ownership, storage bounds, reference integrity and interrupted upload recovery before qualifying Once execution. Toggle and While-held require separate timing and cancellation evidence.
- **Mod Tap, Toggle and Dynamic Keystrokes** require separate threshold, action ordering, held-output cleanup and Performance interaction evidence. Treat momentary and continuous DKS separately.
- **Selective restoration** depends on demonstrated native recall gaps, reliable observations, qualified operations, explicit permission, manual priority and safe interruption handling. Preserve native recall and never blindly replay whole profiles or macro contents.
- **Optional research** includes Fn and rotary reassignment, additional HE modes, Surmount and firmware compatibility. Investigate only specific new evidence. Physical firmware installation remains disabled. No manufacturer response or reverse-engineering campaign is required for the preview.
