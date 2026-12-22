# departures

The departures from your stop, when to go, and trips from there.

## Using it

- **The tab**: the next departure you can make, the minutes left, and the minutes until you have to go. ⚠: a disruption, or the board is old.
- **Departures**: the line under the stop says what the board shows, such as "Line 4 ⌄ towards Harbour ⌄ 5 min ⌄". Press a part to change it:
  - the lines: all, a whole kind (Metro), or the ones you pick. Press one again to take it off.
  - the direction, with one line picked
  - the walk to the stop, which decides the departures you can make. The wheel changes it too.

  Esc or ⌃ folds the choices. The stop's own notices are under the board.
- **Another stop**: the search button. ⌂ makes it your home stop, where the board starts.
- **Trip**: search for a stop, or pick a recent one. Leave now, leave at a time, or arrive by one.

- **🔔**: a reminder when it's time to go: a notification, or an event to a pill that takes them (an alarm, the calendar). A notification
  follows delays; an event keeps the time it was sent with. Press 🔔 again to remove it.
- **The map button**, with a pill that shows trips: the trip on its map.

## Other pills

Turned on with `"extras": { "departures.trip": true }`, in ⚙ → Pills or your config:

- a place sent here is planned as a trip
- `leave-by` is answered: when to leave for a place, by public transport from your home stop

## Settings

In ⚙ → Pills, or your config: `{ "departures": { "provider": "swiss" } }`.

| `"provider"` | Covers |
|---|---|
| `sl` (the default) | Stockholm |
| `swiss` | Switzerland |
| `entur` | Norway |
| `transitous` | Many countries. Run by volunteers |

A stop belongs to its provider: after a change, pick a stop again.

The other settings, with their defaults, are in [DeparturesConfig.json](DeparturesConfig.json).

## When it's fetched

Each fetch is a call to the provider, so only while the pill is seen and you're at the computer (`"awayAfter"` in your config), and when:

- half of the board's time is left, at the latest 30 minutes of it (`"boardLow"`), or it's an hour old (`"boardOld"`)
- the card is opened and the board is over 2 minutes old (`"openAfter"`)
- a line is picked and the board is over 90 s old (`"lineAfter"`)
- you press ↻

While a reminder waits, the board is fetched more often, also with the pill out of sight, so delays are noticed.

With no answer the last board stays, marked "offline".

## What goes out

To the provider, and no other: the stop's id, what you type in a search, and a trip's ends and time. What's kept: the stop, lines, direction,
walk, reminders and your last five destinations, in the bar's state folder. "Forget everything" in ⚙ → Privacy deletes the destinations.

## Requirements

`curl`. The providers' terms: [THIRD-PARTY.md](../../THIRD-PARTY.md#departures).

A new provider: a file in `src/source/`, and a line in `ALL` in `src/source.rs`. `sl.rs` is the model.
