# Let pills work together

Pills can give each other information. For example, the calendar can show the weather for each day, and you can open an
address from one pill on the map.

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
| `weather.now` | Automations can follow the weather, and the calendar shows the forecast for each day |
| `calendar.add` | You can send an event from another pill to add it to your calendar. Automations can also follow your events |
| `clock.alarm` | You can send an event from another pill to set an alarm for it |
| `departures.trip` | You can send a place from another pill to plan a trip there. The calendar can also tell you when to leave by public transport |
| `atlas.show` | You can send a place from another pill to see it on the map. The calendar can also tell you when to leave for an event |
| `atlas.route` | You can see a trip from the departures pill on the map |
| `atlas.scheme` | Automations can make the map light or dark |
| `mail.compose` | You can send a place, a link, a text or an event from another pill to put it in a new mail |
| `mail.ownNotifications` | New mail isn't added to the notification list, since you already see it in the mail pill. It still pops up |
| `signal.ownNotifications` | Signal's messages aren't added to the notification list, since you already see them in the Signal pill. They still pop up |
| `phone.send` | You can send places, routes, links, text and events from other pills to your phone. Your alarms can also ring there |
| `notification.doNotDisturb` | Automations can turn do not disturb on and off |
| `brightness.screen` | Automations can make the screen brighter or darker |
| `settings.wallpaper` | You can send a picture from another pill to use it as the wallpaper for your current theme |

A pill you have added yourself can have more. ⚙ shows them all.

## Share without showing the pill

A pill can run in the background, without being on the bar. You could have automations that follow the weather, for example, without a
weather pill. Such a pill is called a **background service**.

Add one under ⚙ → **Pills**, or in `config.json`:

```json
{ "services": ["weather"], "extras": { "weather.now": true } }
```

⚙ also turns on everything that the pill can share. In `config.json`, you write it under `"extras"` yourself.
