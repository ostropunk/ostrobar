# calendar

The date. Its card is a calendar with an agenda, where you add, change and delete events.

## Using it

- **The tab**: today's date. On a side bar the day's number; folded out, the date and what's on next.
- **The month**: today is marked, a dot is a calendar with something on, a holiday is red and underlined. ‹ › or the wheel: another month.
- **A day**: its events, the weather if a pill gives it, sunrise and sunset. Press a week number, or Week, for a whole week.
- **An event**: press it to see all of it. Edit and Delete are there; Delete asks first. One that repeats, lasts
  several days or is in a calendar that can't be written to is changed in your calendar app.
- **Its place**: the location is looked up on the map (Photon, OpenStreetMap's data), near your place, when the
  event is opened; what's found is kept while the bar runs. With your home set and the event ahead, it asks when to
  leave (`leave-by`: departures, the map) by `"travelBy"`, and shows the ways.
- **Send to**: a reminder when it's time to leave, the place, or the event itself (it rings `"alarmBefore"` minutes
  before), to the pills that take them: the clock's alarm, the phone. An event over a whole day has nothing to ring at.
- **A new one**: + beside Day and Week, or `c`: title, all day or its times, which calendar, the place. It goes in
  `"defaultCalendar"`, else the first calendar that can be written to. An event that's changed keeps its UID, its
  alarms and its guests.
- **Esc** steps back: from the form or an event to the day, then closes the card.

The card's keys, here as they come (your own: `"calendar"` in `~/.config/ostrobar/keys.json`):

| Key | |
|---|---|
| the arrows | a day, a week |
| `Home` `End` | the week's first day and its last |
| `PageUp` `PageDown` | the same day in the month before and after |
| `Enter` | on to the day's events |
| `n` `p` | the next month and the one before; a week in week view |
| `t` | today |
| `d` `w` | a day, a week |
| `c` | a new event |
| `e` `Delete` | change, delete the event that's open, or the one the keyboard is on |
| `?` | these keys |

## Other pills

What an open event asks and sends is above. What it gives others:

Turned on with `"extras": { "calendar.add": true }`, in ⚙ → Pills or your config:

- an event sent here (`text/calendar`) goes into `"defaultCalendar"`, under its own UID and with its reminder; sent
  again it replaces what it put there, taken back it's deleted
- `events` is answered: the events between `from` and `to` (milliseconds, at most 31 days), each with its title,
  calendar, `allDay`, `start` and `end`

## What it needs

- [khal](https://github.com/pimutils/khal), which reads the calendars. Its config must write dates as `%Y-%m-%d` and times as `%H:%M`.
- `curl`, for the place search. Only the location's text and your place, rounded as `"roundHome"` says, go out.
- [vdirsyncer](https://github.com/pimutils/vdirsyncer), if they're to be kept in step with a server. An event's
  calendar is synced before it's changed or deleted (a server's own late change would win otherwise) and after; the
  pairs are those in vdirsyncer's config whose storage is the calendars' folder.

A calendar's colour is the colour of the theme that's nearest its own, a different one for each of up to seven calendars.

## Settings

In ⚙ → Pills, or your config: `{ "calendar": { "rows": 24 } }`. All of them, with their defaults, are in
[CalendarConfig.json](CalendarConfig.json).

The calendars are read when the card opens on days that haven't been read, and again every 15 minutes while it's open (`"refreshAfter"`).
