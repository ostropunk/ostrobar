# Set up the departure board

1. Run the set-up (the install helper does this when you choose the departures pill):
   ```sh
   python3 ~/.config/quickshell/ostrobar/pills/departures/scripts/setup.py
   ```
   It asks for the provider (SL in Stockholm, Switzerland, Norway, …) and finds your home stop by name.
2. Put `"departures"` on the bar if it isn't there.

**Change your home stop later**: open the board, go to the stop, and click ⌂ beside its name.

**Change the provider**: `{ "departures": { "provider": "swiss" } }` in your config, then pick a
stop again: a stop belongs to its provider. Which providers there are:
[the departures pill](../../pills/departures/README.md#requirements).

**Reminders** need the clock pill (the alarm) and the calendar pill (the event) on the bar; the
card's Send to… row picks which (the event goes in the calendar pill's `defaultCalendar`).
