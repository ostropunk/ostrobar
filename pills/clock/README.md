# clock

The time, a running timer and the next alarm. Its card holds the timer and the alarms.

## Using it

- **Click**: the timer and the alarms.
- A 12- or 24-hour clock: `"dateTime"` in your config, or the pill's own: `{ "clock": { "dateTime": { "clock": "12h" } } }` ([dates and times](../../docs/reference/config.md#dates-and-times)).
- When something rings, the card opens; click the time to silence it.
- With the phone pill on the bar, an alarm rings on the phone too (a KDE Connect ping).
- Alarms ring even when the bar isn't running. Alarms missed while the computer was off aren't rung late: one notification names them.

## Settings

<!-- generated: settings -->
None.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `clock timer` | the timer |
| `clock alarms` | the alarms |
| `timer start <minutes>` · `timer toggle` · `timer reset` | the timer |
| `alarm add HH:MM` · `alarm remove HH:MM` · `alarm stop` · `alarm snooze` | the alarms |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `libnotify`, `glib2`, `systemd`, `pipewire`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->

## How it works

Backends `Countdown.qml`, `Alarm.qml`, `Ringer.qml`. Alarms go off through systemd user timers: `scripts/alarm-timers.sh` keeps one per pending alarm, and `alarm-fire.sh` asks the bar over IPC (`alarm fire <id> <due>`), ringing by itself when the bar is down; the bar's own check every second is a safety net. At start, alarms whose time passed meanwhile aren't rung: once-only ones are deleted, daily ones move on, and one "Missed alarm" notification names them. The timer rings from the bar to the second, with a systemd timer `ostrobar-countdown` for the same end as a backup (`timer fire countdown <due>`). It provides the hooks `alarm.add`, `alarm.exists` and `alarm.remove`, and takes events through Share (`clock.alarm`, `text/calendar`): a one-off alarm at the event's reminder (or its start), labelled with its title; the receipt is the alarm, so the sender can ask whether it's still set and take it back. The same event sent again (same title, same moment) gives the alarm already set, not a second one. A whole-day event, or one whose time has passed, isn't set: a notification says why.
