# Calendar (`calendar`)

Shows today's date. Its card is a calendar where you can see, add, change and delete events.

## Use it

- **Rest the cursor on the pill** to see the month.
- **Click the pill** to open the whole calendar.

In the month, a dot means that something is planned that day. Public holidays are red and underlined. Use ‹ and ›, or the wheel, to change month.

**Choose a day** to see its events, and sunrise and sunset. Press **Week**, or a week number, to see a whole week.

**Add an event** with + or the `c` key.

**Change or delete an event** by opening it. Some events can only be changed in your usual calendar app: those that repeat, those that last several
days, and those in a calendar that is read-only.

**See where an event is:** if it has a place, the card shows it on a map. The card can also tell you when to leave. For public transport, turn on `departures.trip` for the [departures](../departures/README.md). Otherwise, turn on `atlas.show` for the
[map](../atlas/README.md). [How to turn them on](../../docs/how-to/pills-together.md#turn-it-on). The time is counted from the place you have chosen for the bar.

**Send an event on:** from an open event you can set an alarm, or send the event to your phone.

Esc takes you one step back, and in the end closes the card.

## Shortcuts

| Key | What it does |
|---|---|
| Arrow keys | Go to another day or week |
| Home, End | The first or last day of the week |
| Page Up, Page Down | The same day in the previous or next month |
| Enter | Go to the day's events |
| `t` | Today |
| `d`, `w` | Show a day, or a week |
| `n`, `p` | The next or previous month. In the week view: week |
| `c` | New event |
| `e` | Change the event |
| Delete, Backspace | Delete the event |
| `?` | Show the shortcuts |

You can [change them](../../docs/reference/keys.md).

## Set it up

Run this to choose where your calendars are: on a server, at Google, or only on this computer.

```sh
ostrobar setup --pill calendar
```

**With Google**, you first make a client ID and a client secret on Google's website, which let the bar read and change your calendar. The set-up shows each step, and then asks for them. It takes a
few minutes, and you only do it once.

## Together with other pills

With `calendar.add` turned on, other pills can add events to your calendar, and automations can follow your events. With `weather.now` turned on, the
calendar shows the weather for each day. [More about sharing](../../docs/how-to/pills-together.md).

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "calendar": { "rows": 24 } }` instead of `"calendar"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `defaultCalendar` | `""` | The name of the calendar for new events. `""` uses the first one that can be changed |
| `alarmMinutesBefore` | `15` | How many minutes before an event you are reminded, when you send it to the clock or your phone (0 to 1440) |
| `travelBy` | `"transit"` | How you travel to events: `"transit"` (public transport), `"walk"`, `"bike"` or `"car"` |
| `rows` | `16` | How many rows of events are shown before the list scrolls (6 to 40) |
| `folder` | `"~/.local/share/calendars"` | Where your calendars are saved |
| `updateEveryMinutes` | `15` | How often the calendars are read again while the card is open, in minutes (1 to 1440) |

How dates are written, and which day a week starts on, is chosen for the whole bar: [dates and times](../../docs/how-to/dates-and-units.md).

## What it needs

- `khal`, which reads the calendars. If you have your own settings for khal, dates must be written as `%Y-%m-%d` and times as `%H:%M`
- `vdirsyncer`, if your calendars are on a server. Each change you make is sent to the server at once
- `libsecret` and a keyring, for the password to the server
- `curl`, to find an event's place on the map
