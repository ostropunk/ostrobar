# launcher

Apps, maths, websites, web search, emoji and symbols, and the clipboard history.

## Using it

Super+Space, or hover the pill and start typing. Type:

- **an app's name**: Enter starts it. The ones you use most come first; letters in order match too ("lbo" finds LibreOffice).
- **maths**: `1 + 1`, `20% of 80`, `10 kg to lb`, `100 USD to SEK`. Enter copies the answer.
- **a website**: `svt.se` or `https://…`. Enter opens it (the setting `browser`).
- **anything else**: the last row searches the web (the setting `search`).

Tabs: Apps · Emoji · Symbols · Kaomoji · Clipboard (Tab / Shift+Tab; `:` first jumps to Emoji). In those, Enter or a click copies; recent ones come first.

**Clipboard**: everything you've copied, text and pictures, newest first; type to search. Enter copies one back, Shift+Del removes it. What a password manager marks as secret (KeePassXC does) is never stored; an entry that still looks like a password (copied from elsewhere: a generated password, a key, a token) is shown hidden, "•••••••• hidden: looks like a password (16 characters)", to screen readers too, and isn't searched. Enter still copies it.

Keys: ↑↓ move · ←→ move the cursor in the text · Enter takes · Tab switches tab · Esc closes. In a grid (emoji, symbols) ↓ goes into it (the lit one framed), where ←→ move between them; ↑ from its top row goes back to the text. Right click on the pill: emoji.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `browser` | `""` | the browser websites open in, as a command ("firefox", "zen-browser"); "" = your default browser (xdg-open; xdg-settings set default-web-browser firefox.desktop changes it) |
| `search` | `"https://duckduckgo.com/?q=%s"` | where a web search goes: an address, %s = the words; "" = the browser's own search engine (Firefox-based browsers: Firefox, Zen, LibreWolf …; needs "browser" set) |

In your `config.json`: `{ "launcher": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `launcher toggle` | the launcher |
| `launcher mode apps\|emoji\|symbols\|kaomoji\|clipboard` | open on a tab |
| `launcher search "text"` | open with the text typed in |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `python`, `libqalculate`, `rofimoji`, `noto-fonts-emoji`, `noto-fonts-extra`, `wl-clipboard`, `cliphist`, `kitty`, `xdg-utils`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->

Emoji have their names in the bar's language (shown, said by a screen reader, and searched along
with the English ones) where GTK 3 has them: Swedish, Danish, Norwegian, Finnish, German, Polish,
Italian, Spanish, French, Portuguese, Japanese … (CLDR's names in `gtk3`, read with
`python-gobject`; without them, the names are English).

The clipboard history needs cliphist's two watchers, started at login (`hyprland.lua`):

```lua
hl.exec_cmd("wl-paste --type text --watch cliphist store")
hl.exec_cmd("wl-paste --type image --watch cliphist store")
```

`./install.sh` adds them, and keeps the history in RAM rather than on disk (asked): `db-path /run/user/<your id>/cliphist/db` in
`~/.config/cliphist/config` ([clipboard history](../../docs/how-to/clipboard-history.md)).

## How it works

Backend `Launcher.qml`; the symbols come from a helper script. One panel: typing, ↓ or Tab grows the field into the full view. The clipboard tab reads cliphist.
