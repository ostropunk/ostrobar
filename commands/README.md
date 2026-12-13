# commands

What you run yourself, from the bar's folder, or from anywhere as **`ostrobar`** (the installer links
`commands/ostrobar` as `~/.local/bin/ostrobar`; `ostrobar help` lists it all):

- `ostrobar`: the install helper; `ostrobar --pills-add <pill> --row right` puts a pill on the bar
  (fetched first if your install doesn't hold it). `--bar top|bottom|side-left|side-right` picks an
  edge or a side bar (a side bar's rows: `--row top|middle|bottom`), `--monitor <name>` a monitor's own
  rows, `--mode <name>` a mode's bar; `--places` lists them all
- `ostrobar <target> <function> …`: tell the running bar something (`ostrobar music next`, `ostrobar mode
  set game`, `ostrobar system get`); `ostrobar <target>` lists what it can do, `ostrobar commands`
  everything, and Tab completes them (`ostrobar.bash`). All of them: [docs/reference/commands.md](../docs/reference/commands.md)
- `ostrobar check`, `ostrobar report`, `ostrobar restart`, `ostrobar fetch`: the ones below; `ostrobar log`: the bar's log

The same, by their files:

- `python3 commands/install.py`: the install helper (`./install.sh` starts it for you)
- `python3 commands/check.py`: what your bar needs that isn't installed (`--all`: every pill)
- `python3 commands/keys.py`: your keys file (`keys.json`): what's wrong in it; `vim on` / `off`; `hyprland` (the bar's Hyprland binds: the line in `hyprland.lua`, binds there moved over, asked); `path` ([keys](../docs/reference/keys.md#your-keys-file))
- `python3 commands/report.py`: what a bug report needs, ready to paste
- `commands/restart.sh`: restart the bar
- `python3 commands/fetch.py`: fastfetch with the ostrobar pill as its logo, in your theme's colours,
  rolling until it settles (`--loop`: rolling on until you press a key; `--print`: the still pill, for fastfetch's own config; `--style ascii`:
  characters instead of blocks; `--help`: the rest)
