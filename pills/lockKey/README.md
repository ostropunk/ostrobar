# lockKey

Num Lock or Caps Lock, as a small square: "1" for Num Lock, "a" / "A" for Caps Lock; while on it takes
the focused colour with a tiny lock in its corner. For both, use two in one box:
`{ "lockKeys": [{ "lockKey": { "key": "num" } }, { "lockKey": { "key": "caps" } }] }`.

## Switching from the bar

A click switches the key, where you've allowed it: `sudo pills/lockKey/install.sh` (the installer
offers it; `--remove` takes it out). It puts you in the group `ostrobar-keys`, which a udev rule lets
**write** to keyboards, never read them; from your next login the bar presses the key on each keyboard
whose state differs (`scripts/lockkeys.py`), as if you had. Any program of yours could then press keys
on your keyboards, but none can read what you type. A virtual keyboard can't do it: Hyprland keeps a
lock state per keyboard, and a virtual one only changes its own (the lights follow, typing doesn't).

Without it, or for Caps Lock while `kb_options` remap the key (`caps:escape`, `ctrl:nocaps` …), the
pills only show the state. Screen readers hear "Caps Lock, on" either way (as a switch where it is one).

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `key` | `"num"` | "num" or "caps" |

In your `config.json`: `{ "lockKey": { "<setting>": … } }`.
<!-- /generated -->

## Requirements

<!-- generated: requirements -->
Packages (Arch): none besides the bar's own.

`python3 commands/check.py` says what's missing.
<!-- /generated -->
