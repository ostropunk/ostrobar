# Set up accessibility aids

`ostrobar-rs setup` asks whether you use any, and then which. No is the default, unless some are set up already or a screen reader reads the
console. Each change is shown first, and `ostrobar-rs setup --undo` takes them back.

| Aid | In the bar | Elsewhere |
|---|---|---|
| Screen reader | The keyboard on the bar shows a ring and no card pops up (`"keyboardPeek": false`) | Orca at login, Super+Alt+S turns it off and on. A terminal that Orca can read, as `$TERMINAL` and on Hyprland's terminal key. Firefox, if you want it. Chromium's `--force-renderer-accessibility`. Speech on the text console (`espeakup`) |
| Zoom | | Super+Alt+8 on and off, Super+Alt+= or + closer, Super+Alt+- further |
| Large text | Size 125 % | GTK's text at 1.25 |
| High contrast | The High contrast theme, dark or light as yours was | GNOME's high contrast |
| Reduced motion | `"reduceMotion": true` | No animations in Hyprland and GTK |
| Large cursor | | Size 48 |
| On-screen keyboard | | `squeekboard` at login: it shows when you type in a text field |

Most of it takes effect when you log in again. An aid you untick later stays as it is: `--undo` takes back the run that set it up.

- **A key that's taken** in your `hyprland.lua` is left as it is, and said.
- **Terminals**: Orca reads GNOME Terminal and Xfce Terminal, not kitty, foot, alacritty or GNOME Console.
- **The login screen**: SDDM can't be read by a screen reader. You log in on the text console, and Hyprland starts right after.
- **One input method types at a time**: with both squeekboard and fcitx5 or IBus, the one that starts first.
- **Not there**: visual alerts, sticky and slow keys, and click assist, as Hyprland has no tool for them.
