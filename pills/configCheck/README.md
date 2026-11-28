# configCheck

The ⚠ box: shown first in the right row while something in your config is wrong, gone again once it's right. You don't put it on the bar; placed by hand, it stays where you put it.

## Using it

- **Hover**: what's wrong and where, and a button that opens your config.

## Settings

<!-- generated: settings -->
None.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `config problems` | what the ⚠ lists, or "none" |
| `config open` | your config in your editor |
| `config restore` | the last version that worked (your file backed up first) |
| `config reset` | the defaults (your file backed up first) |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `libnotify`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->
