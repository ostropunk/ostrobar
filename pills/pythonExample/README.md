# The Python example pill

A pill written in Python, as a template: `pill.py` shows how full the fullest disk is, and on
hover each disk as a meter, a list of them to click (opens one), a toggle (the bar shows the free
space instead), a slider (how full is too full) and a button to check again: one of each kind of
item. Put `"pythonExample"` in a row of
`config.json` to see it. How it works: docs/how-to/python-pill.md.

A new one from it: copy this folder to `~/.config/ostrobar/pills/<name>/`, rename
`PythonExampleConfig.json` to `<Name>Config.json`, and put `"<name>"` in a row of `config.json`.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `mounts` | `["/"]` | the disks to show, by a folder on each |
| `warnAt` | `0.85` | this full (0–1): the icon in the warning colour |
| `every` | `60` | seconds between checks |

In your `config.json`: `{ "pythonExample": { "<setting>": … } }`.
<!-- /generated -->

## Requirements

<!-- generated: requirements -->
Packages (Arch): none besides the bar's own.

`python3 commands/check.py` says what's missing.
<!-- /generated -->
