# The example pill

A template for a new pill. Put `"example"` in a row of `config.json` to see it on the bar.

## A pill's folder

```
pills/<name>/
├─ <Name>Pill.qml      the pill: a ButtonPill or a CardPill (elements/)
├─ <Name>Config.json   what it needs ("dependencies": Arch packages, commands/check.py), its settings with their
│                      defaults, and optionally "setup": a script commands/install.py runs (an account, a password)
├─ <Backend>.qml       optional: a singleton with its data, processes and IPC (Mail.qml, Departures.qml…)
├─ scripts/            optional: its own helper scripts (Python, shell…)
├─ languages/          its texts, <code>.json: "<name>.<key>", read with Language.t
├─ themes/             optional: its own look, default.json, light.json, <scheme>/<variant>.json (PillTheme)
└─ README.md           what it does and how to set it up
```

A pill lives in a folder named after it, and its files are named after it with a capital first letter:
`lockKey` → `LockKeyPill.qml` and `LockKeyConfig.json`. It's also the name used in
`config.json`. A name with more than one word is written in camelCase (`windowTitle`): it has to
be a valid QML module name, so no dashes.

## A new pill from this one

1. Copy this folder to `~/.config/ostrobar/pills/<name>/` (your own pills; the bar links them in
   by itself) and rename the two files.
2. Put `"<name>"` in a row of your `config.json`.

For a pill that comes with the bar: copy it to `pills/<name>/` instead; the bar finds it there by
itself. More: docs/how-to/make-a-pill.md.

## Rules

- **Stand alone**: a pill needs only the bar and what's shared (`elements/`, `themes/`,
  `languages/`), never another pill's files, state or backend; other pills only through Share (below),
  and it works without them.
- **Use the shared parts** in `elements/` (`ButtonPill`, `CardPill`, `IconButton`, `Chip`,
  `Heading`, `Theme`, `Language`, `Location`…) with `import qs.elements`, rather than writing your own.
  A CardPill knows `here` (on the focused monitor) for its IPC handlers.
- **A backend singleton** (`Foo.qml` with `pragma Singleton`) is used through its folder's module,
  also from inside the folder: `import qs.pills.<name>`. Without that import, a file in the same
  folder gets a second copy of the singleton.
- **Settings** are properties of the pill. Their defaults go in `"settings"` in `<Name>Config.json`;
  the user changes them in `config.json`: `{ "<name>": { "setting": value } }`, or in ⚙ All settings →
  Pills, which shows the comment above each as its help. A comment listing the values one per line
  (`// "smhi"   SMHI: the Nordics`) gives chips there. A setting that only applies with another's
  value: `"shownWhen": { "model": { "provider": "openmeteo" } }` hides it otherwise (and takes it
  out of `config.json` when that value changes).
- **Its own look** goes in `themes/default.json` (`{ "colors": { … }, "icons": { … } }`), read
  with `PillTheme { id: look; name: "<name>" }`; `themes/light.json` changes it for every light theme, `themes/<scheme>/<variant>.json` for one theme.
- **Scripts** are found with `Quickshell.shellPath("pills/<name>/scripts/foo.py")`.
- **Other pills** are reached through Share (`elements/Share.qml`), never by importing their folder or
  naming their receiver: send to whoever takes a type (`SendTo`), or ask a question any pill may
  answer (`Share.ask`). With none of them on the bar, nothing is offered, and the pill still works.
- **Split it up** into more files only when the pill is big (music, departures, calendar).

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `text` | `"Example"` |  |

In your `config.json`: `{ "example": { "<setting>": … } }`.
<!-- /generated -->

## Requirements

<!-- generated: requirements -->
Packages (Arch): none besides the bar's own.

`python3 commands/check.py` says what's missing.
<!-- /generated -->
