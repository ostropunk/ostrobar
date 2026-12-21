# updates

How many package updates wait, from the repositories and the AUR. It's on the bar only when there are some, or with ⚠ when a check failed.

Its card lists them. **↻** checks now. **Update** opens a terminal that runs the update, and checks again when it's done: the bar itself installs nothing.

It checks a minute after it starts and then every `checkEvery` hours. A check that fails is tried once more before ⚠ is shown. A notification names the new ones.

- The repositories are checked with `checkupdates` (`pacman-contrib`), which has a package database of its own: yours isn't touched.
- The AUR is checked with `yay`, `paru` or `pikaur`, if one is installed. The same one runs the update (`-Syu`), else `sudo pacman -Syu` does.
- The terminal's window has the class `ostrobar-updates`, for window rules, in a terminal that can be given one.

Settings: [UpdatesConfig.json](UpdatesConfig.json). Commands: [commands.md](../../docs/reference/commands.md).
