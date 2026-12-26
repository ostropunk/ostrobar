# Updates (`updates`)

Shows how many updates are waiting for your system, on Arch Linux. The pill is only shown when there are some, or with ⚠ when it couldn't check.

## Use it

Click the pill to see the list.

- **↻** checks again.
- **Update** opens a terminal and installs the updates there.

You also get a notification about new updates.

When the pill isn't shown, run `ostrobar updates check` to look for updates at once.

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "updates": { "updateEveryHours": 12 } }` instead of `"updates"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `updateEveryHours` | `6` | Hours between checks. `0` checks only when the bar starts and when you ask for it |
| `helper` | `"auto"` | The program that handles packages from the AUR: `"yay"`, `"paru"` or `"pikaur"`. `"auto"` uses the first one you have, and `"none"` skips the AUR |
| `terminal` | `""` | The terminal to install updates in. `""` uses `$TERMINAL`, or else the first one it finds |

The terminal's window has the class `ostrobar-updates`, if the terminal allows it. You can use that in Hyprland's window rules.

## What it needs

- `pacman-contrib` and `libnotify`
- `yay`, `paru` or `pikaur`, for packages from the AUR. Without one, updates are installed with `sudo pacman -Syu`
