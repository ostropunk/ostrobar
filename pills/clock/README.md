# clock

The time, and a running timer. Its panel holds the timer.

## Using it

- **Click**: the timer. The wheel over its minutes or seconds changes them; so do the buttons, with the keyboard too.
- When it rings the panel opens. Click the time, or Stop, to silence it. Esc closes the panel and it rings on. After a minute
  it's silent by itself.
- What plays is paused while it rings, and goes on when you've answered.
- It rings with the bar down too.
- A 12- or 24-hour clock: `"dateTime"` in your config, or the pill's own:
  `{ "clock": { "dateTime": { "clock": "12h" } } }`.

The alarms aren't here yet.

## Commands

`ostrobar-rs clock timer …`: [commands](../../docs/reference/commands.md#the-pills).

## Requirements

`systemd` (without it, it rings only with the bar), `libnotify` and a notification daemon, `pipewire` (`pw-play`) and
`sound-theme-freedesktop` for the sound.

Why it's made this way: [decisions](../../docs/explanation/decisions.md#the-clock).
