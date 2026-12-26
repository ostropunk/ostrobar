# Launcher (`launcher`)

Starts apps, searches the web, does maths, and finds emoji and things you have copied.

## Use it

Press **Super+Space**, or click the pill. Then type:

| Type | What happens when you press Enter |
|---|---|
| An app's name, or some of its letters | The app starts. "lbo" finds LibreOffice |
| Maths: `1 + 1`, `20% of 80`, `10 kg to lb`, `100 USD to SEK` | The answer is copied |
| A web address: `svt.se` | The page opens |
| Anything else | Choose the last row to search the web |

The apps you start most often come first.

You can also just rest the cursor on the pill and start typing. A right-click opens the emoji.

## Emoji, symbols and the clipboard

There are tabs for apps, emoji, symbols, kaomoji and the clipboard. Press Enter, or click, to copy something. Type `:` among the apps to go to
the emoji.

**Clipboard** shows text and pictures you have copied, with the newest first. It needs [a little set-up](#the-clipboard-history).

Passwords copied from a password manager such as KeePassXC aren't saved. Other text that looks like a password is saved, but hidden in the list.

## Shortcuts

| Key | What it does |
|---|---|
| ↑, ↓, Page Up, Page Down | Move in the list |
| Enter | Use the selected row |
| Tab, Shift+Tab | The next or previous tab |
| Shift+Delete | Remove something from the clipboard history |
| Esc | Close |

You can [change them](../../docs/reference/keys.md), except the arrows, Enter and Esc.

## The clipboard history

The history is saved by the program `cliphist`. `ostrobar setup` can turn it on for you, and keeps it in memory only.

To do it by hand, add these lines to what Hyprland starts at login, in `hyprland.lua`:

```lua
hl.exec_cmd("wl-paste --type text --watch cliphist store")
hl.exec_cmd("wl-paste --type image --watch cliphist store")
```

`cliphist` normally saves everything you copy as readable files on your disk. To keep it in memory instead, so that it is gone when you log out, write this in
`~/.config/cliphist/config`:

```
db-path /run/user/1000/cliphist/db
```

Replace 1000 with your user number, which `id -u` shows.

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "launcher": { "browser": "firefox" } }` instead of `"launcher"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `browser` | `""` | The browser that pages open in. `""` is your usual one |
| `searchAddress` | DuckDuckGo | The search engine's address, with `%s` where your words go. `""` uses the browser's own search engine. That works with Firefox and similar browsers, and needs `browser` |

## What it needs

| For | You need |
|---|---|
| Maths | `libqalculate` |
| Emoji and symbols | `rofimoji` and `noto-fonts-emoji`. `gtk3` for emoji names in your language |
| Copying | `wl-clipboard` |
| Clipboard history | `cliphist` |
| Web pages | `xdg-utils` |

Apps that run in a terminal use the one in `$TERMINAL`, or else the first one it finds.
