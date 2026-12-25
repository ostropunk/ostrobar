# The prompter

This page is the design for a prompter: a text that scrolls near the camera while you present or record a video. It isn't visible in recordings or screen sharing. It is for those who
change the program.

What the user can do is [described here](../how-to/prompter.md).

**Built:** the first version, described last. It has not been tried in a running Hyprland yet.

## A program of its own

The prompter is the program `ostrobar-prompter`, in `crates/prompter`. It isn't a pill, for these reasons:

- A pill can show a card and popups, but a text that scrolls evenly on top of everything needs a window of its own.
- It works without the bar, and it can't make the bar slow. If it stops, the bar goes on.
- It uses no memory when you aren't reading.

`ostrobar prompter` starts it, as `ostrobar setup` starts the set-up. It uses GTK and gtk4-layer-shell, which the bar needs already, and the bar's theme, language and settings. A key in Hyprland or a [button](../../pills/button/README.md) starts it.

## The text

| From | How |
|---|---|
| A file | `ostrobar prompter speech.txt` |
| Another program | `wl-paste \| ostrobar prompter -` |
| The clipboard | Ctrl+V in the prompter |

The text is plain text, in UTF-8 and at most 1 MB. An empty line separates two parts. The prompter doesn't keep the text, and writes it nowhere. You write it in your own
editor.

## On the screen

The prompter is a box at the top of the screen that you are using, in the middle, where most cameras are. It lies on top of everything, takes no room from the windows, and
stays when you change workspace. With several screens, `--screen DP-1` chooses another one. It is only on one screen at a time.

- The line to read is a little way down in the box, between two marks. What you have read goes up and away.
- The text is large. Its size, and the width and height of the box, are settings.
- Below the text it says who sees it, if it is running or paused, the time that is left, and the speed in words per minute.
- `mirrored` turns the text around, for a glass in front of the camera. The rest of the box isn't turned.

## Keys and a presenter's remote

A presenter's remote is a keyboard with few keys. It usually sends Page Up, Page Down, B and F5. A key only goes to one program, so there are two ways to use the prompter:

| You are | The keys go to | You steer the prompter with |
|---|---|---|
| Recording a video | The prompter. It has the keyboard when it opens, and when you click on it | Its own keys, or the remote |
| Showing slides | The slides, after you have clicked on them | Shortcuts in Hyprland that run `ostrobar prompter toggle` |

The prompter never takes a key from another program. If it did, the remote would stop changing slides, or a word that you write would start the text.

| Action | Keys | Command |
|---|---|---|
| Start or pause | Space, B, F5 | `toggle` |
| Forward one part, or back | Page Down, Page Up | `forward`, `back` |
| Forward one line, or back | Down, Up | `nextLine`, `previousLine` |
| Faster or slower | Right, Left | `faster`, `slower` |
| From the start | Home | `restart` |
| Paste a text | Ctrl+V | `paste` |
| Close | Esc | `close` |

The keys are in the settings, since remotes differ. A command goes to the prompter that is already open.

## Speed and time left

The speed is in words per minute, since that is how speech is measured. The usual is 130. The prompter counts the words and measures the height of the whole text, and works
out how far to move in a second. The same speed therefore takes the same time, whatever the size of the text. The time left is the words left divided by the speed.

It counts three seconds down before it starts from the beginning.

## It isn't visible in captures

The prompter's layer is called `ostrobar-private-prompter`. Hyprland is told to leave out that layer from captures *before* the window is opened, and again each time Hyprland has read
its config.

**It looks, and doesn't trust the setting.** Whether the text is hidden depends on the compositor, on a plugin that may be missing or too old, and on rules that another program can change.
So the prompter takes a picture of the screen, in the same way as other programs do:

1. The box shows stripes and no text. A thin strip below it shows the same stripes, in a layer that isn't hidden.
2. The prompter takes pictures until the strip is in one. This proves that the picture is new enough, and that the prompter can recognise the stripes.
3. If the stripes of the box are in that picture too, others see the box. A faint trace is enough. If they aren't, the text is hidden. Two pictures have to agree.

It does this each time it opens, each time Hyprland has read its config again, and each time a screen comes or goes. The text is taken away first, and comes back when the check is done.

Hyprland tells at once when a screen is added or removed, but not when one that is there already becomes a copy of another. To programs, a copy is a screen that is gone, so the prompter also follows
the list of screens that every program gets. Nothing tells when a program starts to record past the compositor, so the prompter looks for one twice a second. Until then, up to half a second of the text can be in such a recording. It looks for copied screens at
the same time, in case nothing told about one.

| What it finds | What it says |
|---|---|
| The box isn't in the picture | This text isn't visible in recordings or screen sharing |
| The box is black in the picture | The same, but there may be a black box in its place |
| The box is in the picture | The text isn't shown, because others would see it |
| A recorder that reads the screen directly is running | The text isn't shown, because of the recording |
| Hyprland copies the screen to another one | The text isn't shown, because of the other screen |
| The strip never shows up, no picture can be taken, or the connection to Hyprland is lost | It couldn't be checked |

In the last four cases **the text isn't shown at all**, not even paused, until the user has pressed the key twice. What isn't known counts as seen. If it happens while the text runs, the text stops and is
taken away.

The words promise only what holds for captures, since a projector and the people in the room see what is on the screen. Until the user
has started a text once, the box warns about that. The warning only follows the first two answers in the table, because the others already say that the text can be seen. It only counts as read if it was shown.

It has to be right in the other order too, when the prompter is open and a recording is started. The names of layers make this simple: **a layer whose name begins with
`ostrobar-private` is never shown to others.** The bar sends a rule for all of them. When there is one, the capture pill records through the screen picker, as it does when something else
is hidden, and offers no recording of an area. The rule holds for every program that names its layer so, and neither the bar nor the pill knows the prompter's name.

What can't be guaranteed: a program that reads the screen directly and that the prompter doesn't know (it knows gpu-screen-recorder and ffmpeg), a copy that the cable or the projector makes, or somebody behind you. [More about this](captures.md#ways-past-hyprland).

## Screen readers and movement

- The text is ordinary text for a screen reader, which reads it when the user asks. Nothing is said by itself while the text scrolls, because the voice would be heard in the recording.
  When you pause, change the speed or are warned, that is said.
- Every state is written in words, never only in a colour.
- With `reduceMotion`, the text doesn't scroll. It moves on one line at a time, when it is time for the next line.

## What it costs

The text is laid out once, and only moved after that. It moves by whole pixels, so that the letters stay sharp. At the usual speed and size that is some 20 to 40 steps in a second, and
nothing is drawn between them. It doesn't redraw at the screen's own rate. While it is paused, it only looks for new recordings and copied screens, twice a second. One look takes about 3 ms.

The goal is less than 2 % of one processor core on the test machine. This is measured before the first version is called finished.

## What others do

Only ideas have been taken from these, and no code:

- [QPrompt](https://github.com/Cuperino/QPrompt-Teleprompter) (GPL-3.0) is a whole program for studios. It can write and mark the text itself.
- [Textream](https://github.com/f/textream) (MIT, only for macOS) keeps the text near the camera, on top of all programs, and can follow the voice.

## The first version, and later

**First:** the text from a file or another program, the box at the top, the keys, the commands, speed, time left, mirrored, hidden from others with the words above, and the
capture pill's side of it.

**Later:** follow the voice on the computer itself, marks in the text where it stops, a click that chooses where to read from, and a place that you choose by moving the box.
