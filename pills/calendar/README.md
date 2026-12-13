# calendar

The date. Its card is a calendar with an agenda, where you add, open, change and delete events.

## Using it

- **Hover**: the month, with week numbers.
- **Click**: the calendar with a day or week agenda; add an event there.
- **On a side bar**: a calendar page with the day of the month on it. Hovered (or the keyboard on
  it), it folds out with the full date and the next event ("Mon 14:00 Dentist"; today's without
  the day). **Text on a side bar** (⚙ → Pills) shows the date in rows instead.
- **The day's sky**: at the top of the day (and beside each day in the week), sunrise and sunset at the
  bar's place, and the weather for the day (its icon, highest / lowest) while the forecast reaches it.
  The weather is asked of the weather pill, on the bar or as a background service; without it, only the sun.
- **An event**: a click (or Enter) opens it over the agenda: title, time, place, calendar and
  description, with **Edit** (the form, filled in; Save changes it in place, in its calendar) and
  **Delete** (asks first). Repeating events, ones over several days and read-only calendars (holidays)
  only show: change those in your calendar app.
- **An event's place**: found on the map when you open the event. Then **Place to…** takes it on
  (the map, a trip there with the departures pill, your phone).
- **Leave in time**: with your home set (⌂ beside a place on the map; config `"home"`), an event with a place that's still ahead says when to
  leave home to be there at its start, and how long the way takes (`travelBy`: public transport by
  default). The way is asked of the pills that know (the map: from home; departures: from your stop,
  your walk to it counted); without them on the bar the line isn't there. **Reminder then** sends a
  reminder for that time to whoever takes events (the clock's alarm, the phone).
- **The event itself**: **Event to…** sends it on: the clock's alarm rings `alarmBefore` minutes
  before it starts, your phone gets it as a file its calendar app adds. Only an event with a time
  (an all-day one has none to ring at).
- **Keys** in the card, much as Google Calendar's (`?` shows them):

  | Key | |
  |---|---|
  | ← → · ↑ ↓ | a day · a week |
  | Home End | the week's first / last day |
  | PgUp PgDn · p n | a month (in week view a week) |
  | t · d · w | today · day view · week view |
  | c | new event |
  | Enter · e · Delete | open · edit · delete the event |
  | Esc | back (the event, the form, the keys), then close |
  | ? | the keys |
- **With the keyboard alone** (Super+B, then the calendar, Enter): the arrows and Tab move over the
  buttons; the week numbers and the days are one stop each (Tab), where the keys above move the
  day or the week. A screen reader hears each day with what's on ("torsdag 26 november 2026, idag,
  18:00 Middag"; "fredag 27 november 2026, inget planerat"). Enter on a date (or a week number)
  goes to its agenda, where each event is a stop ("18:00–19:00, Middag"), Enter opens it (read in
  full) and ← goes back; the letters above work there too. The new event's form reads in order
  (the times as hours and minutes, ←/→ change them). **+** (Enter) starts a new
  event with the keyboard in its title: type it, and Enter saves it on that day, from the next hour on.
  For more, Esc leaves the title, ↓ goes to the times (←/→ change the hours or the minutes, Tab moves
  between them), the calendar and the place, and ✓ saves.
- The date's format, the week's first day and week numbers: `"dateTime"` in your config, or the pill's own `"dateTime"` setting ([dates and times](../../docs/reference/config.md#dates-and-times)).

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `defaultCalendar` | `""` | the calendar a new event goes in (as khal names it); "": the first one you can write to |
| `alarmBefore` | `15` | an event sent on (Send to… the clock's alarm, the phone) rings that many minutes before it starts |
| `travelBy` | `"transit"` | leave in time (an event with a place, your config's "home" set): how you go there, "transit" (public transport), "walk", "bike" or "car"; the map and departures answer it" |

In your `config.json`: `{ "calendar": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `calendar peek` | the month |
| `calendar open` | the calendar |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `python`, `khal`, `vdirsyncer`, `python-icalendar`.

Set-up: `python3 pills/calendar/scripts/setup.py` (the install helper runs it when you choose the pill).

`python3 commands/check.py` says what's missing.
<!-- /generated -->

khal with your calendars, synced by vdirsyncer. khal's dates must be YYYY-MM-DD; the set-up writes that. Calendars from CalDAV (Nextcloud, Fastmail, iCloud, mailbox.org, Posteo …; the password goes to your keyring), Google (your own OAuth client), or this computer only; synced every 15 minutes by a systemd timer.

## How it works

The backend `Agenda.qml` runs khal. One panel grows between the month and the agenda, centred under the box. It takes events through Share (`calendar.add`, `text/calendar`): one sent to it (a departure's reminder) goes into `defaultCalendar` under its own UID, quietly; the same id sent again replaces it, and it's deleted again when the sender takes it back (the ids in `calendar-share.json`, `Share.ledger`). It sends its events with their uid as the key, so an event sent twice to the alarm is one alarm. One that can't be saved says so in a notification. An event's place is searched with the bar's `elements/scripts/places.py` (Photon, near the bar's `location`; only when an event with a place is opened, and remembered while the bar runs); a `geo:` or map link there is a place already. The way from home there is a question (`Share.ask("leave-by", …)`: your home and the place as geo: URIs, the event's start, `travelBy`); each answer is one line, and the answers are kept 15 minutes by Share.
