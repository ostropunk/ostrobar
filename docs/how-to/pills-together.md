# Let pills work together

Pills can give each other information. For example, the calendar can show the weather for each day, or an address in one pill can be
opened on the map.

Everything here is off until you turn it on.

## Turn it on

Click ⚙, choose **Pills** and then a pill. Turn on what you want it to share.

Or write it under `"extras"` in `~/.config/ostrobar/config.json`:

```json
{ "extras": { "weather.now": true, "atlas.show": true } }
```

## What you can turn on

| Name | What you get |
|---|---|
| `weather.now` | The calendar shows the weather for each day, and automations can follow it |
| `calendar.add` | Other pills can add events to your calendar, and automations can follow your events |
| `clock.alarm` | An event in another pill can get an alarm |
| `departures.trip` | A place in another pill can be planned as a trip, and the calendar knows when you have to leave by public transport |
| `atlas.show` | Places in other pills open on the map, and the calendar knows when to leave home |
| `atlas.route` | Trips from departures are drawn on the map |
| `atlas.scheme` | Automations can make the map light or dark |
| `mail.compose` | Places, links, text and events can be sent by mail |
| `mail.notices` | New mail isn't also listed under the bell. It still pops up |
| `signal.notices` | New Signal messages aren't also listed under the bell. They still pop up |
| `phone.send` | Places, routes, links, text and events can be sent to your phone, and alarms can ring there |
| `notification.dnd` | Automations can turn on do not disturb |
| `brightness.screen` | Automations can change the screen's brightness |
| `settings.wallpaper` | A picture from another pill can become your wallpaper |

A pill you have added yourself can have more. ⚙ shows them all.

## Share without showing the pill

A pill can run in the background, without being on the bar. You could have automations that follow the weather, for example, without a
weather pill. Such a pill is called a **background service**.

Add one under ⚙ → **Pills**, or in `config.json`:

```json
{ "services": ["weather"] }
```
