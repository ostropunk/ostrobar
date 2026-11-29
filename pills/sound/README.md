# sound

The volume. A red microphone beside its icon while an app records from the microphone (who: in the card).

## Using it

- **Hover**: the output, the microphone (with a level meter), the apps playing sound.
- **Scroll** on the pill: volume. **Middle-click**: mute.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `osd` | `true` | where the bar can't be seen (a fullscreen window), a change of the volume or a mute (the output's or the microphone's, whichever changed) shows on the screen for a moment |
| `level` | `true` | the % beside the icon; false: the icon alone (the game mode's bar) |

In your `config.json`: `{ "sound": { "<setting>": … } }`.
<!-- /generated -->

## Requirements

<!-- generated: requirements -->
Packages (Arch): `pipewire`, `wireplumber`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->
