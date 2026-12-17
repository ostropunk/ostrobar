# clock

The time, a running timer and the next alarm. Its panel has a page for the timer and one for the alarms.

## Using it

- **Click**: the timer and the alarms. The wheel over its minutes or seconds changes them; so do the buttons, with the keyboard too.
- **An alarm**: set its time with the wheel, the buttons, or by typing it (`7:30`, `0730`, `7:30 pm`), then +. It rings once, or
  every day. In the list it can be turned off, repeated and deleted; one that has rung once stays, off.
- When something rings the panel opens, and a notification with the same two answers: Restart (a timer) or Snooze, 5 minutes
  (an alarm; `"snooze"`), and Stop. Click the time, or Stop, to silence it. Esc closes the panel and it rings on. After a minute
  it's silent by itself (`"ringFor"`, in seconds).
- What plays is paused while it rings, and goes on when you've answered.
- It rings with the bar down too. An alarm whose time passed while the computer slept (by 10 minutes or more; `"ringLate"`) or was off is
  told of in a notification.
- A 12- or 24-hour clock: `"dateTime"` in your config, or the pill's own:
  `{ "clock": { "dateTime": { "clock": "12h" } } }`.

## With other pills

- **They can send it events**, when you allow it: `"extras": { "clock.alarm": true }` in your config. The alarm is set at the
  event's reminder, or else its start.
- **A ringing alarm is sent on** to what takes a notification, such as your phone. Not wanted:
  `{ "clock": { "ringElsewhere": false } }`.

## Commands

`ostrobar-rs clock timer …` and `clock alarm …`: [commands](../../docs/reference/commands.md#the-pills).

## Requirements

`systemd` (without it, it rings only with the bar), `libnotify` and a notification daemon, `pipewire` (`pw-play`) and
`sound-theme-freedesktop` for the sound.

Why it's made this way: [decisions](../../docs/explanation/decisions.md#the-clock).
