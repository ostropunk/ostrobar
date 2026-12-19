# lockKey

Num Lock or Caps Lock, as what it types on a keycap: "1" for Num Lock, "a" / "A" for Caps Lock. On: bright, with a
tiny lock on its corner. Off: faint. For both, two entries in one box:
`{ "lockKeys": [{ "lockKey": { "key": "num" } }, { "lockKey": { "key": "caps" } }] }`.

The lights are read from the keyboard (`/sys/class/leds`) once a second while the pill is seen.

## Switching it with a click

Only where the bar may press the key on your keyboards: your user needs write access to their event devices
(`/dev/input/event*`). `ostrobar-rs setup` offers it, and `sudo sh install.sh` in this folder gives it: a group, `ostrobar-keys`, that may
write to keyboards but never read them, from your next login. `--remove` takes it out. Without it the pill only shows the state.

- The key is pressed on each keyboard, so the compositor sees it come from that keyboard: it keeps a state for each.
  Every keyboard ends up as the opposite of the main one's.
- Caps Lock can't be switched while the layout makes its key another (`caps:escape`, `ctrl:nocaps`).

Needs, to switch: a compositor the bar knows (Hyprland).
