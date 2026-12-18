# tray

The apps' tray icons, a tab each, in the order they came.

- **Left click**: what the app does. One that only has a menu: its menu. **Middle click**: the app's second action.
- **Right click**, or Enter with the keyboard: the app's menu, in the bar's own card. A submenu opens in the same card; Back, Esc or
  Backspace goes to the menu above.
- `"hiddenIds"`: icons left out, by the id the app gives them.

Faint: the app says there's nothing about it now. The app glyph: its icon isn't in the desktop's icon theme.

If another program already keeps the list of tray icons (another bar), the icons are shown from there.

Settings: [TrayConfig.json](TrayConfig.json). Needs nothing but the session's D-Bus.
