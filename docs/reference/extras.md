# Extras between pills

Each pill does its own job alone. Some can also do something for other pills, the automations or you: the
weather pill can tell the automations and the calendar what the weather will be, the clock can set an alarm
for an event, the map can turn dark when an automation says so. These are the pill's **extras**.

Extras are **opt-in**: each is off until you turn it on. Off, it's as if that part of the pill weren't
there. The pills that would have used it do without, with no message and nothing broken: the button
or the line just isn't there.

## Turning them on and off

- **⚙ All settings → Pills**: each pill shows its extras, a sentence each, with on and off.
- **The installer** lists the extras of the pills you chose and asks which to turn on.
- **config.json**: `"extras": { "weather.now": true, "clock.alarm": true }`. An extra not set to
  `true` is off.

An extra works while its pill is on the bar, or added as a
[background service](config.md#background-services) (its work without anything shown). Adding a
pill as a background service turns its extras on with it: they're what it does then.
`ostrobar share catalog` lists the extras on your bar now (`"on": true` for the ones turned on).

A config from before extras were opt-in gets `"extras"` written in once, with every extra of its
pills turned on, so nothing goes away with the update.

## The list

| Name | Pill | What you get with it on | Used by | Off |
|---|---|---|---|---|
| `atlas.show` | map | a place shown on the map (Send to → Map) | the calendar's event place, departures, a geo: link | no Map in Send to |
| `atlas.route` | map | a trip or route shown on the map | departures' journeys | no map button on a journey |
| `atlas.scheme` | map | the map light or dark | the automations' `"set": { "map-scheme": … }` | the automation leaves the map alone |
| `brightness.screen` | brightness | the screen's brightness (only where there's a screen light) | the automations' `"set": { "brightness": … }` | the automation leaves the screen alone |
| `calendar.add` | calendar | an event put into your calendar (Send to → Calendar) | departures' reminders, events from outside | no Calendar in Send to |
| `clock.alarm` | clock | an alarm at an event's time (Send to → Alarm) | the calendar's events and "Alarm then", departures' reminders | no Alarm in Send to |
| `departures.trip` | departures | a trip planned to a place | the calendar's event place, the map | no Plan a trip in Send to |
| `mail.compose` | mail | a new mail with a place, link, text or event in it (Send to → Mail), in the envelope's own mail or, as a background service, in your mail client | Send to everywhere | no Mail in Send to |
| `mail.notices` | mail | its new-mail notifications left out of the bell's list while the envelope is on the bar (the popup still shows) | the notification pill | each new mail also in the bell's list |
| `notification.dnd` | notification | do not disturb on or off | the automations' `"dnd"` | the automation does nothing |
| `phone.send` | phone | things sent to your phone, and a ring there | Send to everywhere, the clock's alarms (`ringElsewhere`) | no Phone in Send to |
| `signal.notices` | signal | Signal's notifications, and the phone's Signal mirrored by KDE Connect, left out of the bell's list while the Signal pill is on the bar (the popups still show) | the notification pill | Signal's messages also in the bell's list |
| `weather.now` | weather | the weather now and the forecast (Share's `weather` question) | the automations' `"weather"` and `"forecast"`, the calendar's day | weather automations never hold; the calendar shows only the sun |

Questions answered (Share's `ask`):

| Question | Answered by | Used by | Without an answer |
|---|---|---|---|
| `leave-by` | `atlas.show` (every way from home), `departures.trip` (public transport from your stop) | the calendar's "Leave home at" | no line about when to leave |
| `events` | `calendar.add` | the automations' `"event"` | event automations never hold |
| `weather` | `weather.now` | the automations, the calendar's day | as above |
