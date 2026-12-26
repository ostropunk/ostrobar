# Tray (`tray`)

Shows the icons of apps that run in the background.

## Use it

- **Click an icon** to do what the app has chosen, often to open its window.
- **Right-click an icon**, or press Enter, to open the app's menu.
- **Click with the middle button** for the app's second action, if it has one.

In a menu, Back, Esc or Backspace takes you one step back.

A faint icon means that the app has nothing to tell you. If you see a plain app symbol, the app's own icon couldn't be found.

## Settings

Change this under ⚙ → **Pills**. In `config.json`, write `{ "tray": { "hiddenIds": ["nm-applet"] } }` instead of `"tray"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `hiddenIds` | `["nm-applet", "blueman"]` | Icons to hide, by the ID that the app gives. These two are hidden because the bar has its own pills for network and Bluetooth |
