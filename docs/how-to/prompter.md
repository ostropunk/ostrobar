# The prompter

The prompter shows a text that scrolls near the camera while you present or record a video. The text isn't visible in recordings or
screen sharing.

**A projector or another screen that shows the same picture as yours also shows the text.** So do people who can see your own screen.

## Start it

Write your text in a file, with an empty line between the parts. Then run:

```sh
ostrobar prompter speech.txt
```

The text comes up in the middle at the top of the screen that you are using. Press Space to start it, and again to pause.

To read what you have copied, run `wl-paste | ostrobar prompter -`, or press Ctrl+V in the prompter. With several screens, `ostrobar prompter --screen DP-1 speech.txt` chooses one.

## Steer it

| Key | What it does |
|---|---|
| Space, B or F5 | Starts and pauses |
| Page Down, Page Up | Goes to the next part, or back |
| Down, Up | Goes one line on, or back |
| Right, Left | Faster, or slower |
| Home | Goes to the start |
| Esc | Closes it |

A presenter's remote sends these keys too, so it works at once. If the keys do nothing, click on the prompter.

**If you show slides at the same time,** click on the slides. The remote then changes slides, and you steer the prompter with shortcuts of your own in `hyprland.lua`:

```lua
hl.bind("SUPER + F9", hl.dsp.exec_cmd("ostrobar prompter toggle"))
```

The other commands are `forward`, `back`, `nextLine`, `previousLine`, `faster`, `slower`, `restart`, `paste` and `close`.

## Is it visible in recordings?

Each time it opens, the prompter takes a picture of the screen to find out what a recording would show. You see stripes for a moment meanwhile. Below the text it then says what it
found.

- **This text isn't visible in recordings or screen sharing:** you can start. For this you need [the plugin for captures](../reference/setup.md).
- **There may be a black box in its place:** the text isn't visible either, but the plugin is missing.
- **The text isn't shown:** others would see it, or it couldn't be checked. Press Space twice if you want to start anyway.

If you start a recording that would show the text, the prompter stops and takes the text away. The first half second of the recording can show it, so start the recording before the text. It knows the bar's own recordings and those of `ffmpeg`. It can't know about every program
that reads the screen directly, such as some for remote desktops.

If Hyprland copies your screen to another one (`mirror`), the prompter notices and takes the text away. It can't notice if the cable or the projector makes the copy.

## Settings

In `~/.config/ostrobar/config.json`. They are used the next time you open the prompter.

```json
{ "prompter": { "wordsPerMinute": 120, "textSize": 48 } }
```

| Setting | Usual value | What it does |
|---|---|---|
| `wordsPerMinute` | `130` | How fast you speak, from 20 to 600 |
| `speedStep` | `10` | How much faster or slower one press makes it |
| `textSize` | `40` | The size of the text in pixels |
| `width`, `height` | `50`, `25` | The size of the box, in percent of the screen |
| `mirrored` | `false` | Turns the text around, for a glass in front of the camera |
| `countdown` | `3` | The seconds before the text starts |
| `keys` | | The keys for each command, such as `{ "toggle": ["Space", "F5"] }` |

With `reduceMotion`, the text moves on one line at a time instead of scrolling.
