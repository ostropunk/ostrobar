# The prompter

This page is the design for a prompter: a text that scrolls near the camera while you present or record a video. Others don't see it. It is for those who
change the program.

**Not built yet.** The first version is described last.

## A program of its own

The prompter is the program `ostrobar-prompter`, in `crates/prompter`. It isn't a pill, for these reasons:

- A pill can show a card and popups, but a text that scrolls evenly on top of everything needs a window of its own.
- It works without the bar, and it can't make the bar slow. If it stops, the bar goes on.
- It uses no memory when you aren't reading.

It uses GTK and gtk4-layer-shell, which the bar needs already, and the bar's theme, language and settings. A key in Hyprland or a [button](../../pills/button/README.md) starts it.

## The text

| From | How |
|---|---|
| A file | `ostrobar-prompter speech.txt` |
| Another program | `wl-paste \| ostrobar-prompter -` |
| The clipboard | Ctrl+V in the prompter |

The text is plain text, in UTF-8 and at most 1 MB. An empty line makes a pause between two parts. The prompter doesn't keep the text, and writes it nowhere. You write it in your own
editor.

## On the screen

The prompter is a box at the top of the screen that you are using, in the middle, where most cameras are. It lies on top of everything, takes no room from the windows, and
stays when you change workspace. With several screens, `--screen DP-1` chooses another one. It is only on one screen at a time.

- The line to read is a little way down in the box, between two marks. What you have read goes up and away.
- The text is large. Its size, and the width and height of the box, are settings.
- Below the text are the time that is left, the speed in words per minute, and a word that says if it is running or paused.
- `mirrored` turns the text around, for a glass in front of the camera. The rest of the box isn't turned.

## Keys and a presenter's remote

A presenter's remote is a keyboard with few keys. It usually sends Page Up, Page Down, B and F5. A key only goes to one program, so there are two ways to use the prompter:

| You are | The keys go to | You steer the prompter with |
|---|---|---|
| Recording a video | The prompter. It has the keyboard when it opens, and when you click on it | Its own keys, or the remote |
| Showing slides | The slides, after you have clicked on them | Shortcuts in Hyprland that run `ostrobar-prompter toggle` |

The prompter never takes a key from another program. If it did, the remote would stop changing slides, or a word that you write would start the text.

| Action | Keys | Command |
|---|---|---|
| Start or pause | Space, B, F5 | `toggle` |
| Forward one part, or back | Page Down, Page Up | `forward`, `back` |
| Forward one line, or back | Down, Up | |
| Faster or slower | Right, Left | `faster`, `slower` |
| From the start | Home | `restart` |
| Close | Esc | `close` |

The keys are in the settings, since remotes differ. A command goes to the prompter that is already open.

## Speed and time left

The speed is in words per minute, since that is how speech is measured. The usual is 130. The prompter counts the words and measures the height of the whole text, and works
out how far to move in a second. The same speed therefore takes the same time, whatever the size of the text. The time left is the words left divided by the speed.

It counts three seconds down before it starts from the beginning.

## Others don't see it

The prompter's layer is called `ostrobar-private-prompter`. Hyprland is told to leave out that layer from captures *before* the window is opened, and again each time Hyprland has read
its config.

**It says how well it is hidden before you start**, in words in the box:

| What it finds | What it says |
|---|---|
| Hyprland has taken the rule, and the plugin is there | Others don't see this text |
| Hyprland has taken the rule, but there is no plugin | Others see a black box here |
| Another compositor, or Hyprland answers with an error | Others can see this text |
| A recorder that reads the screen directly is running | The recording that is running shows this text |

In the last two cases the text doesn't start by itself. You have to press the key once more, so that you can't miss it.

It has to be right in the other order too, when the prompter is open and a recording is started. The names of layers make this simple: **a layer whose name begins with
`ostrobar-private` is never shown to others.** The bar sends a rule for all of them. When there is one, the capture pill records through the screen picker, as it does when something else
is hidden, and offers no recording of an area. The rule holds for every program that names its layer so, and neither the bar nor the pill knows the prompter's name.

What can't be guaranteed: a program that reads the screen directly and that the prompter doesn't know, a mirrored projector, or somebody behind you. [More about this](captures.md#ways-past-hyprland).

## Screen readers and movement

- The text is ordinary text for a screen reader, which reads it when the user asks. Nothing is said by itself while the text scrolls, because the voice would be heard in the recording.
  When you pause, change the speed or are warned, that is said.
- Every state is written in words, never only in a colour.
- With `reduceMotion`, the text doesn't scroll. It moves on one line at a time, when it is time for the next line.

## What it costs

The text is laid out once, and only moved after that. It moves by whole pixels, so that the letters stay sharp. At the usual speed and size that is some 20 to 40 steps in a second, and
nothing is drawn between them. It doesn't redraw at the screen's own rate. While it is paused, it does nothing at all.

The goal is less than 2 % of one processor core on the test machine. This is measured before the first version is called finished.

## What others do

Only ideas have been taken from these, and no code:

- [QPrompt](https://github.com/Cuperino/QPrompt-Teleprompter) (GPL-3.0) is a whole program for studios. It can write and mark the text itself.
- [Textream](https://github.com/f/textream) (MIT, only for macOS) keeps the text near the camera, on top of all programs, and can follow the voice.

## The first version, and later

**First:** the text from a file or another program, the box at the top, the keys, the commands, speed, time left, mirrored, hidden from others with the words above, and the
capture pill's side of it.

**Later:** follow the voice on the computer itself, marks in the text where it stops, a click that chooses where to read from, and a place that you choose by moving the box.
