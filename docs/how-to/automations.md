# Change things by the time of day

Automations switch the theme, do not disturb, a night light and the wallpaper by themselves. Every key:
[the config reference](../reference/config.md#automations).

1. In ⚙ All settings → Automations: **+ Add an automation**, then pick when (all day, or from a
   time, sunrise or sunset, before or after by hours:minutes), the seasons and weather, and what it
   sets, and on which days (**Repeats**: every day, week, month or year, an interval, the weekdays,
   from and until a date). Or copy one of the example sets in `config.default.json` (commented out under `"automations"`) into your
   config, or write your own:
   ```jsonc
   "automations": [
       { "from": "sunrise", "to": "sunset-00:30", "variant": "light" },
       { "from": "sunset-00:30", "to": "sunrise", "variant": "dark", "nightLight": 3500 },
       { "from": "23:00", "to": "07:00", "dnd": true },
       { "season": "winter", "weather": ["snow", "sleet"], "wallpaper": "~/Pictures/snow" }
   ]
   ```
2. Sun times are at the bar's place: [set it](set-your-place.md). Weather automations need the weather
   pill on the bar.
3. For `nightLight`: install hyprsunset and start it at login, `hl.exec_cmd("hyprsunset --identity")`.
4. Save. ⚙ now has a **Follow the automations** switch, and shows what the automations say;
   `ipc call automations now` does too.

A change by hand (⚙, the bell, a command) holds until the next automation starts or ends. Pause the
night light: `ipc call automations pause`. Which windows pause it by themselves: `nightLightExceptions`.
