# Clock (`clock`)

Shows the time. It also has a timer and alarms, and shows them on the bar when they are on.

## Use it

Click the pill to open the timer and the alarms.

- **Set a timer:** turn the wheel over the minutes or seconds, or use the buttons.
- **Set an alarm:** type a time, such as `7:30`, `0730` or `7:30 pm`, and press +. It can ring once or every day.
- **When it rings:** press **Stop**, or click the time on the bar. You can also snooze an alarm, or restart a timer.

Music and video pause while it rings, and continue when you have answered.

Esc closes the card, but doesn't stop the ringing. If nobody answers, it stops by itself after a minute.

**Good to know:**

- Alarms ring even if the bar isn't running.
- They can't ring while the computer is asleep or turned off. If an alarm is 10 minutes late or more, you get a notification that you missed it instead.

There are also [commands](../../docs/reference/commands.md#the-pills), such as `ostrobar clock timer start 10`.

## Together with other pills

With `clock.alarm` turned on, you can send an event from another pill to set an alarm for it. [More about sharing](../../docs/how-to/pills-together.md).

If you have the phone pill, an alarm can also ring on your phone.

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "clock": { "snoozeMinutes": 10 } }` instead of `"clock"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `snoozeMinutes` | `5` | How long an alarm snoozes, in minutes |
| `ringSeconds` | `60` | How long it rings if nobody answers, in seconds |
| `maxLateMinutes` | `10` | An alarm that is this many minutes late doesn't ring. You get a notification instead |
| `ringElsewhere` | `true` | Also rings on your phone, if the phone pill allows it |

A 12- or 24-hour clock is chosen for the whole bar: [dates and times](../../docs/how-to/dates-and-units.md).

## What it needs

- `pipewire` and `sound-theme-freedesktop`, for the sound
- `systemd`, for alarms to ring when the bar isn't running
- `libnotify`, and a program that shows notifications, such as the [notification pill](../notification/README.md)
