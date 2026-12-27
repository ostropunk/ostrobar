# Departures (`departures`)

Shows the next departure from your stop and when you have to leave. You can also plan trips.

## On the bar

You see the next departure you have time to catch, and how many minutes are left. When it is almost time to go, you also see how soon you have to leave.
⚠ means that there is a disruption, or that the times are old.

## Choose your public transport

The pill shows Stockholm until you choose something else under ⚙ → **Pills**.

| `provider` | Covers |
|---|---|
| `sl` | Stockholm |
| `swiss` | Switzerland |
| `entur` | Norway |
| `transitous` | Many countries. Run by volunteers |

Pick your stop again after you change it. If yours isn't here, you can [write a small program](../../docs/reference/providers.md) that gives the departures.

## Departures from your stop

Click the pill to see the board. The line under the stop's name says what is shown, such as "Line 4 ⌄ towards Harbour ⌄ 5 min ⌄". Press a part of it to change it:

- **The lines:** all of them, one kind such as the metro, or those you pick
- **The direction:** when you have picked one line
- **The walk:** how long it takes you to get to the stop. Departures you can't catch are dimmed

**Change stop** with the search button. Press ⌂ to make it your home stop.

**Get a reminder** by pressing 🔔 next to a departure, and then **Notification**. You are told when it is time to go, also if the departure is late. Press it again
to remove the reminder. You can also send the departure to the clock or the calendar, but it then keeps its time even if there are delays.

## Plan a trip

Open **Trip** and search for a stop, or pick a recent one. You can leave now, leave at a certain time, or arrive by a certain time. Press **Later trips**
in the list to see more. If you have chosen a time, there is also **Earlier trips**. If you have the
[map](../atlas/README.md), you can see the trip there.

## Together with other pills

With `departures.trip` turned on, you can send a place from another pill to plan a trip there. The calendar can also tell you when to leave.
[More about sharing](../../docs/how-to/pills-together.md).

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "departures": { "provider": "swiss" } }` instead of `"departures"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `provider` | `"sl"` | Where the times come from. See above |
| `stop` | T-Centralen | Your home stop. Choose it with ⌂ in the card |
| `walkMinutes` | `5` | Minutes to walk to the stop (0 to 60). You can also change it in the card |
| `rows` | `18` | How many rows are shown before the list scrolls (6 to 40) |
| `lineColors` | `"official"` | `"official"` uses each line's own colour. `"theme"` uses one colour for each kind of transport. Only for `entur` and `transitous` |
| `colors` | | The theme's colour for each kind of transport: `metro`, `train`, `tram`, `bus` and `boat` |

**How often it updates**

The board updates while the pill is visible and you are at the computer. While you are away, the minutes still count down, and when the last known departure has left, you see
when the board was updated. It also updates when you press ↻, and more often while a reminder is waiting. If the
service doesn't answer, you see the last times, marked "offline".

| Setting | Default | The board updates when |
|---|---|---|
| `updateWhenMinutesLeft` | `30` | It covers less time than this many minutes. A short list is updated when half of its time has passed |
| `updateWhenMinutesOld` | `60` | It is this many minutes old |
| `maxAgeSecondsOnOpen` | `120` | You open the card and it is older than this many seconds |
| `maxAgeSecondsOnLine` | `90` | You pick a line and it is older than this many seconds |

## What it needs

- `curl`

The services' terms are in [THIRD-PARTY.md](../../THIRD-PARTY.md#departures). [Privacy](../../docs/reference/privacy.md) says what they get.

## Add another service

This is for developers. Add a file in `src/provider/`, with `sl.rs` as the model, and a line in `BUILT_IN_PROVIDERS` in `src/provider.rs`.
