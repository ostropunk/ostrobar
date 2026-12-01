# Install with only the installer

`install.sh` works on its own: download just that one file and run it, and it fetches the rest of
ostrobar itself. Useful on a fresh Arch install, where git isn't there yet.

## Before: the network, and curl

- **The network** has to be up. On a fresh install, from the text console: NetworkManager
  (`nmcli device wifi connect "<network>" --ask`) or iwd (`iwctl`); a cable usually just works.
  `ping -c1 archlinux.org` tells.
- **curl** downloads the file. Every Arch has it: pacman itself needs it.

## The short way

In a terminal or on the text console, as yourself (not as root):

```sh
curl -fsSL https://ostropunk.github.io/ostrobar/install.sh | bash
```

## The careful way: read it first

Piping a script from the web straight into bash runs it unseen. To look at it before it runs:

```sh
curl -fsSLO https://ostropunk.github.io/ostrobar/install.sh
less install.sh          # what it does is explained at the top
bash install.sh
```

The address is short on purpose (GitHub Pages: only the installer is published there), so it can be
typed on a text console. Any other way of downloading the file works too.

## What it does

1. Says what it's about to do, and stops if it's run as root.
2. **git**: if it's missing, it offers `sudo pacman -Syu --needed git`, which brings the system up
   to date and installs git in one go (Arch installs only from up-to-date package lists).
3. **ostrobar**: clones it into `~/.config/quickshell/ostrobar`, where Quickshell looks for it: a slim
   clone, the core and only the pills you choose (each fetched then); `--full` clones everything,
   `--docs` / `--dev` add the docs / the developer's files ([why](../explanation/architecture.md#a-slim-install)).
   - Already there (an earlier run): it uses that one.
   - The folder is there with something else in it: it stops and says so; nothing is overwritten.
4. **The installer**: the `install.sh` inside that folder takes over, with the same options, and
   goes on as in [getting started](../tutorials/getting-started.md): the system's language, the base
   (Hyprland, Quickshell, Python, an AUR helper), the pills, the theme, the packages, the setups.

Its first few lines are in English: the translations come with the rest. From step 4 on, everything
is in your language.

## Your settings

The installer makes `~/.config/ostrobar/` from the start, with an empty `config.json` (the bar's
defaults). Everything you change goes there, apart from the bar's own files: keep that folder in your
dotfiles (GNU stow, a git repository) to back it up, and an update of the bar never touches it.
[The config](../reference/config.md).

## Options

Anything after `bash` goes on to the installer:

```sh
curl -fsSL https://ostropunk.github.io/ostrobar/install.sh | bash -s -- --dry-run
bash install.sh --dry-run        # (downloaded first)
```

`--dry-run` asks everything and changes nothing, once ostrobar is there: git and the clone come
first, since there's nothing to ask about without them.

From a fork, or another branch:

```sh
OSTROBAR_REPO=https://github.com/you/ostrobar.git OSTROBAR_BRANCH=my-branch bash install.sh
```

## Afterwards

Run the installer again any time from the bar's folder (`~/.config/quickshell/ostrobar/install.sh`):
it asks only about what's still missing or what you want to change. `./install.sh --undo` takes back
what it changed in your files.
