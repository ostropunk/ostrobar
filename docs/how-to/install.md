# Install it

Any Linux with Hyprland. Three ways:

- **Arch Linux** and those built on it: [the packages](#on-arch-linux), a package for each pill.
- **Fedora, Debian, Ubuntu, openSUSE, Void** and others: [install.sh](#with-installsh), built from the source.
- **NixOS**: [the flake](#on-nixos).

Then `ostrobar setup`: [the set-up](#the-set-up).

## On Arch Linux

A package for the bar (`ostrobar`, with ⚙ in it) and one for each pill
(`ostrobar-clock`), which brings what that pill needs. They aren't published yet: they're built on your computer, from a checkout in
`~/src/ostrobar`.

Once, a repository for them, outside your home as pacman reads it as a user of its own:

```sh
sudo install -d -o "$USER" -g "$USER" /srv/pacman/ostrobar
printf '\n[ostrobar]\nSigLevel = Optional TrustAll\nServer = file:///srv/pacman/ostrobar\n' | sudo tee -a /etc/pacman.conf
```

Then, now and after each change on `main`:

```sh
packaging/arch/local-repo.sh                                  # builds them all
sudo pacman -Syu ostrobar                                     # the bar, with its settings
ostrobar setup                                                # the pills you want, and the rest
```

## With install.sh

```sh
curl -fsSLO https://raw.githubusercontent.com/ostropunk/ostrobar/main/install.sh && bash install.sh
```

It installs what building needs with the system's package manager (pacman, dnf, apt, zypper, xbps), builds the bar and every pill,
copies them to `/usr/local` (`PREFIX=…` for another place) and starts `ostrobar setup`. Both ask for sudo. Rust 1.95 or newer: the
system's, else one of its own in `~/.cache/ostrobar-install`. The font, if it's missing: to `~/.local/share/fonts`. A few minutes.

```sh
bash install.sh               # install, or update to what's on GitHub now
bash install.sh --no-setup    # without the set-up
bash install.sh --uninstall   # take it out; your config stays (`ostrobar setup --undo` first)
```

Run from a checkout, it builds that one. The set-up installs what the pills need through the same package manager. The names are
Arch's: those it doesn't find under them are listed, to install by hand.

## On NixOS

```sh
nix profile install github:ostropunk/ostrobar    # or: bash install.sh
ostrobar setup
```

Or in your configuration, with the flake as an input (`inputs.ostrobar.url = "github:ostropunk/ostrobar";`):

```nix
environment.systemPackages = [ inputs.ostrobar.packages.${pkgs.system}.default ];
```

Every pill comes with it. What the pills need of the system the set-up lists, for your configuration.

## The set-up

It runs in a terminal, also without a desktop, and asks for:

1. the language, [accessibility aids](accessibility.md), the pills on the bar, those kept only for what they give others, and what they give each other
2. the [apps that follow the theme](../reference/theme-apps.md), the theme, cards on hover, and h/j/k/l as arrows
3. your config, shown as it will be changed
4. the packages that the pills and the apps need, what a pill needs of the system (pressing the lock keys), and [a pill's own set-up](#a-pills-own-set-up)
5. `hyprland.lua`: the lines that start the bar at login and give it its keys, any other bar that's in the way, and
   [the keys it has that the bar wants](../reference/keys.md#anywhere-on-the-desktop). Where there's none yet it's made from Hyprland's own example, with your
   keyboard layout (an Apple keyboard's as printed on it), the programs you have and a quiet start.
   When it's run in Hyprland: each screen's resolution and scale
   With a pill that shows the clipboard's history: recording it from login on, kept in memory and not on disk. With an input method
   (fcitx5, IBus): the lines that bring it to every app. With an Apple keyboard: whether its top row is F1–F12 or brightness, sound and music
   first, set with sudo. What the accessibility aids need, and, if you want it, the [capture plugin](#captures-without-the-bar)
6. the line by which each app reads the theme, the wallpaper at login, a lock screen if you have none, and Firefox's colours at once. It points out
   another program that shows the notifications
7. how Hyprland starts: the login screen (SDDM) in the bar's look, installed with sudo, or, without one, Hyprland right after logging in on the
   first console. Another login screen is left alone. Without ⚙ it says where your config is, and offers a text editor if there's none

Enter keeps what's there. Each change is shown before it's made. Run it again whenever you like: it starts from what you have.

```sh
ostrobar setup --dry-run   # asks everything, changes nothing
ostrobar setup --undo      # takes back what a run changed in your files
ostrobar setup --pill calendar     # only that pill's own set-up; with --undo, what it did taken back
ostrobar setup --add weather bar/right      # one more pill, last in that row (⚙ → Pills)
ostrobar setup --add-services weather       # only what it gives without being on the bar
ostrobar setup --remove weather             # off the bar, and its package
ostrobar setup --access    # only the accessibility aids (⚙ → Accessibility)
ostrobar setup --capture   # only the plugin for captures without the bar (⚙ → Captures)
```

`--undo` leaves what's been changed since, the packages, what a pill put into the system (its script's `--remove` takes it out), and [what root put into Firefox](../reference/theme-apps.md#firefox-and-its-kin-at-once). Copies of your files from before each run are in
`~/.local/state/ostrobar/setup`.

## A pill's own set-up

- **The calendar**: khal's config, where your calendars come from (a CalDAV server, Google, or only this computer), and vdirsyncer fetching them every
  15 minutes. The password is tried on the server, then kept in your keyring, never in a file. A vdirsyncer config of yours is left as it is.
- **The map**: whether it opens `geo:` links, and geoclue's leave to tell it where the computer is (with sudo). `--undo` takes both back.
- **The phone**: pairing it through KDE Connect, which one if there are several, and what it lets through.

The other pills are set up in their cards.

## Captures without the bar

`"captures"` in your config leaves the bar or its notifications out of screenshots, recordings and screen sharing. Hyprland paints them
black there. With the plugin [ostrobar-capture](https://github.com/ostropunk/ostrobar-capture) what's under them shows. The set-up builds it for
your Hyprland, in `~/.local/share/ostrobar/capture`, and adds the line that loads it to `hyprland.lua`. The bar builds it again after a
Hyprland update. Take the line out (`--undo`) and it's neither built nor loaded.

## Updating, adding and removing

`pacman -Ss ostrobar` lists the pills there are. After that they're updated with the rest of the system: the bar starts again as the new one when pacman is done, and
says so (`"reload": "restart"`), with what's new. Start the bar with `ostrobar`.

⚙ → Pills adds a pill and takes one off, with its package, in a terminal. By hand: `sudo pacman -Rs ostrobar-clock` after it's off the bar. One that's there
without its package is shown in the ⚠ box. Your settings, in `~/.config/ostrobar`, are never removed.

| | |
|---|---|
| Programs | `/usr/lib/ostrobar`; `ostrobar` is in `/usr/bin` too (install.sh: `/usr/local/…`) |
| Themes, languages, the pills' configs, these pages | `/usr/share/ostrobar` |
| Licences, those of the crates too (`crates.txt`) | `/usr/share/licenses/ostrobar` |
