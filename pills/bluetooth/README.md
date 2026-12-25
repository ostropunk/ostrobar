# Bluetooth (`bluetooth`)

Shows whether Bluetooth is on and whether something is connected. If the connected device reports its battery, you see that too.

## Use it

Click the pill to turn Bluetooth on or off, and to connect or disconnect your devices.

To pair a new device, press ⚙ in the card. It opens a program for that.

## Settings

Change these under ⚙ → **Pills**, or in `config.json`: `{ "bluetooth": { "lowBattery": 15 } }`.

| Setting | Default | What it does |
|---|---|---|
| `manager` | `"blueman-manager"` | The program that ⚙ in the card opens. `""` removes the button |
| `lowBattery` | `20` | Shows a device's battery in red at this level, in % |

## What it needs

- `bluez`, with `bluetooth.service` turned on
- A program for pairing, such as `blueman`
