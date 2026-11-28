# Getting started

In this tutorial you install ostrobar, get to know the bar, and make it yours: another theme, a
pill added, the keyboard on the bar. It takes about 20 minutes. You need Arch Linux: a fresh
install is enough (a text console and the network). The installer brings Hyprland, Python and the
rest, and asks first.

## 1. Install it

Get the bar into the folder where Quickshell looks for it, and run its installer (on a fresh
system git comes first):

```sh
sudo pacman -Syu --needed git
git clone <the repository> ~/.config/quickshell/ostrobar
cd ~/.config/quickshell/ostrobar
./install.sh
```

Or with only the installer: on its own it fetches the rest itself (git if it's missing, with the
system brought up to date; ostrobar into `~/.config/quickshell/ostrobar`) and carries on from there:

```sh
curl -fsSL https://ostropunk.github.io/ostrobar/install.sh | bash
```

What it does, and how to read it before it runs: [install with only the installer](../how-to/install-with-only-the-installer.md).

The installer first asks for the system's language if it has none (a fresh install), then checks
the base (Hyprland, Quickshell, Python, an AUR helper) and offers to install what's missing. Then
it asks:

1. **Which pills you want.** Take the default bar for now; you can change it any time.
2. **Which apps follow the theme.** Keep them all.
3. **The theme and the language**, whether cards open on hover, and the vim keys.

It installs the packages the pills need, sets up the pills that need an account (mail, the
calendar: skip them for now if you like, step 6 comes back to them), and offers a few lines for
your `hyprland.lua` (made from Hyprland's example when you have none yet): the launcher on a key,
the media keys, starting the bar at login. Say yes to starting the bar now.

On a fresh system you're not in Hyprland yet. Without a login screen, the installer offers one:
SDDM in the bar's look (its colours, font and wallpaper, following its theme). Say yes and restart
(`sudo reboot`): log in there, and Hyprland starts with the bar. (Without it, the installer offers to
start Hyprland when you log in on the first text console instead.) Super+Q opens a terminal there.

It asks before every change and backs up every file it touches; `./install.sh --undo` takes it
all back.

### With a screen reader

Every step can be done by ear, from the install of Arch on:

1. **Arch itself**: boot the install medium with speech (its boot menu's speech entry; the Arch
   wiki's *Install Arch Linux with accessibility options*), and keep speech on the installed system:
   `espeakup` and `alsa-utils` installed, `systemctl enable espeakup`, and the sound card unmuted and
   kept that way (`alsactl store`; a fresh system starts muted).
   Then the text console talks: where you log in, and where you run the commands above.
2. **The installer** sees espeakup reading the console, so its first question, *Do you use
   accessibility aids?*, is a yes with the screen reader ticked: Enter takes both. Each question is
   on the line the cursor is on, with what's chosen so far.
3. It adds Orca (started at login, **Super+Alt+S** turns it off and on), GNOME Terminal (one Orca
   can read: not kitty, nor GNOME Console) on Hyprland's terminal key, Firefox if missing, and
   **Super+B** for the bar. No graphical login screen: SDDM can't be read, so you log in on the
   text console and Hyprland starts right after.
4. Last, it says the keys to start from. Log out (`exit`) and in again on the first console:
   Hyprland starts, Orca says *Screen reader on*, and **Super+B** puts you on the bar, each pill read
   as you go (←/→, Enter opens one, ↓ into its card, Esc back).

Tested on a fresh Arch in a VM (console speech, the installer, the login, Orca reading the bar);
what the voice sounds like wasn't heard there.

## 2. Look around

The bar is three rows of rounded boxes: left, centre and right. Each box holds one or more
**pills**.

- **Hover** the weather pill on the right. After a moment a card grows out of it: now, the next
  hours, the next days. Move away and it closes.
- **Click** the date in the centre. The calendar opens and stays open: you can move the mouse
  around. Press **Esc** to close it.
- The date and the clock share a box, but each has its own card: **click** the clock for a timer
  and alarms. Esc closes it again.

## 3. Another theme

Click **⚙** on the right. Its card lists every theme, one row per scheme. Hover a chip to see its
colours, and click **Gruvbox → Dark**. The bar changes at once, and so do your terminal, Hyprland's
window borders and the other apps you chose in the installer.

Click **Everforest → Dark** to go back, or keep the one you like. ⚙ wrote your choice into your
config: `~/.config/ostrobar/config.json`.

## 4. The keyboard on the bar

Put the keyboard on the bar with a command; in a terminal:

```sh
qs -p ~/.config/quickshell/ostrobar ipc call bar nav
```

(Bind it to Super+B to have it on a key: [keybinds](../how-to/keybinds.md).) A ring shows on a pill:

- **←** and **→** move between the pills that have a card,
- **↓** goes into the card, the arrows move between its buttons, **Space** uses one,
- **Esc** goes back to the bar, and **Esc** again gives the keyboard back.

## 5. Add a pill

Open `~/.config/ostrobar/config.json` in your editor. It holds only what you changed: the theme,
maybe the language. The bar's rows are in `config.default.json` in the bar's folder; copy its
whole `"bar": { … }` into your file, after the first `{`. Then add `"pythonExample"` (a small
example pill that shows how full your disk is) at the end of the `"right"` row:

```jsonc
"right": [ …, "settings", "power", "pythonExample" ]
```

Save. The bar rebuilds at once, with the new pill on the right; hover it. If you made a typo, a
**⚠** shows first in the right row: hover it to see what and where, fix it, save again.

Take `"pythonExample"` out again when you've seen it.

## 6. What's next

You've installed the bar, opened cards by hovering and clicking, changed the theme, used the
keyboard, and changed the bar through your config. From here:

- set up the pills that need an account: [mail](../how-to/set-up-mail.md), [the calendar](../how-to/set-up-calendar.md),
  [the departure board](../how-to/set-up-departures.md), [your place for the weather](../how-to/set-your-place.md)
- [change what's on the bar](../how-to/change-the-bar.md), put it at the bottom
- [make your first pill](first-pill.md)
- every pill, with its settings and keys: [`pills/`](../../pills/)
