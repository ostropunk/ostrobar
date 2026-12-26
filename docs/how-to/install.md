# Install ostrobar

You need Linux with [Hyprland](https://hypr.land) 0.55 or newer, and GTK 4.18 or newer.

| System | Does it work? |
|---|---|
| Arch Linux | Yes |
| Debian 13 | Yes, with Hyprland from [backports](https://backports.debian.org), Debian's collection of newer programs |
| Fedora 44 | Yes, but you may have to get Hyprland from outside Fedora's own collection |
| NixOS | Yes, if your version of NixOS has Hyprland 0.55 |
| openSUSE Tumbleweed, Void | It should, but nobody has tried it yet. On Void, some things that need `systemd` don't work, such as the brightness |
| Ubuntu 26.04 | Only with a newer Hyprland than the one it comes with |
| Ubuntu 24.04, Linux Mint 22 | No, they are too old |

There are three ways to install. If you are unsure, use the first.

| Your system | Use |
|---|---|
| Fedora, Debian, Ubuntu, openSUSE, Void, Arch Linux | [The install script](#the-install-script) |
| Arch Linux, if you want pacman to look after the bar | [Arch packages](#arch-packages) |
| NixOS | [NixOS](#nixos) |

## The install script

1. Open a terminal and run:

   ```sh
   curl -fsSLO https://raw.githubusercontent.com/ostropunk/ostrobar/main/install.sh && bash install.sh
   ```

2. Enter your password when it asks. It needs it to install the bar and the libraries that are missing.
3. Answer the questions in [the set-up](#the-set-up), which starts by itself.

**To update**, run `bash install.sh` again.

The script downloads the bar ready to use. If you would rather build it on your own computer, run `bash install.sh --build`. That takes
a few minutes. The script also does this by itself if there is no ready-built bar for your computer, such as one with an ARM processor.

If your system has a library that is too old for the bar, the script asks before it updates it. Other programs may use the same library. If you say no, nothing is changed.

## Arch packages

With this method, pacman updates the bar together with the rest of your system. The packages are not published yet, so you build
them yourself.

**The first time**, download the source and create a local package repository:

```sh
git clone https://github.com/ostropunk/ostrobar ~/src/ostrobar
sudo install -d -o "$USER" -g "$USER" /srv/pacman/ostrobar
printf '\n[ostrobar]\nSigLevel = Optional TrustAll\nServer = file:///srv/pacman/ostrobar\n' | sudo tee -a /etc/pacman.conf
```

The last command adds the repository to pacman's settings. Run it only once.

Then build the packages, install the bar and start the set-up:

```sh
cd ~/src/ostrobar
packaging/arch/local-repo.sh
sudo pacman -Syu ostrobar
ostrobar setup
```

Each pill is a package of its own. The set-up installs the ones you choose.

**To update**, fetch the new source, build the packages again and update your system:

```sh
cd ~/src/ostrobar
git pull
packaging/arch/local-repo.sh
sudo pacman -Syu
```

The bar restarts by itself when pacman is done, and a notification tells you what is new.

## NixOS

```sh
nix profile install github:ostropunk/ostrobar
ostrobar setup
```

If you would rather have it in your system configuration, add the flake as an input:

```nix
inputs.ostrobar.url = "github:ostropunk/ostrobar";
```

and the package to your system:

```nix
environment.systemPackages = [ inputs.ostrobar.packages.${pkgs.system}.default ];
```

All pills are included. Some of them need other programs. The set-up lists those, so that you can add them to your configuration.

## The set-up

The set-up asks how you want the bar and then changes your files to match. It runs in the terminal.

- Press Enter to keep what is already there.
- You see each change to your files before it is made, and can say no.
- You can run it again at any time with `ostrobar setup`. It starts from the choices you have now.

It goes through these steps, after asking for your language and any accessibility aids:

1. **Pills:** which ones you want on the bar
2. **Look:** the theme, and which of your other apps should use its colours
3. **Settings:** saves your choices in the bar's settings file
4. **Programs:** installs what your pills need, and helps you set up those that need more, such as the calendar
5. **Hyprland:** starts the bar when you log in, and gives it its keyboard shortcuts
6. **Other apps:** connects the apps you chose to the theme
7. **Login:** starts the bar, and offers a login screen that matches it

To see all the questions without changing anything, run `ostrobar setup --dry-run`.

Changed your mind? `ostrobar setup --undo` takes back what the latest run changed in your files, or an earlier run if you pick one. [More about the set-up](../reference/setup.md).

## Add or remove a pill

Click ⚙ on the bar and choose **Pills**.

## Uninstall

1. If you also want to delete what the bar has saved about you, click ⚙ and choose **Privacy** → **Forget everything**.
2. Take back what the set-up changed in your files. If you have run it several times, repeat this for each run. [What a pill has set up in
   the system](../reference/setup.md#what-undo-leaves) stays, and you have to take that back before you remove the bar.

   ```sh
   ostrobar setup --undo
   ```

3. Remove the bar, in the same way as you installed it:

   | Installed with | Command |
   |---|---|
   | The install script | `bash install.sh --uninstall` |
   | Arch packages | `sudo pacman -Rs $(pacman -Qq \| grep '^ostrobar')` |
   | NixOS | `nix profile remove ostrobar` |

   If you no longer have `install.sh`, download it first, without running it:

   ```sh
   curl -fsSLO https://raw.githubusercontent.com/ostropunk/ostrobar/main/install.sh
   ```

4. Your settings are still there. If you don't want them any more, delete `~/.config/ostrobar`, `~/.local/state/ostrobar`, `~/.local/share/ostrobar` and `~/.cache/ostrobar`.

Your calendars, and the passwords in your keyring, stay until you remove them. [Where they are](../reference/privacy.md).
