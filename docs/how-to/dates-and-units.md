# Set times, dates and units

By default times, dates, weeks and temperatures follow the bar's language: every language the bar has so
far (English as in Britain) gives a 24-hour clock, weeks from Monday, ISO dates (2026-11-25) and °C. Change any of them in your
`~/.config/ostrobar/config.json`; every option is in [the config reference](../reference/config.md#dates-and-times).

**From the bar**: ⚙ → **All settings →** → **Date and time** or **Units**, and click what you want
(a date pattern of your own: type it, Enter). It's written into your config as below.

**In the file**:

1. Add `"dateTime"` with only what you want different:
   ```jsonc
   "dateTime": { "clock": "12h", "date": "mdy", "weekStart": "sunday" }
   ```
   - `clock`: `"12h"` or `"24h"`
   - `date`: `"iso"`, `"dmy"`, `"mdy"`, `"dots"`, `"long"`, `"language"`, or your own pattern
     (`"ddd d MMM yyyy"`)
   - `weekStart`: `"monday"`, `"sunday"` or `"saturday"`
2. No week numbers in the calendar: add `"weekNumbers": false`.
3. Save: every pill follows at once.

**Temperatures in °F**: `"units": { "temperature": "fahrenheit" }` (or `"celsius"`). The weather
and the system pill follow; the services and sensors still measure in °C, and the bar converts.

**One pill different**, like the clock in 24 hours while the rest is 12: give it its own
`"dateTime"` in the row:

```jsonc
{ "clock": ["calendar", { "clock": { "dateTime": { "clock": "24h" } } }] }
```

The same for units: `{ "weather": { "units": { "temperature": "celsius" } } }`.
