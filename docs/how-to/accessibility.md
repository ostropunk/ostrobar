# Accessibility

ostrobar can set up these aids for you, both in the bar and in the rest of the desktop:

- [a screen reader](#screen-reader)
- [zoom](#zoom)
- [a magnifying glass](#magnifying-glass) around the cursor
- large text
- high contrast
- less motion
- a large cursor
- an on-screen keyboard

## Turn them on

Click ⚙ and choose **Accessibility**.

**Large text**, **high contrast** and **less motion** have a switch each. They change the bar and many other apps right away. When you turn one
off, you get back the size, theme or setting you had before.

The other aids need a set-up that runs in a terminal. Press **Choose and set up…**, or run this yourself:

```sh
ostrobar setup --accessibility
```

Choose the aids you want. You see each change before it is made. Most of them start working the next time you log in.

The set-up can turn on the three with a switch too. For less motion, it also turns off Hyprland's animations, which the switch doesn't.

To take the changes back, run `ostrobar setup --undo`. Unticking an aid later doesn't remove what was already set up.

## Screen reader

The set-up starts Orca when you log in. **Super+Alt+S** turns it off and on.

When you move along the bar with the keyboard, cards don't open by themselves. Press Enter to open one.

- **Terminal:** Orca can read GNOME Terminal and Xfce Terminal, so the set-up installs one that it can read. It can't read kitty, foot,
  Alacritty or GNOME Console.
- **Browser:** the set-up offers Firefox, and turns on accessibility in Chromium.
- **Logging in:** a screen reader can't read the graphical login screen, SDDM. You log in on the text console instead, which can also speak
  (`espeakup`). Hyprland starts right after. If you already use SDDM, the set-up tells you how to turn it off.

## Zoom

| Key | What it does |
|---|---|
| Super+Alt+8 | Turns zoom on and off |
| Super+Alt+= or Super+Alt++ | Zooms in |
| Super+Alt+- | Zooms out |

If you already use one of the shortcuts for something else, yours is kept and the set-up tells you.

## Magnifying glass

Zoom enlarges the whole screen. The magnifying glass is a round area around the cursor, and the rest of the screen stays as it is.

It is a small plugin for Hyprland, [ostrobar-cursor-lens](https://github.com/ostropunk/ostrobar-cursor-lens), which also works without the
bar. Click ⚙, choose **Accessibility** and press **Install the magnifying glass…**, or run this yourself:

```sh
ostrobar setup --lens
```

It is built on your computer, and the bar builds it again after a Hyprland update. You need git, make, gcc and pkg-config, which the set-up
can install.

After that, the same page has a switch for it, and settings for how much it enlarges, its size and the colour of its border. It isn't seen in
screenshots, recordings and screen sharing unless you choose that. While it is on, you choose which screen to record each time. A
recording of an area shows it anyway, and so does a recording that you started before you turned it on. The recorder then reads the picture
straight from the graphics card.

To use it with the keyboard, go to ⚙ → **Keyboard shortcuts**. Choose keys for **Magnifying glass on or off**, **enlarge more** and **enlarge less**. The [commands](../reference/commands.md) do the same: `ostrobar lens toggle`.

## What the other aids change

| Aid | In the bar | In your other apps |
|---|---|---|
| Large text | 125 % size | 125 % text in GTK apps |
| High contrast | The High contrast theme, light or dark like your current one | GNOME's high contrast |
| Less motion | No animations | No animations in GTK apps, and none in Hyprland if you use the set-up |
| Large cursor | | Size 48 |
| On-screen keyboard | | squeekboard, which appears when you type in a text field |

## Known limits

- The on-screen keyboard can't be used together with fcitx5 or IBus. Only the one that starts first works.
- Visual alerts, sticky keys, slow keys and click assist aren't available. Hyprland has no support for them.
