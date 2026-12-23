# Upgrade, go back or uninstall

GloSpace has three programs: the app `glospace`, the command line tool `glospace-cli` and the optional background observer `glospace-daemon`. **Always use all three from the same version.**

## Upgrade from v0.1.0-alpha.1

1. **Check for an open stop.** With your old command line tool run `glospace-cli transaction-status`. Continue if it says "No recorded transaction", "No submission started" or "Host sequence completed". With any other answer, stop here and read [recovery](ALPHA.md#interruption-and-recovery).
2. **Close the app.** If you installed the observer, stop it and turn off its automatic start:

   ```sh
   systemctl --user disable --now glospace-daemon.service
   systemctl --user is-active glospace-daemon.service
   ```

   The second command must say `inactive`.
3. **Back up your settings** to a new file:

   ```sh
   glospace-cli config-backup --output ~/glospace-before-alpha2.json
   ```

   The file can contain device names and macros. Keep it private. "No saved configuration to back up" is fine if you never saved anything.
4. **Build the new version** as described in the [README](../README.md#build-from-source).
5. **Replace all copies.** If you copied programs somewhere, replace all of them, and the observer's service file as well. Remove or rename old copies so that you cannot start one by accident.
6. **Check:**

   ```sh
   glospace-cli --version
   glospace-daemon --version
   glospace-cli transaction-status
   ```

   Both must say `0.1.0-alpha.2`. `command -v glospace-cli` shows which copy you start.
7. **Turn the observer on again,** only if you used it before:

   ```sh
   systemctl --user daemon-reload
   systemctl --user enable --now glospace-daemon.service
   ```

**Your settings.** Both versions use the same settings format, version 7. Nothing is converted. Upgrading from an older format keeps a copy of the old file beside it, ending in `.pre-v7`.

## Go back to v0.1.0-alpha.1

1. Run `glospace-cli transaction-status` with the **new** version.

   | Answer contains | What to do |
   |---|---|
   | No recorded transaction, No submission started, Host sequence completed | You can go back. |
   | In progress or stopped | Finish the [recovery](FIRST-COLOR.md#recover) with the new version first. |
   | Released after a power removal | alpha.1 will still refuse the keyboard. See below. |
   | Anything else, or an error | Do not go back. Read [recovery](ALPHA.md#interruption-and-recovery). |

2. Close the app and stop the observer as in step 2 above.
3. Replace all three programs, and the service file if you use it.
4. Leave the settings file and the folder `~/.local/state/glospace` as they are.

alpha.1 cannot change the keyboard. Your color stays.

**Why alpha.1 can refuse.** alpha.2 writes an open or released stop in a newer record format. alpha.1 does not know it and answers "Invalid transaction record. Preserve it and stop." This is intended. Local editing still works. After a completed recovery, the newer version can use the keyboard, alpha.1 cannot. The record returns to the older format when the new version completes another color change. Do not make a change only for this reason. Stay on the newer version instead.

**Never use a version older than alpha.1 with this keyboard.** Such builds ignore the record.

## Uninstall

1. Check `glospace-cli transaction-status`. If it reports a stop, recover first.
2. Close the app. Stop and disable the observer as above.
3. Remove the programs, the service file `glospace-daemon.service` if you installed it, and the source folder. Then run `systemctl --user daemon-reload`.
4. Settings are in the file that `glospace-cli config-path` names. Keep or remove them as you like. Note the path before you remove the program.
5. **Keep `~/.local/state/glospace`.** It is small and protects the keyboard if you install GloSpace again.

Uninstalling does not change the keyboard. The last color stays.
