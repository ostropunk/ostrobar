# Brightness (`brightness`)

Changes the brightness of a laptop's screen and of its keyboard light. On a computer without them, the pill isn't shown. It can't change the
brightness of an external monitor.

## Use it

- **Turn the wheel** on the pill to change the screen's brightness.
- **Click the pill** for a slider each for the screen and the keyboard.
- **Press the brightness keys** on your keyboard. You can [choose other keys](../../docs/reference/keys.md#shortcuts-anywhere-on-the-desktop).

There are also [commands](../../docs/reference/commands.md#the-pills), such as `ostrobar brightness set 40`.

## Together with other pills

With `brightness.screen` turned on, [automations](../../docs/how-to/automations.md) can change the screen's brightness. It goes back when the
automation ends. [More about sharing](../../docs/how-to/pills-together.md).

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "brightness": { "step": 10 } }` instead of `"brightness"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `step` | `5` | How much each step changes the brightness, in % (1 to 25) |
| `showChanges` | `true` | Shows the level on the screen for a moment when the bar is hidden, such as behind a fullscreen window |

## What it needs

- A screen or a keyboard light that can be dimmed, as on most laptops
- `systemd`, which makes the change for you
