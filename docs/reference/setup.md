# The set-up

`ostrobar setup` asks how you want the bar, and changes your files to match. [Install ostrobar](../how-to/install.md#the-set-up) describes
the steps. This page has the details.

## Commands

| Command | What it does |
|---|---|
| `ostrobar setup` | Goes through everything |
| `ostrobar setup --dry-run` | Asks everything, but changes nothing |
| `ostrobar setup --undo` | Lists your earlier runs, and takes back what the one you pick changed in your files |
| `ostrobar setup --add weather bar/right` | Adds a pill, last in that row of the bar |
| `ostrobar setup --remove weather` | Takes a pill off the bar and removes its package |
| `ostrobar setup --add-services weather` | Runs a pill without showing it, so that other pills can use its information |
| `ostrobar setup --pill calendar` | Runs only that pill's own set-up. Add `--undo` to take it back |
| `ostrobar setup --accessibility` | Only the accessibility aids |
| `ostrobar setup --capture` | Only the [plugin for screenshots without the bar](#what-others-may-see) |
| `ostrobar setup --lens` | Only the [magnifying glass](../how-to/accessibility.md#magnifying-glass) around the cursor |

## Pills with a set-up of their own

- **Calendar:** asks where your calendars are: on a CalDAV server, at Google, or only on this computer. It then fetches them every
  15 minutes. Your password is tested first, and then kept in your keyring, never in a file. It uses the programs khal and vdirsyncer.
  If you already have settings for vdirsyncer, they are left alone.
- **Map:** asks whether the map should open location links (`geo:`), and whether it may ask the system where the computer is.
- **Phone:** pairs your phone through KDE Connect, and asks what the phone may do.

The other pills are set up in their cards on the bar.

## What it changes in Hyprland

The set-up adds lines to `hyprland.lua`, Hyprland's settings file. If you don't have one, it makes one from Hyprland's own example, with
your keyboard layout and the programs you have.

It always offers to:

- start the bar when you log in
- give the bar its keyboard shortcuts. If Hyprland already uses one of them for something else, it asks who should have it

It also asks about these, when they apply to you:

- another bar that is already started there
- the resolution and scale of each screen, if you run the set-up inside Hyprland
- saving clipboard history, if you chose a pill that shows it. The history is kept in memory, not on disk
- the input method (fcitx5 or IBus), so that it works in every app
- the top row of an Apple keyboard: F1–F12, or brightness, sound and music
- another program that shows notifications, such as mako. Only one program can show them

It also offers the bar's two plugins for Hyprland: the [magnifying glass](../how-to/accessibility.md#magnifying-glass), and the one for
[screenshots without the bar](#what-others-may-see).

## Starting at login

The set-up can install the login screen SDDM, with the bar's look. If you already have another login screen, it is left alone. If the
computer logs you in by itself on the first text console, that is kept, and you are not asked about SDDM. You can also do without a login
screen: Hyprland then starts when you log in on the first text console. If you chose a screen reader, SDDM isn't offered, because a screen
reader can't read it.

## What others may see

You can hide the bar, the notification popups, single pills and apps in screenshots, recordings and screen sharing. You still see them yourself.

1. Run `ostrobar setup --capture`, which installs the [plugin](https://github.com/ostropunk/ostrobar-capture). Without it, hiding a pill hides the whole bar, and hiding the bar can make the
   whole screen black for others. If ⚙ says afterwards that the plugin isn't running, log in again.
2. Click ⚙, choose **Captures**, and choose what to hide. ⚙ suggests what can show private things, such as mail, password managers and windows that ask for a password.
3. Take a screenshot to see what is hidden. Before a meeting, also try the program that you will use there. [Some programs show everything anyway](#what-can-still-be-seen).

You can also write [`captures`](config.md#captures) in `config.json`.

- **A pill:** others see the rest of the bar, with a gap where the pill is. On your own screen, the pill gets a box of its own with a coloured border, so that you
  see what is hidden. Without the plugin, the whole bar is hidden instead. All notification popups are hidden
  too, and so is the pill with the list of notifications. A popup about a new mail shows who wrote it, and the bar can't always know
  which program a popup comes from.
- **An app:** it can be hidden, or shown as a black box. The bar and all notification popups are hidden too, since they can show the app's windows and messages. An app
  that you have hidden can't be captured or shared on its own either.

You can still show the popups, or the bar while an app is hidden: turn off **Hide notification popups** or **Hide the bar**. They are hidden again if you hide
something more in ⚙. A
[group of popups](../../pills/notification/README.md#show-some-notifications-in-another-place) with `"captured": true` is always shown.

### Show only the apps you choose

Instead of hiding one thing at a time, you can choose the only apps that others see. Turn on **Show only the apps I choose** in the capture card or under
⚙ → **Captures**, and then turn on the apps. Others see those apps and your wallpaper. The bar, all notifications and everything else are hidden. That includes a
window that you open later, until you turn it on in the list.

It needs the [plugin](https://github.com/ostropunk/ostrobar-capture), so the switch is only there when the plugin is running. If the plugin stops, ⚠ on the bar says so. What you haven't
chosen is then shown as black boxes.

While this is on, windows open and close without animation. An app that you have hidden in the ordinary way stays hidden, also if it is on the list.

### Share an extra screen

In a meeting, you can share an extra screen instead of your own. It shows the same as your screen, but without what you hide. You never share your own screen by
mistake.

1. Under ⚙ → **Captures**, choose your screen at **Extra screen to share**.
2. When the program for the meeting asks what to share, choose `ostrobar-shared`.

The extra screen only exists inside the computer, so nothing changes on your desk. Choose **None** when you no longer need it.

It needs the newest version of the [plugin](https://github.com/ostropunk/ostrobar-capture). To update the plugin, run `ostrobar setup --capture` and log in again.

The extra screen goes away if the plugin stops or if you unplug your own screen, and the sharing then ends. ⚠ on the bar tells you if the plugin is the reason. A window that you move to the
extra screen can't be seen. It comes back when you choose **None**.

### What can still be seen

**These can give something away:**

- a video in a small window of its own, from a hidden browser
- the edge of an open menu from an app that is hidden or a black box. The black box is a little too small there
- the titles of a group of windows. The group shows all of them, also those of hidden apps
- the window where an app chooses files, which belongs to the desktop and not to the app
- your screen reader's voice, if you record the computer's sound
- notifications from another program than ostrobar, such as mako or dunst
- your phone, if you show its screen on the computer
- a program that shows your pictures or files, such as Apertiph. Hide it as an app if they are private

The bar writes what is hidden to a file that Hyprland loads together with [the shortcuts](keys.md#if-they-dont-work). `ostrobar setup` adds the line for it to your
`hyprland.lua`. Without that line, what is hidden can show for a moment each time Hyprland reads its config. ⚙ says so if the line is missing.

Lists that open from the bar, such as the choices in ⚙, can still be seen.

Without the plugin, Hyprland paints what is hidden black. With it, the picture shows what is behind the bar instead. What is behind a hidden app is only shown with the newest version of the plugin. Otherwise, the app is a black box. The bar builds the plugin again after
each Hyprland update.

The capture card says what is hidden before you start a recording. While something is hidden, you choose the screen in a picker, and you can't record only an
area. **Some programs show everything anyway**, because they read the picture straight from the graphics card. Some programs for remote control do that. So does a
projector that mirrors your screen.

## What undo leaves

`ostrobar setup --undo` takes back only the set-up's own changes. These stay:

- anything you have changed in the files since
- installed packages
- [the colours in Firefox](theme-apps.md#firefox-and-its-kin-at-once), if you let the set-up install them for the whole system
- what a pill has set up in the system. Run the `install.sh` in that pill's folder with `--remove` to take it out. The folder is [with the bar's other files](#where-the-files-are)

The set-up copies your files before each run, to `~/.local/state/ostrobar/setup`.

## Options for the install script

| Command | What it does |
|---|---|
| `bash install.sh` | Installs the bar, or updates it to the newest version on GitHub |
| `bash install.sh --no-setup` | Does the same, without starting the set-up |
| `bash install.sh --build` | Builds the bar on your computer instead of downloading it ready to use |
| `bash install.sh --uninstall` | Removes the bar |
| `PREFIX=/opt/ostrobar bash install.sh` | Installs in another place than `/usr/local`. Use the same `PREFIX` to uninstall |

If you run the script from a downloaded copy of the source, it builds that copy.

It installs the libraries that are missing with your system's package manager: pacman, dnf, apt, zypper or xbps. If you don't have the bar's
font, it is put in `~/.local/share/fonts`. On NixOS, the script installs the bar in your Nix profile instead.

If the script builds the bar, it also installs the build tools. Building needs Rust 1.98 or newer. If your system has an older version, or
none, the script downloads a newer one to `~/.cache/ostrobar-install`, only for this.

The set-up uses Arch's names for the programs that pills need. On other systems, it lists those it can't find, for you to install by hand.

## Where the files are

| What | Where |
|---|---|
| Your settings | `~/.config/ostrobar` |
| What the bar remembers | `~/.local/state/ostrobar` |
| Programs | `/usr/lib/ostrobar`, and `/usr/bin/ostrobar` |
| Themes, languages, the pills' default settings | `/usr/share/ostrobar` |
| Licences | `/usr/share/licenses/ostrobar` |

The install script puts the last three under `/usr/local` instead of `/usr`.
