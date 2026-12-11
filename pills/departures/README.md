# departures

A departure board and trip planner for your stop: the next departure, and when to leave.

## Using it

- **Hover**: the departures, with the track or stand each one leaves from.
- **Click**: the departures and a trip planner. Pick your stop; the filter button beside it shows or hides the lines and the walk time (lit while they show), for more room for the departures. Set a reminder with 🔔: a notification when it's time to leave, or the trip sent as an event to what takes one on the bar (the clock: an alarm; the calendar: an event in its `defaultCalendar`, which a synced calendar brings to your phone). Pick several in a row; 🔔 again takes it back from all of them. A journey's map button shows it on the map pill: the lines it takes, leg by leg.
- **A trip to a place**: in the map's place card, *Send to → Plan a trip* opens this card on the trip
  there (any pill can send a place: Share, a `geo:` URI). Every provider takes it: SL, Entur and
  Transitous route to the place itself, Swiss to the station nearest it. Without a stop yet, the place
  waits until you pick one.
- **⌂** beside the stop's name makes the stop you're looking at your home stop; the search offers it first.
- **Fetched only when needed**: the board holds the next hour or so, and the minutes left are counted
  on the bar. It's fetched again when it runs low (half of the time it covered left, at most 30
  minutes: `boardLow`; a busy stop's board covers some 15 minutes), when it's an hour old (`boardOld`),
  when you open the card and it's over 2 minutes old (`openAfter`), when you pick a line and it's over
  90 s old (`lineAfter`), and with **↻** beside "updated" in the card. Nothing while the session is
  idle (locked, or 5 minutes without input). With a reminder set it follows the provider's rate (about
  once a minute) until it's time to leave, so delays reach the reminder.
- The card names where the data comes from.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `provider` | `"sl"` | where the data comes from (scripts/providers/): "sl" (Stockholm, SL), "swiss" (Switzerland), "entur" (Norway), "transitous" (many countries). Entur and Transitous are off until ostrobar has a public page: their terms ask every app to name itself and a contact. |
| `lineColors` | `"official"` | (only with `provider` "entur" or "transitous") line colours: "official" = a line's own colour when the provider sends one (Entur, Transitous), else by kind of transport from the board's look; "theme" = always by kind (follows the theme) |
| `stop` | `{"provider": "sl", "id": "9001", "tripId": "9091001000009001", "name": "T-Centralen"}` | your home stop: where the board starts, and goes again when this changes (a stop picked in the card holds until then). The ⌂ in the card sets it, scripts/setup.py finds one by name. |
| `boardLow` | `30` | when the board is fetched again (each fetch is a call to the provider; the minutes left are counted on the bar): when less than half of the time it covered is left, at most boardLow minutes (a busy stop's board covers only some 15), or it's older than boardOld minutes (not while the session is idle); the card opened, when it's older than openAfter seconds; a line picked, lineAfter seconds. A reminder set: the provider's own rate until it's time to leave. |
| `boardOld` | `60` |  |
| `openAfter` | `120` |  |
| `lineAfter` | `90` |  |

In your `config.json`: `{ "departures": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `departures toggle` | the board |
| `departures refresh` | the board fetched now (as ↻) |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `python`, `libnotify`.

Set-up: `python3 pills/departures/scripts/setup.py` (the install helper runs it when you choose the pill).

`python3 commands/check.py` says what's missing.
<!-- /generated -->

Where the data comes from, by `provider`:

| Provider | Covers | |
|---|---|---|
| `sl` | Stockholm (SL) | |
| `swiss` | Switzerland, through transport.opendata.ch | |
| `entur` | Norway | off until ostrobar has a public page: its terms ask every app to name itself and a contact |
| `transitous` | many countries ([Transitous](https://transitous.org)), volunteer-run | the same |

A stop belongs to its provider: after switching, pick a stop again. The providers' terms: `THIRD-PARTY.md`.

## How it works

`Departures.qml` and `scripts/departures.py`, which loads a provider from `scripts/providers/<name>.py` (`INFO`, `departures`, `search`, `trip`; `sl.py` is the model) and prints one JSON format whatever the provider, with its attribution. A stop has an `id` (departures) and a `tripId` (trips), and belongs to the provider it was found with. A trip's destination may also be a place: `--to geo:lat,lon?q=Name` (RFC 5870), handed to the provider's `trip()` as `{"lat", "lon", "name"}` (SL: EFA `type_destination=coord`; Entur: `Location.coordinates`; Transitous: `toPlace=lat,lon`; Swiss: the nearest station from `/locations?x=&y=`); the last leg is called by the place's name. `Departures.qml` takes places from Share (`departures.trip`). The settings (stop, direction, walking time, recent destinations, the options folded away) are in `departures.json` in the state folder (migrated once from the SL pill's `sl.json`). `page`: 0 departures, 1 trip. "Remind me" asks the bar who takes an event (`Share.targets("text/calendar")`) and sends the trip there as one (`Share.event`: from the leave time to the departure, a reminder at its start; one UID per departure, so it's the same event everywhere); the departure's key (line, destination, timetabled time) goes with it, so sending again moves what's there. It keeps the receipts, asks what became of the reminder (`Share.state`: gone once every receiver says done or gone) and takes it back with them (`Share.withdraw`). Older reminders are converted once (receipts with `owner`), or let go (`type: "alarm"`, from before Share). It answers `leave-by` (Share.ask) for public transport: the provider's planner arriving by the time asked, from your stop, your walk to it counted. The old `reminderCalendar` setting is gone: `scripts/setup.py` takes it out of your config. A trip's legs carry their line on the map, `shape` (`[[lat, lon], …]`, at most 120 points: `departures.py`'s `thin()`; SL: EFA `coords`; Entur: `pointsOnLink`; Transitous: `legGeometry`, both decoded with the bar's `routes.py` `polyline()`; Swiss: the stops passed, straight between them); the map button shows the journey (`Share.show`: GPX, `Departures.tripParcel`) where trips are shown; with several such pills a notification asks which. Every provider's terms are in [`THIRD-PARTY.md`](../../THIRD-PARTY.md): a new one adds its own there, and its credits in `INFO`. A trip's `--when` is this computer's time; a provider whose planner reads its own zone's time turns it into that (`when_in(when, "Europe/Stockholm")`; Entur and Transitous take a time with its offset). `INFO["refresh"]` sets how often the board asks (card open / next one soon / otherwise; Transitous, volunteer-run: 60 / 120 / 300 s). `INFO["identify"]`: its terms want the app and a contact in every request (User-Agent `ostrobar-departures/<VERSION> (+<page>)`); the name and page come from [`elements/identity.json`](../../elements/identity.json) (a fork puts its own there: [CONTRIBUTING.md](../../CONTRIBUTING.md#forks)), and without a page such a provider refuses (`needsContact`, shown in the card). `OSTROBAR_CONTACT` in the environment stands in for the page. Providers now: `sl`, `swiss` (transport.opendata.ch), `entur` (GraphQL journey planner + geocoder; `ET-Client-Name: <name>-departures`), `transitous`. Swiss train numbers (5+ digits) are dropped from the line ("S"); the board's row text starts after the widest line badge (`rowTextX`). Line colours (`lineFill`): a departure or leg may carry `look` (a look colour the provider names: SL's `metroBlue` …), `color` / `textColor` (the line's own, `#rrggbb`: Entur, Transitous), else the look's colour for its `mode`. `lineColors: "theme"` ignores `color`. A departure's `platform` (SL's stop_point designation, Swiss and Entur quays, Transitous's track) shows after its time: "track" for rail (train, metro, tram), "stand" for the rest. `departures.py <provider> info` gives the name, credits and refresh without a request (the board asks it when the provider changes). Transitous has no direction ids for Sweden: a code from the headsign (stable across refreshes) stands in.

A new provider: [add a provider](../../docs/how-to/departure-provider.md).
