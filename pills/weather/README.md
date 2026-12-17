# weather

The weather where you are: now, the next 12 hours and the week. From a service that needs no account or key.

## Using it

- **The tab** shows what it's like and the temperature. **Hover or click**: the card, with the wind and its gusts, rain, humidity, sunrise and
  sunset, the hours (rain as a bar, and how likely it is) and the days, each with its range on the week's scale.
- **With the keyboard**: ↑ and ↓ between the parts, ← and → along the hours.
- It's fetched every half hour while the pill is seen, and when the card is opened. With no answer the last forecast stays, and it
  says "offline".

## Where you are

To change it, press the marker beside the place's name in the card, or run `ostrobar-rs weather setup`:

1. Type a town and press Enter.
2. Pick it in the list. The service made for that country is suggested; a forecast is fetched from it.
3. Save. Your home isn't changed.

It's your config's `"location"`: `{ "name": "Stockholm", "lat": 59.33, "lon": 18.07 }`, or `"home"` when the computer stays there. Either can be
kept in the keyring: it says `"keyring"` then. If it's locked you're asked to unlock it when the bar starts; if you don't, click the pill to
be asked again. With `"roundHome": true` the service is told your home only to about 200 m (`"roundHomeTo"`).

From a script: `ostrobar-rs location set Stockholm 59.33 18.07` ([commands](../../docs/reference/commands.md)). The rest is in ⚙ → Privacy.

## The service

Beside the place in the card, or `"provider"` in ⚙ → Pills or your config (`{ "weather": { "provider": "openmeteo" } }`):

| | Covers |
|---|---|
| `smhi` (the default) | The Nordics |
| `openmeteo` | The whole world. `"model"` picks a national service's model (`"icon_seamless"`) |
| `metno` | The whole world, best in the Nordics. They ask for a contact: optional, a website or an address, set in the card, kept in the keyring and sent only to them |
| `brightsky` | Germany, and Europe from DWD's stations |
| `fmi` | Scandinavia, Finland and the Baltics |

How often it's fetched, and how many hours and days are shown: `"refresh"`, `"hours"` and `"days"`, in the same places.

Celsius or Fahrenheit: [dates and units](../../docs/how-to/dates-and-units.md).

## With other pills

They can ask what the weather is, when you allow it: `"extras": { "weather.now": true }` in your config. They aren't told where you are.

## What goes out

To the service you chose, and no other: your place to four decimals, and that it's ostrobar that asks. A place search sends the text you
typed to Open-Meteo (place names from GeoNames). What's kept: the last forecast, in
the bar's state folder, until you move or say "Forget everything" in ⚙ → Privacy.

## Requirements

`curl`. For a place in the keyring: `libsecret` (`secret-tool`), and a keyring such as GNOME Keyring or KeePassXC.

Why it's made this way: [decisions](../../docs/explanation/decisions.md#the-weather-and-where-you-are).
