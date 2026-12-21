# Keys

Change them in ⚙ → Keyboard shortcuts, by pressing them, or in `~/.config/ostrobar/keys.json`. A change holds at once.

```jsonc
{
    "bar": { "bar.right": ["Right", "l"] },             // in the bar, while the keyboard drives it
    "mail": { "mail.reply": ["r"] },                    // in a pill's card
    "hyprland": { "launcher.toggle": ["Super+Space"] }  // anywhere on the desktop
}
```

An action that isn't there has the keys it comes with; `[]` is none. They're in `keys/arrows.json` (`keys/vim.json` with
`"keyboardVim"`), `keys/hyprland.json`, and `"keys"` and `"hyprland"` in each pill's `<Name>Config.json`.

A button or chip on a card shows its keys when the pointer rests on it: the card's own for its action (`calendar.new` for `new`), or the desktop's
that calls it (`capture shot area` for `shot:area`).

A key is its name (`Left`, `Return`, `Enter` is the keypad's, `Escape`, `Space`, `Tab`, `Backspace`, `Delete`, `Home`, `End`, `PageUp`,
`PageDown`, `Insert`, `Print`, `F1` to `F24`, `XF86AudioPlay`) or the character it types (`h`, `5`, `?`). Before it what's held: `Super+`, `Ctrl+`,
`Alt+`, `Shift+`. A character typed with Shift is written as it is (`?`), a letter or a digit with it (`Shift+r`).

## In the bar

| Action | Key | |
|---|---|---|
| `bar.left`, `bar.right`, `bar.up`, `bar.down` | the arrows | Along the bar, into a card and out of it, and about in it |
| `bar.next`, `bar.previous` | Tab, Shift+Tab | On, as it's read, and back |
| `bar.use` | Return, Enter, Space | Opens a card; uses what's in it |
| `bar.back` | Escape | Out of a card, and of the bar |
| `bar.nextBar`, `bar.previousBar` | F6, Shift+F6 | To another bar on the screen |

Each has at least one key.

## Anywhere on the desktop

Hyprland has these. The bar writes them to `~/.local/state/ostrobar/keys/hyprland.lua`, which your `hyprland.lua` reads with a line that ⚙
shows until it's there:

```lua
pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/keys/hyprland.lua")
```

| Action | Key | |
|---|---|---|
| `bar.nav` | Super+B | The keyboard to the bar |
| `launcher.toggle` | Super+Space | The launcher |
| `music.playPause`, `music.next`, `music.previous` | the media keys | On the lock screen too |
| `music.toggle` | | The player |
| `brightness.up`, `.down`, `.keyboardUp`, `.keyboardDown` | the brightness keys | On the lock screen too, again while they're held |
| `capture.area`, `.window`, `.screen` | Print, Shift+Print, Ctrl+Print | A screenshot |
| `capture.record`, `.replay`, `.save`, `.stream` | | [What they do](commands.md#the-pills) |
| `mode.<name>` | | A [mode](../how-to/bar-modes.md) of yours, on or off |

A pill's are there while the pill is. A key that Hyprland has for something else is left out, so it never does two things.
`ostrobar setup` asks about each such key in `hyprland.lua` and can give it to the bar: its line is made a comment, and `--undo` brings it back.

## What's wrong

The ⚠ on the bar and ⚙ say it: a key or an action the bar doesn't know, a key with two actions (the first has it), one in a card that moves
the keyboard there, and one that Hyprland has. For those that clash a free one is suggested.
