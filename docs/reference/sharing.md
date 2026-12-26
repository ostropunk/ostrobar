# Sharing between pills

This page is for those who make a pill. It explains how pills send things to each other and ask each other questions. The code calls this **Share**. For users, see
[pills together](../how-to/pills-together.md).

- [How it works](#how-it-works)
- [Send something](#send-something)
- [Receive something](#receive-something)
- [Ask a question](#ask-a-question)
- [What can be sent](#what-can-be-sent)
- [What can be asked](#what-can-be-asked)
- [Limits](#limits)

## How it works

Pills never talk directly to each other. The bar passes everything on, and doesn't read it.

A pill that can receive something, or answer a question, says so in its `hello`. This is called a **receiver**. The user decides whether each receiver is on, under ⚙ or with
[`extras`](config.md#more). While it is off, it is as if it didn't exist. If something was sent before the user turned the receiver off, the sender can still take it back or ask about it.

**Two rules for everything that is shared:**

- **Send values, not finished text.** Times are milliseconds since 1970, and temperatures are in °C. The pill that shows them writes them the way its user has chosen. See
  [how the user wants things written](protocol.md#how-the-user-wants-things-written).
- **Never share a password or another secret.** A pill that needs one reads it from the keyring itself.

## Send something

What is sent is called a **parcel**:

| Field | What it is |
|---|---|
| `type` | [What it is](#what-can-be-sent), such as `geo` |
| `data` | The content, always as text |
| `label`? | A short name for it, to show to the user |
| `key`? | Your own name for the thing. If you send something with the same `key` again, it replaces the earlier one |

1. Ask who can receive it, with `receivers`. The one that was used last comes first.
2. Send it with `send`. `to` is the receiver's `id`.
3. The answer is `sent`. If `id` is null, it wasn't taken, and `info` says why. Otherwise keep the `id`, and show `info` to the user, such as "Alarm 07:40".

```json pill
{"msg": "receivers", "request": 1, "type": "geo"}
{"msg": "send", "request": 2, "to": "atlas.show", "parcel": {"type": "geo", "data": "geo:59.33,18.06?q=The%20museum", "label": "The museum"}}
```

With the `id`, you can take it back (`withdraw`) or ask how it is going (`state`). The answers are:

| State | What it means |
|---|---|
| `active` | It is still there, such as an alarm that hasn't rung |
| `done` | It is over |
| `gone` | It isn't there any more, for example because the user removed it |
| `unknown` | The receiver doesn't know it, or didn't answer |

## Receive something

Describe each receiver in your `hello`:

| Field | What it is |
|---|---|
| `id` | Your pill's name, a full stop, and a word: `clock.alarm` |
| `types`? | The types it takes |
| `questions`? | The questions it answers |
| `label` | Its name in lists such as "Send to", in the user's language |
| `icon`? | Its icon |
| `shows`? | `true` if it only shows what it gets, and never acts on it. It can then receive things from outside the bar without the user being asked |

Also describe it under `extras` in `<Name>Config.json`, so that the user can turn it on: `"extras": { "clock.alarm": "You can send an event from another pill to set an alarm for it." }`.

You get a `parcel` message, and answer with `receipt`:

```json bar
{"msg": "parcel", "request": 7, "receiver": "clock.alarm", "id": "calendar:x1", "from": "calendar", "parcel": {"type": "text/calendar", "data": "BEGIN:VCALENDAR…", "label": "Dentist"}}
```

```json pill
{"msg": "receipt", "request": 7, "info": "Alarm 07:40"}
```

- `info` is a short text for the sender to show. Null means that you didn't take it, and `reason` says why, for the log.
- If you have seen the `id` before, replace what you had.
- `withdraw` means that the sender takes it back. `parcelState` asks how it is going.

## Ask a question

Send `ask` with the name of the question and its `data`. You don't have to know who answers. There is one `answer` message for each pill that has an answer, and the one with `last` is the final one.

```json pill
{"msg": "ask", "request": 3, "question": "weather", "data": {}}
```

```json bar
{"msg": "answer", "request": 3, "by": {"id": "weather.now", "label": "Weather"}, "answer": {"condition": "rain", "temperature": 8.5}, "last": true}
```

To answer a question yourself, reply to `question` with `answer`. Send null if you can't answer it.

## What can be sent

Standard formats are used where there is one.

| `type` | `data` |
|---|---|
| `geo` | A place, as a `geo:` address with a name: `geo:59.33,18.06?q=The%20museum` |
| `text/calendar` | One event, in the iCalendar format. It needs `UID` and `DTSTART`. An alarm inside it becomes the reminder. Only the title, time, place and reminder are read, so an event that repeats counts once |
| `text/uri-list` | Links, one on each line |
| `text/plain` | Any text |
| `application/gpx+xml` | A trip, in the GPX format, with a track for each part. The first and last point of a track have a name, and a time if it is known. The track's `type` says how you travel, such as `walk`, `bike`, `car` or `transit` |
| `picture` | Pictures: the full path of each file, one on each line |
| `notification` | A short text to show as a notification |
| `brightness` | The screen's brightness in %, a whole number from 1 to 100. It is restored when it is taken back |
| `map-scheme` | `light` or `dark`, for the map |
| `do-not-disturb` | `on` or `off` |

You can invent types of your own. Start them with your pill's name.

## What can be asked

### `weather`

The weather where the bar is. `data` is empty: `{}`.

| Field in the answer | What it is |
|---|---|
| `condition` | `clear`, `partly`, `cloudy`, `fog`, `rain`, `sleet`, `snow` or `thunder`. Empty if it isn't known |
| `temperature` | In °C |
| `hours` | A list of the coming hours: `at` (when it starts, in milliseconds) and `condition` |
| `days` | A list of days: `date` (`2026-12-24`), `condition`, `min` and `max` (in °C) |

### `events`

What is in the calendar between two times.

| Field in the question | What it is |
|---|---|
| `from`, `to` | In milliseconds, at most 31 days apart |

The answer is a list of events, with `title`, `calendar`, `allDay`, and `start` and `end` in milliseconds.

### `leave-by`

When to leave, to be somewhere in time.

| Field in the question | What it is |
|---|---|
| `to` | Where to, as a `geo:` address |
| `from`? | Where from |
| `arrive` | When to be there, in milliseconds |
| `modes` | A list of ways to travel: `transit`, `walk`, `bike` or `car` |

The answer is a list of ways to get there. An empty list means that there is no way to be there in time.

| Field in the answer | What it is |
|---|---|
| `mode` | One of the ways above |
| `leave`, `arrive` | When you leave and when you are there, in milliseconds |
| `label` | More about it, such as "from Harbour". It may be empty |

### `is-own-notification`

The notification pill asks this for each new notification, so that a message isn't listed twice. `data` has the app's `entry` and `app` name, and the notification's `title`.

Answer `true` if your pill already shows it. It is then left out of the list, but still pops up.

## Limits

| | |
|---|---|
| Taking a parcel | Within 10 seconds |
| Answering a question | Within 30 seconds |
| Receivers | At most 32 for each pill |
| Unanswered parcels and questions | At most 64 at a time for each pill |

A pill that doesn't answer in time counts as having failed, so nobody waits forever.

Answers are kept for 15 minutes. If the same pill asks the same question again, it gets the same answer.
