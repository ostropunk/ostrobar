# Turn on the clipboard history

The launcher's Clipboard tab shows what you've copied. It needs cliphist recording it. `./install.sh`
does all of this when the launcher is on your bar (each step asked, the history in RAM by default);
by hand:

1. Install it: `sudo pacman -S cliphist wl-clipboard`.
2. Start its two watchers at login, in `hyprland.lua`:
   ```lua
   hl.exec_cmd("wl-paste --type text --watch cliphist store")
   hl.exec_cmd("wl-paste --type image --watch cliphist store")
   ```
3. Keep it in RAM, not on disk (recommended): cliphist otherwise keeps everything you copy in
   `~/.cache/cliphist/db`, unencrypted and for good. In `~/.config/cliphist/config` (your user id
   from `id -u`; `/run/user/<id>` is emptied when you log out):
   ```
   db-path /run/user/1000/cliphist/db
   ```
   An old history on disk can go: `shred -u ~/.cache/cliphist/db`.
4. Log in again (or run the two commands once now).

What a password manager marks as secret (KeePassXC does) is never stored; what still looks like a
password is shown hidden. Pictures' thumbnails are kept in RAM too.
