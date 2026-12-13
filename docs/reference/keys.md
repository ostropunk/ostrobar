# Keys and the mouse

## The mouse

| On | | |
|---|---|---|
| a pill that opens something | hover | its card (the peek), after a moment; it closes when you move away |
| | click | the card stays open (pinned), or a bigger view opens; until Esc, a click outside, or a click on the pill |
| | middle-click | the pill's own action: music play/pause, the bell do not disturb, sound mute |
| | scroll | sound: the volume; workspaces: step through them |
| a tab (another pill of an open card's box) | click | switch to it |
| a tray icon | left · middle · right | the app's action · its second action · its menu |

While a card is pinned, hovering the others opens nothing. Only one card is open at a time.

## The bar (Super+B)

`ipc call bar nav` (Super+B, one of [the bar's Hyprland binds](#hyprland-the-bars-binds)) moves the keyboard to the bar on the focused
monitor (its first bar, when it has more); again, or Esc, gives it back. With a screen reader listening,
a side bar takes a top bar's keys (← / → along it, ↓ in, ↑ out): the same keys on every bar. All
settings → Keyboard shortcuts lists these and every Hyprland shortcut, and changes them: see [your keys file](#your-keys-file).

A card opened with the mouse needs no Super+B: Tab, Shift+Tab or an arrow that the card doesn't use itself
starts the keyboard there, on its first stop (`elements/PillBox.qml` `keyToNav`, every card).

| Where | Key | |
|---|---|---|
| on the bar | ← / → (Tab); ↑ / ↓ on a side bar | between the pills that have a card |
| | ↓ (↑ on a bottom bar; on a side bar the arrow away from it: → on the left one) | into its card |
| | F6 / Shift+F6 | to the next / previous bar on the screen (top, left, right, bottom) |
| | Enter, Space | open it pinned and go in |
| | Esc | leave |
| in a card | arrows | between its buttons, sliders and fields |
| | Tab / Shift+Tab | the same, in reading order |
| | ← / → on a slider | move it |
| | Space or Enter | use it, and stay (one that opens an app or closes its card, ends the navigation: the app gets the keyboard) |
| on a button pill (a workspace, the music client, a tray icon) | Enter or Space | click it; the navigation ends |
| | ↑ from the top row (↓ from the bottom row on a bottom bar), Esc | back to the bar |
| in a text field | type | straight away |
| | Esc | stop typing |

A ring shows the pill you're on; an open card is outlined in the theme's accent colour.
It starts where you left off (`keyboardStart`: an end of the bar, its middle or a pill instead). `keyboardPeek` ([config](config.md#the-look)) opens each card as you move. Vim's keys
add h / j / k / l as the arrows (⚙ All settings → Bar → Vim keys, or `ostrobar keys vim on`). A card's own keys still work
(with `keyboardVim` on, its own h / j / k / l give way).

### Your keys file

The keys above are the **arrows** preset's. Which key does what is yours to change, in
`~/.config/ostrobar/keys.json`: the bar makes it the first time it starts, from `keys/arrows.json`
(or `keys/vim.json`, the arrows and h / j / k / l, with `keyboardVim` on). It's read like `config.json`
(comments, trailing commas) and followed: a change holds at once. Each action has its keys:

```jsonc
"bar": {
    "bar.right": ["Right", "l"],        // → (vim's l too): the next pill; in a card, right
    "bar.use": ["Return", "Enter", "Space"]
}
```

| Action | Arrows | |
|---|---|---|
| `bar.left`, `bar.right`, `bar.up`, `bar.down` | ← → ↑ ↓ | the directions on the screen: along the bar, into a card and out (as in the table above, by the bar's edge) |
| `bar.next`, `bar.previous` | Tab, Shift+Tab | on in reading order, and back |
| `bar.use` | Enter (both), Space | open its card pinned; in a card, use it |
| `bar.back` | Esc | out of a card; on the bar, leave |
| `bar.nextBar`, `bar.previousBar` | F6, Shift+F6 | to the next / previous bar on the screen |

A key is its name as Qt says it (`Left`, `Return`, `Enter` is the keypad's, `Escape`, `Space`, `Tab`,
`Backspace`, `Delete`, `Home`, `End`, `PageUp`, `PageDown`, `Insert`, `F1`…`F24`), or a letter or
digit as it is (`h`, `5`), with modifiers before it (`Shift+Tab`, `Ctrl+r`; `Super`, `Ctrl`, `Alt`,
`Shift`). A key that's in no action does nothing on the bar (a letter types into a card's search
field, as before). An update that brings a new action adds it to your file with its preset keys;
nothing else in it is touched.

Or in ⚙ → **Keyboard shortcuts**: each part of the file (the bar's Hyprland binds, the bar's own keys,
each card's), every action in words with its keys. Enter (or a click) on a key takes it off; **+** and
then the key adds it (Esc: no change). The only key of one of the bar's own actions stays, or the bar
couldn't be driven. A key Hyprland already binds never reaches the bar, so it can't be pressed there:
write that one in the file. Below them, Hyprland's other binds, as they are (`ostrobar keys set PART
ACTION '["Super+n"]'`, through `elements/scripts/keys.py set`, is the same from a shell).

A card's own keys are in it too, a part for each pill on the bar that has some (mail, calendar,
the map, the launcher): added when you put the pill on the bar, taken out when you take it off.
They're its commands (`"mail.reply": ["r"]`, `"calendar.today": ["t"]`, `"atlas.fullscreen": ["F11", "z"]`,
`"launcher.removeClip": ["Shift+Delete"]`); moving in a card's list or grid (the arrows, PgUp / PgDn,
Tab) is the card's own and isn't. A key as typed counts for a character (`/`, `#`, `?`): Shift isn't
written with it, whatever the keyboard layout needs for it.

What's wrong in it shows with the config's problems (the ⚠ at the start of the bar), and
`ostrobar keys check` says it too: a key in two actions of one part (the first one gets it), a key or
an action the bar doesn't know, a card's key that's one of the bar's (in a card the navigation takes
it first: with vim's keys, j or k), and a key Hyprland binds as well (Hyprland gets it before the bar
does). For each action whose key clashes it names a free one: the action's own default when that's
free again, else Super + a letter (a Hyprland bind), a letter (a card) or F1–F12 (the bar's navigation).
`ostrobar keys vim on` / `off` adds or takes out h / j / k / l.

## In a card

The defaults: the letters and other command keys are yours to change in [your keys file](#your-keys-file).

| Pill | Keys |
|---|---|
| [calendar](../../pills/calendar/README.md) | ← / → day · ↑ / ↓ week · Home / End the week's first / last day · PgUp / PgDn or p / n month · t today · d / w day / week view · c new event · Enter / e / Delete open / edit / delete the event · Esc back · ? the keys |
| [launcher](../../pills/launcher/README.md) | ↑↓ (←→ in the grids) move · Enter takes · Tab / Shift+Tab switch tab · `:` first: Emoji · Shift+Del removes a clipboard entry · Esc closes |
| [mail](../../pills/mail/README.md) | ↑↓ or j/k move · Enter opens · r reply · R reply all · f forward · c new mail · a archive · Del delete · u read/unread · Shift+U unread only · s star · / search · z or F11 full screen · Esc closes. Writing: Tab / Shift+Tab fields · Ctrl+Enter sends · Esc cancels |
| [music](../../pills/music/README.md) | Space play/pause · ← / → previous / next |
| [settings](../../pills/settings/README.md), All settings | ↑ / ↓ section · Tab / Shift+Tab (in a section also ↑ / ↓) through its chips and fields · Space or Enter chooses · Enter in a field keeps it, Esc puts it back · PgUp / PgDn scroll · Esc: from a section back to the list, then closes |
| any | Esc closes it |

## Hyprland: the bar's binds

Keys that work anywhere on the desktop are Hyprland's binds. The bar's own are in your keys file
too, its part `"hyprland"`, and the bar writes them into a file of its own
(`~/.local/state/ostrobar/keys/hyprland.lua`) that `hyprland.lua` loads with one line:

```lua
pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/keys/hyprland.lua")
```

The installer adds that line (asked), and so does `ostrobar keys hyprland`. Change a key in
`keys.json` and the bar rewrites the file and reloads Hyprland. A pill's binds come and go with the
pill, as its card keys do.

| Action | Key | Command |
|---|---|---|
| `bar.nav` | Super+B | `bar nav`: the keyboard to the bar |
| `launcher.toggle` | Super+Space | `launcher toggle` |
| `music.toggle` | none (Hyprland's example has Super+M for leaving) | `music toggle` |
| `music.playPause`, `music.next`, `music.previous` | the media keys (also locked) | the player the bar shows |
| `brightness.up`, `brightness.down`, `brightness.keyboardUp`, `brightness.keyboardDown` | the brightness keys (also locked, held: again) | the level shows on the bar |
| `capture.area`, `capture.window`, `capture.screen` | Print, Shift+Print, Ctrl+Print | `capture shot area` · `window` · `screen` |
| `capture.record`, `capture.replay`, `capture.save`, `capture.stream` | none | `capture record` · `replay` · `save` · `stream` |
| `mode.<name>`, one for each mode in config.json (`mode.game`) | none | `mode toggle <name>` |

A capture key still works when the bar isn't running: the capture pill's script runs instead
(`capture.sh shot area` …), as the action's fallback.

Binds of yours stay yours. When a pill's action is added and `hyprland.lua` already binds the
same command (`qs … ipc call music toggle` on Super+Ctrl+M), that key goes into `keys.json`
instead of the default. A key that `hyprland.lua` binds itself is left out of the bar's file, so
Hyprland never runs two binds on one key. The check says which: a bind of the bar's still in
`hyprland.lua` (`ostrobar keys hyprland` moves it: asked, the line commented out, its key kept),
a key there that runs something else (the bar leaves it out; move it, or give the action another
key), and a file `hyprland.lua` doesn't load. A bind through a helper of yours that calls the bar
(a `local function` with `ostrobar` in it, as `cap("shot area", …)` for `ipc call capture " .. ipc`)
is read as the command it runs, so it counts as the bar's, and moves the same way. Workspace binds
(Super+S for Signal's special workspace, Super+Shift+M for the music client's) aren't commands
and stay in `hyprland.lua`.

All commands: [commands.md](commands.md).
