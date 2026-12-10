# Set your place and the weather service

The weather and the automations' sunrise and sunset use the bar's place (Stockholm by default).

1. Run the weather set-up (the install helper does this when you choose the weather pill):
   ```sh
   python3 ~/.config/quickshell/ostrobar/pills/weather/scripts/setup.py
   ```
   It finds your place by name, suggests the forecast service made for that country (SMHI, MET
   Norway, FMI, DWD; Open-Meteo anywhere else), tries a forecast and only then writes your config.

From a script, without asking:

```sh
qs -p ~/.config/quickshell/ostrobar ipc call location set "Göteborg" 57.7089 11.9746
```

Or by hand: `"location": { "name": "Göteborg", "lat": 57.7089, "lon": 11.9746 }` in your config,
and the service as `{ "weather": { "provider": "openmeteo" } }`
([the services](../../pills/weather/README.md#settings)).
