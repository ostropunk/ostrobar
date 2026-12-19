# Install it

For Arch Linux, or one built on it, with Hyprland. A package for the bar (`ostrobar-rs`, with ⚙ in it) and one for each pill
(`ostrobar-rs-clock`), which brings what that pill needs. They aren't published yet: they're built on your computer, from a checkout in
`~/src/ostrobar-rs`.

Once, a repository for them, outside your home as pacman reads it as a user of its own:

```sh
sudo install -d -o "$USER" -g "$USER" /srv/pacman/ostrobar
printf '\n[ostrobar]\nSigLevel = Optional TrustAll\nServer = file:///srv/pacman/ostrobar\n' | sudo tee -a /etc/pacman.conf
```

Then, now and after each change on `main`:

```sh
packaging/arch/local-repo.sh                                  # builds them all
sudo pacman -Syu ostrobar-rs ostrobar-rs-{clock,workspaces}   # the bar, and the pills you want
```

`pacman -Ss ostrobar-rs` lists the pills there are. After that they're updated with the rest of the system. Start the bar with `ostrobar-rs`.

A pill's package is removed with `sudo pacman -Rs ostrobar-rs-clock`. Take it off the bar first (⚙ → Pills, or your config): one that's there
without its package is shown in the ⚠ box. Your settings, in `~/.config/ostrobar`, are never removed.

| | |
|---|---|
| Programs | `/usr/lib/ostrobar-rs`; `ostrobar-rs` is in `/usr/bin` too |
| Themes, languages, the pills' configs, these pages | `/usr/share/ostrobar-rs` |
| Licences, those of the crates too (`crates.txt`) | `/usr/share/licenses/ostrobar-rs` |
