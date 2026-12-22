# launcher

Apps, maths, websites, web search, emoji and symbols, and the clipboard history.

Hover it for a field that's ready to be typed in. Typing, ↓ or Tab opens all of it; left empty it closes with the pointer, and Enter starts the app you start most. A click opens all of
it, a right click on the emoji. With Super+Space ([keys](../../docs/reference/keys.md#shortcuts-anywhere-on-the-desktop)).

Type:

- **an app's name**: Enter starts it. Those you start most come first. Letters in order fit too: "lbo" finds LibreOffice.
- **maths**: `1 + 1`, `20% of 80`, `10 kg to lb`, `100 USD to SEK`. Enter copies the answer.
- **a website**: `svt.se`, `https://…`. Enter opens it.
- **anything else**: the last row searches the web.

## Tabs

Apps, Emoji, Symbols, Kaomoji and Clipboard. `:` first in Apps goes to Emoji. Enter or a click copies; what you copied last comes first.

**Clipboard**: what you've copied, text and pictures, the newest first. What a password manager marks as secret (KeePassXC does) is never stored.
What looks like a password anyway is shown hidden, isn't searched and isn't read aloud; Enter still copies it.

## Keys

| | |
|---|---|
| ↑ ↓, Page Up, Page Down | Move in the list |
| ↓ in emoji and symbols | Into them: the arrows move there. ↑ from the first row goes back to the text |
| Enter | Takes the one that's on |
| Tab, Shift+Tab | The next tab, the one before (`launcher.nextTab`, `launcher.previousTab`) |
| Shift+Delete | Out of the clipboard history (`launcher.removeClip`) |
| Esc | Closes |

## Setting up

Settings: [LauncherConfig.json](LauncherConfig.json).

| For | Needs |
|---|---|
| Starting apps | `gio` (glib2). Terminal apps: `$TERMINAL`, else the first of xdg-terminal-exec, kitty, foot, alacritty, wezterm, ghostty and others |
| Maths | `qalc` (libqalculate) |
| Websites | `xdg-open`, `xdg-settings` (xdg-utils) |
| Emoji, symbols, kaomoji | `rofimoji`, for its data. Emoji's names in your language: `gtk3` |
| Copying | `wl-copy` (wl-clipboard) |
| The clipboard history | `cliphist`, and its two watchers |

The watchers, in `hyprland.lua`:

```lua
hl.exec_cmd("wl-paste --type text --watch cliphist store")
hl.exec_cmd("wl-paste --type image --watch cliphist store")
```

cliphist keeps the history on disk, unencrypted, until it's told otherwise. In memory instead, emptied when you log out: in
`~/.config/cliphist/config`, with your user id (`id -u`):

```
db-path /run/user/1000/cliphist/db
```
