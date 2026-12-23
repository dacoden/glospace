# Change the color of your keyboard

This guide covers the one thing GloSpace can change on the keyboard: the shared **Solid** color. It also explains what to do when you read "Keyboard access is paused."

## What you need

- A **wired GMMK 3 PRO HE 75% with ISO layout**, USB ID `342d:e3f0`. No other model works.
- Firmware versions **KBv103, RFv200 and LEDv101**. GloSpace reads them before every change. With any other version it does not send the color.
- The app and the command line tool from the same GloSpace version. If you use the background observer, that one too. See [upgrade](UPGRADE.md).
- Permission to open the keyboard's USB interfaces 1 and 2. See [before use](ALPHA.md#before-use).
- A computer that will not lose power or go to sleep in the next minute.

## What can go wrong

- **You could lose settings.** The keyboard saves the color by rewriting part of its settings. If the cable or the power fails during that, stored settings can be lost, including key assignments and macros. GloSpace cannot read them or bring them back.
- **Storage is not verified.** GloSpace sees that the keyboard starts and finishes processing. It cannot read back what was saved.
- **You can lose access for a while.** If the result is unclear, GloSpace stops using the keyboard until you complete a recovery.

If your key assignments and macros matter to you, write them down first.

## Apply a color

1. Close Glorious CORE, other RGB tools and keyboard websites.
2. Open GloSpace and click your keyboard. Select the profile and layer that are active on the keyboard. Without the background observer GloSpace does not follow them and shows "Waiting for keyboard". You can still apply. GloSpace checks the active profile right before it sends.
3. Open **Lighting** and stay on **Shared effect**.
4. Choose **Solid** in the effect list. Set the color and the brightness. Zero brightness and very dark colors cannot be applied in this alpha, because a recovery needs lights that you can see go out. At least one of the three color values must be 40 hex (64) or more.
5. Press **Apply**.
6. The first time, GloSpace shows a short notice. Read it. **I understand, apply** starts the change. **Cancel** sends nothing.
7. Wait. This takes about 20 seconds. Leave the keyboard and its cable alone, especially Fn, profile and knob.

| You see | Meaning |
|---|---|
| Checking that the keyboard is idle. Nothing sent yet | GloSpace has not sent the color so far. |
| Keyboard is processing. Keep it connected | The color was sent. **Do not unplug it now.** |
| Applied. Processing finished. Storage is not verified. | Done. |
| Nothing was sent. Active profile and layer differ from the request | Select the active profile and layer at the top. Then apply again. |
| Nothing was sent. … | The color was not changed. The text gives the reason. You can try again. |
| Result unclear. Do not apply again. | See [below](#keyboard-access-is-paused). |

If you close the window during a change, it stays open until the result is known.

**What changes.** The keyboard has one Solid color. Every profile that uses Solid shows it. Keys with their own color keep it. The side strips and the logo badge can change too.

**What stays disabled.** All other effects, "Solid + clear overrides", "Side only", "Shared + side", single key colors, key travel, polling, latency, key assignments, macros, calibration, reset and firmware. You can still edit most of them and save them on your computer.

### On the command line

Create and save the color in the app first. `preset list` shows its ID in the first column. Use that for `PRESET`.

```sh
glospace-cli shared-solid-notice
glospace-cli shared-solid-notice --accept
glospace-cli list-devices
glospace-cli preset list
glospace-cli preset apply PRESET --device-id ID --profile 1 --layer 1 --confirm
```

`ID` is the `id` from `list-devices`. Without `--confirm` the last command only shows what it would do. Profile and layer must be the active ones.

## Keyboard access is paused

GloSpace sent a color and could not see a clean end. A save may still be pending inside the keyboard. So GloSpace stops talking to it. The keyboard normally keeps working. You can type, and you can edit and save on your computer.

**Do not unplug the keyboard yet.** Do not apply again, start another keyboard program or delete files of GloSpace.

Common reasons are a lost connection, a crash of the program, or a profile change during the 20 seconds.

### Recover

Use the same USB port as during the color change. Have a mouse at hand, or a second keyboard of another model. If you use the command line, type the answers after your keyboard is connected again.

1. Press **Recover** in the app, or run `glospace-cli recover`.
2. "Do not unplug it yet." Wait 30 seconds.
3. "Now unplug the keyboard's cable." Pull the cable at the computer. **Look at the keyboard: all lights must go out.**
4. "Keep it unplugged." Wait 10 seconds. Leave the port empty. If the keyboard is connected through a hub, leave the hub connected.
5. "Plug it into the same USB port again."
6. Test a few keys. Then answer three questions: same keyboard, all lights went out, it lights up and types normally. Answer only what you saw.
7. Leave it alone for about 10 seconds while GloSpace checks.

"Access is available again." means GloSpace may use the keyboard again. **It does not mean that your settings are intact.** Check your profiles, key assignments and lighting. GloSpace does not send the color again. It keeps a record of the unclear change.

If you gave yourself permission for the keyboard by hand, unplugging ends it. Give it again **after step 5 and before you answer**. Otherwise the check fails and you start again. This case has not been tried on a keyboard.

### If the steps start again

GloSpace says why. Usually the cable came out too early or went back in too soon, the computer slept, or another device was in the port. Follow the steps from the beginning. You can cancel at any time. Access then stays paused.

### If recovery is not possible

- **The USB port is broken, or its number changed.** There is no way around this. GloSpace stays paused.
- **The pause comes from anything other than a Solid color,** or the record is damaged. There is no reviewed way out. Local editing still works.
- **The keyboard does not type or light normally.** Do not repeat the recovery. Contact Glorious support.

Do not delete, edit or replace the files in `~/.local/state/glospace` to get access back. They are the only protection against sending a change into an unfinished save. Restarting the computer or installing another version does not end the pause either.

To report a problem, see [security](../SECURITY.md). Do not post these files in public.

**How well is this tested?** On one keyboard. One color change from the app worked, without the background observer. It took about 18 seconds. Whether it survives a power cycle was not tested. The recovery worked once with the command line tool and a made-up stop. The guided recovery in the app and `preset apply` on the command line use the same code but were only tested offline. [Technical details](SHARED-SOLID.md).
