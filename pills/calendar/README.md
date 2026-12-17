# calendar

The date. Its card is a calendar with an agenda.

## Using it

- **The tab**: today's date. On a side bar the day's number; folded out, the date and what's on next.
- **The month**: today is marked, a dot is a calendar with something on, a holiday is red and underlined. ‹ › or the wheel: another month.
- **A day**: its events, the weather if a pill gives it, sunrise and sunset. Press a week number, or Week, for a whole week.
- **An event**: press it to see all of it.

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
| `?` | these keys |

## What it needs

- [khal](https://github.com/pimutils/khal), which reads the calendars. Its config must write dates as `%Y-%m-%d` and times as `%H:%M`.
- [vdirsyncer](https://github.com/pimutils/vdirsyncer), if they're to be kept in step with a server.

A calendar's colour is the colour of the theme that's nearest its own, a different one for each of up to seven calendars.

## Settings

In ⚙ → Pills, or your config: `{ "calendar": { "rows": 24 } }`. All of them, with their defaults, are in
[CalendarConfig.json](CalendarConfig.json).

The calendars are read when the card opens on days that haven't been read, and again every 15 minutes while it's open (`"refreshAfter"`).
