# Weather (`weather`)

Shows the weather where you are: now, the next 12 hours and the coming week. You don't need an account.

## Use it

The bar shows the weather and the temperature. Click the pill, or rest the cursor on it, for the rest: wind, rain, humidity, sunrise and sunset, hour by hour and day by
day.

With the keyboard, ↑ and ↓ move between the parts, and ← and → along the hours.

If the service doesn't answer, you see the last forecast, marked "offline". If the forecast is old, the card says when it was fetched.

## Choose your place

1. Press the marker next to the place's name in the card.
2. Type a town and press Enter.
3. Pick it in the list. The bar suggests a weather service that suits the country.
4. Press **Save**.

This changes the location for the whole bar, but not your home address.

Your location is saved in your keyring. If the keyring is locked when the bar starts, you are asked to unlock it. If you closed that question, click the pill to be asked again.

You can also use a command: `ostrobar location set Stockholm 59.33 18.07`.

## Choose a weather service

| `provider` | Covers |
|---|---|
| `smhi` | The Nordic countries |
| `metno` | The whole world, best in the Nordic countries |
| `openmeteo` | The whole world |
| `brightsky` | Germany, and parts of Europe |
| `fmi` | Scandinavia, Finland and the Baltic countries |

You can choose it in the card, next to the place. If yours isn't here, you can [write a small program](../../docs/reference/providers.md) that gives the weather.

MET Norway (`metno`) likes to know how to reach its users. You can give a web site or a mail address in the card, but you don't have to. It is saved in your keyring and sent only to
them.

## Together with other pills

With `weather.now` turned on, automations can follow the weather, and the calendar shows it for each day. The other pills don't learn where you are.
[More about sharing](../../docs/how-to/pills-together.md).

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "weather": { "provider": "openmeteo" } }` instead of `"weather"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `provider` | `"smhi"` | The weather service. See above |
| `updateEveryMinutes` | `30` | Minutes between updates (10 to 360), while the pill is visible |
| `hours` | `12` | How many hours the card shows (1 to 24) |
| `days` | `7` | How many days the card shows (1 to 14). The service may have fewer |
| `model` | `""` | Only for `openmeteo`: uses the forecast of a certain weather service, such as `"icon_seamless"` (Germany). `""` lets Open-Meteo choose |

Celsius or Fahrenheit is chosen for the whole bar: [temperatures](../../docs/how-to/dates-and-units.md).

## What it needs

- `curl`
- `libsecret`, and a keyring such as GNOME Keyring or KeePassXC, to save your location safely

[Privacy](../../docs/reference/privacy.md) says what the weather service gets to know.
