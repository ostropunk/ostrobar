# settings

⚙: the theme, the language, the bar's position, sizes, fonts and the keyboard in a card, and everything (dates, times and units too) in **All settings**, a big panel; written into your `config.json` (only the entry you change).

## Using it

**The card** (hover or click ⚙) is the quick one: a row per theme scheme, a chip per variant (hover a
chip to see its colours), and with automations a **Follow the automations** switch. **All settings →** opens the rest.

**All settings**: a big panel centred under the bar, on its own. The sections are down the left; ↑/↓
move between them, Tab goes into one (there ↑/↓, Tab and Shift+Tab go through its drop-downs, chips and fields,
Space or Enter chooses), PgUp/PgDn scroll, Esc or a click outside closes it.

- **Theme**: as in the card, then for the theme on now its **wallpaper** (a preview, where it comes
  from, your own picture or folder, Restore default) and **pointer** (the theme's coloured one or an
  installed cursor theme, Restore default).
- **Your own theme**: a whole theme from one colour, open as soon as you go there.
  Pick the colour (sliders, its #rrggbb, or from the screen with hyprpicker), a harmony
  (complementary, analogous, triadic, split complementary, Maratta's chord and its mirror: a
  fourth, a fifth and a sixth apart on Denman Ross's painter's circle of 12 hues, or one hue: accent and highlight the same
  hue, told apart by lightness) and dark or light; the bar shows it at
  once, with how readable it is. **Save as a new theme** under a name puts it in your themes and
  switches to it. Done, leaving the section or closing ⚙ keeps it as your theme "Current"; Cancel
  puts the theme back.
- **Look**: sliders with an exact number (animation, corners, spacing, panel gap, background
  opacity) and **Fonts** (the bar's, the apps', monospace).
- **Accessibility**: which of the installer's aids are set up (screen reader, zoom, large text, high
  contrast, reduced motion, large cursor, on-screen keyboard), with a sign and a word; **Choose and
  set up…** runs `commands/install.py --access` in a terminal, which asks and shows each change first.
- **Bar**: position (top or bottom), how cards open (hover or click), the keyboard (focus ring or
  peek, vim keys), the language, your config (open, reset).
- **Date and time**: clock, date format or a pattern of your own, first day of the week, week
  numbers. **Units**: temperature. `*` marks what the language and place give; choosing it takes
  the entry out of your config again.
- **Pills**: each pill on the bar that has settings, with the help from its `<Name>Config.json`
  (on/off, a text, a number, a list as `a, b`, listed values as chips). ↺ or the default takes it
  out of your config. A setting that only applies with another's value shows only then; one that's
  an object (the departures' stop) is set in the pill's card or setup.
- **Apps in the theme**: the installed apps that can take the bar's colours, on or off. On means
  reached: an app missing the line that reads the theme counts as off, and turning it on adds it in
  a terminal (as `./install.sh --apps` does). The login screen (SDDM) is on with ostrobar's SDDM
  theme installed; on installs it (sudo, in a terminal), off takes it out and the theme before
  comes back.
- **Automations**: a card per automation, one setting a row, showing only what applies. When: all day,
  while it's light, while it's dark (its start and end before or after sunrise / sunset by hh:mm), or
  clock times; repeats: every day / week / month / year, a week's days, the interval, from / until (a
  year: from one day to another); the weather; the temperature below and above (+/− and °C). Then:
  the theme (the same one, or one of the themes) and its variant, the night light in kelvin, a wallpaper, do not disturb, each
  its own row with an on / off, ↑/↓ to move, ✕ to take out, **+ Add an automation**;
  the **Follow the automations** switch, and the night light's exceptions with an automation that uses it.

- **Keyboard shortcuts**: your keys file (keys.json), a part at a time: the bar's Hyprland binds, the
  bar's navigation, each card's keys; every action in words with its keys as chips: Enter on one takes
  it off, **+** then a key adds it (Esc: no change; KeyEdit.qml, `KeyMap.listen`); what the keys
  check says of an action under it. Then Hyprland's other binds, read only.

Also `ipc call settings open` (or `section dateTime`, …: [commands](../../docs/reference/commands.md)).

A dot on ⚙: a new app or a missing package wants an answer; the card has the same choices as the
notification.

## Settings

<!-- generated: settings -->
None.
<!-- /generated -->

## Requirements

<!-- generated: requirements -->
Packages (Arch): `hyprpicker`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->

## How it works

Writes `theme`, `language`, `barEdge`, `hoverPeek`, `keyboardPeek`, `keyboardVim`, `look`, `fonts`, `dateTime` and `units` into your `config.json`, a pill's settings into its entry on the bar (`Config.setPill`), `themeApps` (the list from `commands/install.py --apps --list`), `automations` (the whole list, one automation per line; comments inside it go; no automations: `automations` and `automationsOn` out), `nightLightExceptions` and `wallpaper` (`Config.setValue`, `setMembers`). A slider shows at once and is written when it rests; using a slider or a number pins the card and takes the keyboard.
