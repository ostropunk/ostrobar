# Resources

What the bar costs in memory and CPU, measured on the developer's machine: two monitors (2560×1440
and 2560×1600), every pill of the default bar, Quickshell 0.3.2. Your numbers depend on the
monitors, the pills and the graphics driver.

## The processes

It's always **one Quickshell process**, whatever the number of monitors and bars: one QML engine,
and every pill's data (music, mail, notifications, weather …) loaded once and shared by all bars.
Besides it, only these run for long:

| Process | When | Memory |
|---|---|---|
| Quickshell (the bar) | always | ~530 MB PSS (2026-11-25); ~210 MB of it its own (private), the rest shared libraries and the graphics driver |
| `mail.py` | with the mail pill; quits a minute after the last bar | ~25 MB PSS (RSS ~34 MB) |
| `gawk` + `dbus-monitor` | with the notification pill: which app sent a notification | ~11 MB RSS |
| `cava` | with the cava pill, only while something plays | a few MB |
| a Python pill's `pill.py` | per Python pill on the bar | its own |

The other scripts (the agenda, the weather, departures, updates, the symbols) run for a moment and
exit.

## Memory

| | Cost |
|---|---|
| a bar on another edge (`"bar": { "top": …, "bottom": … }`) | ~7–8 MB per monitor: one more window (2560 × 934 px) |
| a big pill (mail, calendar, music, launcher) | 1–9 MB each, per monitor: its views are built at start |
| the settings card | small since 2026-11-21: one `find` for the theme list (`Catalog.qml`); a `FolderListModel` per scheme row cost ~5 MB each (~80 MB in all) |

A bar window is as tall as its tallest card can reach (at least the bar plus 900 px), even while
every card is closed: that's most of a window's cost. Only the bar's strip is reserved on the
screen, and clicks pass through the rest.

## CPU

| | Cost |
|---|---|
| the whole bar, idle | ~0.13 % of one core (2026-11-21) |
| the system pill, card closed | ~0.07 % of one core: it reads `/proc` and hwmon as files, no processes |

What runs on a timer, and when:

| Pill | Every | Only while |
|---|---|---|
| system | `interval` (2 s) | always (the readings); the graphs, `top` and the GPU only with its card open |
| lockKey | 1 s (the keyboard LEDs; there's no event to wait for) | always |
| departures | 1 s (which departures are next); the provider: SL, Swiss, Entur 30 s with the card open, 60 s when one is near, 180 s otherwise; Transitous 60 / 120 / 300 s | always |
| music | 1 s (the position); 5 s MPD's status (MPD); 1.5 s MPD's status | playing; playing; a card open |
| phone | 20 s (reachable, battery) | always |
| weather | 30 min; on opening when older than 10 min | always |
| updates | a minute after start, then at most hourly | always |
| calendar | vdirsyncer every 15 min (a systemd timer, not the bar) | |
| clock | 1 s safety check (the alarms are systemd timers) | an alarm or the timer is set |

Everything else waits for events (PipeWire, BlueZ, NetworkManager, Hyprland, MPRIS, D-Bus).

## Measuring

- Memory: `awk '/^Pss:/{s+=$2} END{print s" kB"}' /proc/$(pgrep -f "qs -p .*ostrobar")/smaps_rollup`;
  the system pill's card shows the bar's own too.
- Animations: `tests/burst.sh` ([testing](../../tests/README.md)).
