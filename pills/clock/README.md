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
| Setting | Default | |
|---|---|---|
| `ringElsewhere` | `true` | true: a ringing alarm is also sent to whatever on the bar takes a notification (the phone pill: a ping on your phone); false: it rings on the computer only |

In your `config.json`: `{ "clock": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `clock timer` | the timer |
| `clock alarms` | the alarms |
| `timer start <minutes>` · `timer reset` | the timer |
| `timer toggle` | running ⇄ paused; answers `running`, `paused` or `stopped` |
| `timer setRunning true` / `false` | running / paused, whatever it was; answers as `toggle` |
| `timer state` | `running`, `paused` or `stopped`, changing nothing |
| `alarm add HH:MM` · `alarm remove HH:MM` · `alarm stop` · `alarm snooze` | the alarms |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `libnotify`, `glib2`, `systemd`, `pipewire`, `sound-theme-freedesktop`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->

## How it works

Backends `Countdown.qml`, `Alarm.qml`, `Ringer.qml`. Alarms go off through systemd user timers: `scripts/alarm-timers.sh` keeps one per pending alarm, and `alarm-fire.sh` asks the bar over IPC (`alarm fire <id> <due>`), ringing by itself when the bar is down; the bar's own check every second is a safety net. At start, alarms whose time passed meanwhile aren't rung: once-only ones are deleted, daily ones move on, and one "Missed alarm" notification names them. The timer rings from the bar to the second, with a systemd timer `ostrobar-countdown` for the same end as a backup (`timer fire countdown <due>`). It takes events through Share (`clock.alarm`, `text/calendar`): a one-off alarm at the event's reminder (or its start), labelled with its title. The ids it was sent are kept beside their alarms (`clock-share.json`, `Share.ledger`): the same id again moves that alarm, the sender can ask whether it's still set (`active`, `done` once rung, `gone`) and take it back. An event sent again without an id (same title, same moment) gives the alarm already set too. A ringing alarm is also sent to whoever takes a `notification` (the phone pill: a ping), unless `ringElsewhere` is false. A whole-day event, or one whose time has passed, isn't set: a notification says why.
