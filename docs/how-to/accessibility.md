# Make the bar easier to see and use

Everything here is in ⚙ → **All settings →**, or in your `config.json`.

## Set it up with the installer

⚙ → **All settings → Accessibility** shows which aids are set up, and **Choose and set up…** opens
the same step in a terminal (`commands/install.py --access`). `./install.sh` asks first: **Do you use accessibility aids?** (no, unless some are set up already).
Then what you need, ticked by you, grouped as GNOME's Accessibility settings group them; nothing is
assumed. What's installed already isn't asked about, and every change is shown first and asked
(`./install.sh --undo` takes it back, the GNOME settings too).

| Need | The bar | The system |
|---|---|---|
| Screen reader | the keyboard on the bar shows a ring, no card popping up (`keyboardPeek` off) | `orca`, `speech-dispatcher`, `espeak-ng`, `at-spi2-core`; Orca at login, **Super+Alt+S** on and off (GNOME's key); the GNOME settings that make GTK and Qt (the bar too) show themselves to it; a terminal Orca can read (GNOME Terminal by default, or Xfce Terminal; kitty, foot, alacritty and GNOME Console can't be read: GNOME Console's GTK 4 terminal gives Orca nothing) as `$TERMINAL` and on Hyprland's terminal key; Firefox, the browser Orca reads best, if it's missing; Chromium's `--force-renderer-accessibility` in `~/.config/chromium-flags.conf` if it's there |
| Zoom | | Hyprland's zoom on GNOME's keys: **Super+Alt+8** on and off, **Super+Alt+=** (or **+**, where = takes Shift) closer, **Super+Alt+-** further |
| Large text | Size 125 % | GTK's text scaling 1.25 |
| High contrast | the High contrast theme (dark, or light if yours was light) | GNOME's high-contrast setting (libadwaita apps) |
| Reduced motion | `reduceMotion` | Hyprland's animations off, GTK's too |
| Large cursor | | cursor size 48 (Hyprland, GTK) |
| On-screen keyboard | | `squeekboard` at login: it shows when you type in a text field, the bar's too |

With a screen reader there's no graphical login screen (SDDM can't be read): you log in on the text
console, which `espeakup` reads (offered, and found running when you installed Arch with speech), and
Hyprland starts right after. **Super+B** for the bar comes with [the bar's binds](../reference/keys.md#hyprland-the-bars-binds) (one line in `hyprland.lua`, asked).
From a fresh Arch: [Getting started](../tutorials/getting-started.md#with-a-screen-reader).

Not offered, since Hyprland has no tool for them: visual alerts (hearing), sticky and slow keys,
click assist. Hyprland lets one input method type: with squeekboard and fcitx5 (or IBus) both
there, the one that starts first wins.

Most of it takes effect when you log in again.

With a screen reader: each question is on the line the cursor is on (Orca reads it when the
terminal gets the focus), with what's chosen so far ("What do you need? Chosen: Screen reader. …");
Orca reads what comes after each answer by itself. The terminal **Choose and set up…** opens is
GNOME Terminal or Xfce Terminal when one is installed, even if `$TERMINAL` is another.

## The terminal the bar opens

The launcher's terminal apps, **Update** in the updates card, the apps' set-up and your config in an
editor all open in `$TERMINAL` (the common convention), else the first one installed of kitty, foot,
alacritty, wezterm, ghostty, GNOME Console, GNOME Terminal, xfce4-terminal, konsole, xterm
([elements/scripts/terminal.sh](../../elements/scripts/terminal.sh)); with Orca running and no
`$TERMINAL`, GNOME Terminal or xfce4-terminal first. Set it in `hyprland.lua`:
`hl.env("TERMINAL", "gnome-terminal")`.

## Bigger

**Layout → Size** (75–200 %): the whole bar at once, its text, icons, pills and cards
(`"look": { "scale": 150 }`). A card never grows past the screen's edge.

## Easier to read

- **Theme → Contrast → readable** (`"contrast": "readable"`): every colour used for text that reads
  under WCAG AA (4.5:1) on the bar is made just dark or light enough, keeping its hue.
- **Theme → High contrast**, dark or light: white on black or black on white, every text colour at
  least 7:1 (WCAG AAA).
- A state is never shown by colour alone: a sign or a word changes with it too.

`python3 devtools/contrast.py` shows how each theme measures (`--readable`: with the setting on).

## Still

**Layout → Motion → Mode → reduced** (`"reduceMotion": true`): cards open and close at once, and nothing
blinks, breathes, scrolls or moves by itself.

## With the keyboard

**Super+B** puts the keyboard on the bar: ← / → between the pills, Enter opens one, ↓ goes into its
card ([the keys](../reference/keys.md)). A card you opened with the mouse takes the keyboard
too: Tab, Shift+Tab or an arrow starts there, on its first stop. In All settings, Tab and Shift+Tab go through the chips
and fields of a section, Space or Enter chooses.

## With a screen reader

The bar tells a screen reader what each part is: every pill has a name and is read with what it
shows ("Weather: −1°", "Num Lock, on"), buttons that are only an icon say what they do ("Next
month"), and text fields their label. In the bar's language.

The installer sets it all up (above). By hand:

1. Install Orca: `sudo pacman -S orca speech-dispatcher espeak-ng`.
2. Start it: `orca` (or at login and on a key in `hyprland.lua`, e.g.
   `hl.bind(mainMod .. " + ALT + S", hl.dsp.exec_cmd("pkill -x orca || orca"))`).
3. `gsettings set org.gnome.desktop.a11y.applications screen-reader-enabled true`, then log in again:
   Qt offers its tree from the start then. Without it, restart the bar (`commands/restart.sh`) after
   Orca: Qt only offers its tree to a screen reader that was there when it started.

Privacy: the bar's password field (the login screen's) is in password mode, so Orca doesn't say or
log what you type there; hidden cards are out of the tree, so other programs can't read them either.
Without a screen reader running, Qt doesn't offer the tree at all.

What's known: the tree has been checked with `tests/accessibility_tree.py` (what Orca gets): the pills, plus what's in the open card;
what's hidden is left out. With the keyboard (Super+B) Orca says each pill and element, checked in every card with
`tests/orca_heard.py` (what Orca said, from its own log), and listened to with Orca on Hyprland.

## Typing Japanese, Chinese, Korean … (an input method)

The bar's text fields (the launcher, mail, the calendar, the departures …) take an input method such
as fcitx5 or IBus, composing and all (にほん → 日本).

1. Install one, e.g. `sudo pacman -S fcitx5 fcitx5-mozc` (Japanese; `fcitx5-chinese-addons`,
   `fcitx5-hangul` …). With the language set to Japanese, `./install.sh` offers it.
2. `./install.sh` adds what connects it to the apps and the bar to `hyprland.lua`, or by hand:
   ```lua
   hl.env("QT_IM_MODULES", "wayland;fcitx")   -- Qt (the bar too) only uses Wayland's text input with this
   hl.env("XMODIFIERS", "@im=fcitx")
   hl.on("hyprland.start", function () hl.exec_cmd("fcitx5 -d") end)
   ```
3. Log in again. Ctrl+Space switches to the input method (fcitx5's own key).

With an input method the bar takes no focus grab (Hyprland's stops the input method composing): an
open card closes when you click elsewhere all the same, because the bar loses the keyboard. With the
keyboard (Super+B), a letter typed on a field puts the field into typing; type that first letter
again (it would pass the input method by).
