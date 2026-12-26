# Modes

A mode is a different bar for a certain task. For example, the bar can shrink to a few pills while you play a game, and come back
when you close it.

ostrobar comes with one mode, called `game`. It turns on by itself when you play a game from Steam.

## Make a mode

Modes are written in `~/.config/ostrobar/config.json`. This one shows only three pills while a video editor is open:

```json
{ "modes": {
    "creative": {
        "when": { "apps": ["kdenlive", "resolve"] },
        "bar": { "right": ["clock", "sound", "notification"] }
    }
} }
```

- `when` says which windows turn the mode on.
- `bar` says which pills are on the bar meanwhile. The other pills stop until the mode ends.

If several modes could be on at the same time, `game` goes first, and then the others in the order that you have written them.

## Turn a mode on and off yourself

`ostrobar mode toggle game` turns game mode on or off.

- **If it's on**, it turns off and stays off until you close the game.
- **If it's off**, the bar takes you to the game's window. If there is none, it starts the program under `startCommand`.

You can put this on a key: see [`mode.<name>` in the keyboard shortcuts](../reference/keys.md#shortcuts-anywhere-on-the-desktop).

| Command | What it does |
|---|---|
| `ostrobar mode set game` | Turns the mode on, whatever windows are open |
| `ostrobar mode set off` | Turns modes off |
| `ostrobar mode set auto` | Lets the windows and your [automations](automations.md) decide again |
| `ostrobar mode get` | Shows which mode is on |

## Run a command when a mode starts and ends

A mode can run any command when it turns on, and another when it turns off. This one stops a service that uses the graphics card
while you play, and starts it again afterwards:

```json
{ "modes": {
    "game": {
        "when": { "apps": ["^steam_app_", "^gamescope$"], "titles": ["Big.?Picture"], "steam": true, "background": true },
        "bar": { "right": ["notification", "capture", "sound"] },
        "startCommand": "steam steam://open/bigpicture",
        "onStart": "systemctl --user stop my-service",
        "onEnd": "systemctl --user start my-service"
    }
} }
```

If you write a mode called `game`, it replaces the one that comes with the bar. That is why the example has all of its settings.

- **When they run:** once the mode has been on, or off, for two seconds. A game's launcher closing just before the game opens
  doesn't count as the end.
- **Several commands:** put `;` between them, or write the path to a script.
- **One at a time:** a command waits until the one before it is done, but for no more than 30 seconds. If you start a program
  that stays open, put `&` after it. It isn't closed when the mode ends.
- **If the bar restarts** while you play, they aren't run again. If the game ended while the bar was off, `onEnd` runs about half a minute after
  the bar has started.
- **Without `"background": true`**, the mode also ends when you go to another workspace, and `onEnd` runs then.

## All settings of a mode

| Setting | What it does |
|---|---|
| `when` | Which windows turn the mode on. See below. Without it, only you or an [automation](automations.md) can turn the mode on |
| `bar` | The pills on the bar, on every screen. `false` hides the bar. Leave it out to keep your usual bar |
| `aboveFullscreen` | Fullscreen windows normally cover the bar. `true` shows the bar on top of them |
| `startCommand` | The command that starts the program, when you turn the mode on and no such window is open |
| `onStart` | A command to run when the mode turns on |
| `onEnd` | A command to run when the mode turns off |
| `notifications` | Which notifications you get. See below |
| `giveWay` | Which pills shrink or move away when the screen is too narrow, in that order. It only counts together with `bar`. A mode with a `bar` doesn't use your usual `giveWay` |

**Under `when`:**

| Setting | What it does |
|---|---|
| `apps` | Names of apps. `hyprctl clients` lists them as `class` |
| `titles` | Words in a window's title |
| `steam` | `true` includes every game that Steam starts |
| `background` | `true` counts windows you can't see, such as on another workspace. Otherwise only visible windows count |

Upper and lower case don't matter in `apps` and `titles`. They can be patterns (regular expressions): `^steam_app_` means "starts with steam_app_".

**Under `notifications`:**

| Setting | What it does |
|---|---|
| `popups` | The apps whose notifications pop up. Leave it out for all apps, or write `[]` for none |
| `bell` | The apps whose notifications are listed under the bell. Leave it out for all apps |
| `popupGroups` | Which [groups of popups](../../pills/notification/README.md) are shown |
| `critical` | `false` holds back critical notifications too. Otherwise they are always shown |

For no popups at all, write `"notifications": { "popups": [], "critical": false }`. Notifications that are held back appear when the mode ends.
