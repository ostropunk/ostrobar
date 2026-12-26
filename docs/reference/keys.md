# Keyboard shortcuts

Press **Super+B** to move the keyboard to the bar. Go to a pill with the arrow keys, press Enter to open its card, and Esc to go back.

If you rest the cursor on a button in a card, you see its shortcut.

## Change a shortcut

Click ⚙ and choose **Keyboard shortcuts**. Then press the keys you want.

## Shortcuts on the bar and in cards

These work while the keyboard is on the bar.

| Key | What it does | Name |
|---|---|---|
| Arrow keys | Move along the bar, into a card, and around in it | `bar.left`, `bar.right`, `bar.up`, `bar.down` |
| Tab, Shift+Tab | Go to the next or the previous item | `bar.next`, `bar.previous` |
| Enter, Space | Open a card, or use the selected item | `bar.use` |
| Esc | Close the card, or leave the bar | `bar.back` |
| F6, Shift+F6 | Go to another bar on the same screen | `bar.nextBar`, `bar.previousBar` |

You can also use h, j, k and l as arrow keys. Turn that on with `"keyboardVim": true` in `config.json`.

A pill can have shortcuts of its own in its card. They are listed under ⚙ → **Keyboard shortcuts**.

## Shortcuts anywhere on the desktop

| Key | What it does | Name |
|---|---|---|
| Super+B | Moves the keyboard to the bar | `bar.toggleKeyboard` |
| Super+Space | Opens the launcher | `launcher.toggle` |
| Play, next and previous keys | Control the music | `music.playPause`, `music.next`, `music.previous` |
| Brightness keys | Change the brightness of the screen and the keyboard | `brightness.up`, `brightness.down`, `brightness.keyboardUp`, `brightness.keyboardDown` |
| Print | Takes a screenshot of an area | `capture.area` |
| Shift+Print | Takes a screenshot of a window | `capture.window` |
| Ctrl+Print | Takes a screenshot of the screen | `capture.screen` |

The music and brightness keys also work on the lock screen. A shortcut works only while its pill is on the bar.

These have no key until you choose one:

| Name | What it does |
|---|---|
| `music.toggle` | Opens the music player |
| `capture.record` | Starts or stops a recording |
| `capture.replay` | Starts or stops keeping the last seconds in memory |
| `capture.saveReplay` | Saves the last seconds |
| `capture.stream` | Starts or stops live streaming |
| `bar.lens` | Turns the [magnifying glass](../how-to/accessibility.md#magnifying-glass) on or off |
| `bar.lensZoomIn`, `bar.lensZoomOut` | Makes the magnifying glass enlarge more or less |
| `mode.<name>` | Turns a [mode](../how-to/bar-modes.md) on or off, such as `mode.game` |

Any other command can have a key too. [Use a command as a shortcut](commands.md#use-a-command-as-a-shortcut) shows how.

### If they don't work

Hyprland handles these shortcuts, and reads them from a file that the bar writes. The file also loads the rules for [what others may see](setup.md#what-others-may-see). Your `hyprland.lua` needs this line. `ostrobar setup` adds
it for you:

```lua
pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/keys/hyprland.lua")
```

If Hyprland already uses a key for something else, the bar leaves that key alone. `ostrobar setup` can give the key to the bar instead.

⚠ on the bar tells you about other problems, such as two actions with the same key, and suggests a free one.

## The shortcuts file

Your changes are saved in `~/.config/ostrobar/keys.json`. You can also edit the file yourself. Changes work at once.

```jsonc
{
    "bar": { "bar.right": ["Right", "l"] },             // on the bar and in cards
    "mail": { "mail.reply": ["r"] },                    // in one pill's card
    "hyprland": { "launcher.toggle": ["Super+Space"] }  // anywhere on the desktop
}
```

- An action that isn't in the file keeps its usual keys.
- `[]` removes an action's keys. The actions under `"bar"` must have at least one key each.

**How to write a key**

| Kind | Write |
|---|---|
| Letters, digits and signs | The character: `h`, `5`, `?` |
| Other keys | `Left`, `Right`, `Up`, `Down`, `Return`, `Escape`, `Space`, `Tab`, `Backspace`, `Delete`, `Insert`, `Home`, `End`, `PageUp`, `PageDown`, `Print`, `F1` to `F24` |
| Enter on the number pad | `Enter` |
| Media keys | Their system name, such as `XF86AudioPlay` |
| Keys held at the same time | `Super+`, `Ctrl+`, `Alt+` or `Shift+` before the key: `Ctrl+Shift+r` |

For a sign that you type with Shift, write only the sign: `?`, not `Shift+?`.

The usual keys are in the `keys` folder [with the bar's other files](setup.md#where-the-files-are), and in each pill's `<Name>Config.json`.
