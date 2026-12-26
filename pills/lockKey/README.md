# Lock key (`lockKey`)

Shows whether Num Lock or Caps Lock is on. The pill is bright when it is on, and faint when it is off.

| You see | It means |
|---|---|
| `1` | Num Lock |
| `a` or `A` | Caps Lock |

To show both, add the pill twice. Write this in [your `bar`](../../docs/reference/config.md#the-pills-on-the-bar):

```json
{ "lockKeys": [{ "lockKey": { "key": "num" } }, { "lockKey": { "key": "caps" } }] }
```

## Turn it on and off with a click

This needs permission to press keys on your keyboard. `ostrobar setup` offers to give it. You can also do it yourself. The files are in `/usr/share/ostrobar`, or in `/usr/local/share/ostrobar` if you used the install script:

```sh
sudo sh /usr/share/ostrobar/pills/lockKey/install.sh            # give permission
sudo sh /usr/share/ostrobar/pills/lockKey/install.sh --remove   # take it back
```

It works from the next time you log in. The permission only lets the bar press keys, never read what you type.

- If you have several keyboards, all of them get the same state.
- Caps Lock can't be clicked if you have made the key do something else.

## Settings

Change this under ⚙ → **Pills**, or in `config.json`.

| Setting | Default | What it does |
|---|---|---|
| `key` | `"num"` | Which key to show: `"num"` or `"caps"` |

## What it needs

- Hyprland, to turn the keys on and off
