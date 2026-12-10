# weather

The weather now, the next 12 hours and 7 days, from a service that needs no account or key.

## Using it

- **Hover**: now (with sunrise and sunset under the temperature), the next 12 hours, 7 days.
- °C or °F: `"units"` in your config, or the pill's own (`{ "weather": { "units": { "temperature": "fahrenheit" } } }`; [units](../../docs/reference/config.md#units)).
- It uses the bar's place: `"location": { "name", "lat", "lon" }` in your config (Stockholm by default). The set-up finds your place by name and suggests the service made for your country.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `provider` | `"smhi"` | "smhi" SMHI (Sweden): the Nordics<br>"openmeteo" Open-Meteo: the whole world ("model" below picks a national weather service's model)<br>"metno" MET Norway (yr.no): the whole world, best in the Nordics<br>"brightsky" DWD (Germany) through Bright Sky: Germany, Europe from DWD's stations<br>"fmi" FMI (Finland): Scandinavia, Finland and the Baltics |
| `model` | `""` | (only with `provider` "openmeteo") Open-Meteo only: "" (its best match), or e.g. "icon_seamless" (DWD), "meteofrance_seamless", "knmi_seamless", "dmi_seamless", "ukmo_seamless", "metno_seamless" |
| `contact` | `""` | (only with `provider` "metno") MET Norway asks apps to name a contact in their User-Agent: a website or an address of yours, if you like (sent only to the provider you chose); empty: the bar's name only. The setup keeps it in the keyring when there is one: the setting then says "keyring" |

In your `config.json`: `{ "weather": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `weather refresh` | fetch again |
| `weather setLocation "<name>" <lat> <lon>` | the bar's place (written into your config) |
| `location set "<name>" <lat> <lon>` · `location get` | the same, from any script |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `python`.

Set-up: `python3 pills/weather/scripts/setup.py` (the install helper runs it when you choose the pill).

`python3 commands/check.py` says what's missing.
<!-- /generated -->

## How it works

`Weather.qml` runs `scripts/weather.py`, refreshed on opening when older than 10 minutes, cached 10 minutes per provider and place. Every provider's weather codes become SMHI's symbols (Wsymb2), so the icons and the automations' weather words work with all of them. It provides the hook `weather.condition`.
