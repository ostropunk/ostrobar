# elements/scripts

Code the bar and the pills share, run or imported (nothing here is for running by hand; that's
[commands/](../../commands/README.md)):

- `needs.py`: what the bar needs and what's missing; reading the config (the defaults with yours over them)
- `identity.py`: who ostrobar is to outside services (`../identity.json`: a fork puts its own name and page there)
- `web.py`: a request to an outside service (GET, POST, a download), naming the app; nothing else opens an http address (tests/structure_test.py)
- `routes.py`: routes between two points, by car, bike, on foot (Valhalla) or public transport (Transitous), optionally there by a time: the map's routes, the calendar's leave in time
- `places.py`: places by name and what's at a point (Photon, Nominatim; cached a day): the map's search, an event's place
- `language.py`: text in the bar's language, for Python (the installer, the setups)
- `themefile.py`: a theme's file merged over what it inherits, a theme of your own first; a role's colour
- `configtext.py`: changing single values in config.json, keeping its comments and layout
- `ostrobar.py`: the helper for Python pills ([docs/how-to/python-pill.md](../../docs/how-to/python-pill.md))
- `pillset.py`: lists the pill folders that are there for the bar (`pillset/Imports.qml`) and links your own (`~/.config/ostrobar/pills/`) in
- `secretservice.py`: the keyring (secret-tool): `has` (never asks to unlock), `secret`/`get` (gives up after a wait), `store`, `clear`, `unlocked` (is one open now?). Pills don't run `secret-tool` themselves (tests/secretservice_test.py)
- `pickfiles.py`: the file chooser (attachments)
- `restart.sh`: restarts the bar through Hyprland (`commands/restart.sh`, and the bar itself after its files changed: config `"reload"`)
- `barupdate.sh`: the bar's own updates through git: `check` (anything new upstream?) and `pull` (a fast-forward to it, then a restart); `elements/BarUpdates.qml` runs it (config `"checkUpdates"`)
- `whatsnew.py`: what's new for users between two versions of the bar: the changelog's new entries, in full or their headlines (the update notification, the What's new window)
- `barlog.sh`: the bar's start and restart log, `~/.local/state/ostrobar/restarts.log`, while config `"logRestarts"` is on (why it restarted; a bar that ended with no restart: a crash); `devtools/restarts.sh` reads it
- `terminal.sh`: your terminal, or the first one installed
- `capture-plugin.sh`: the capture plugin (ostrobar-capture): built, built again for a new Hyprland, loaded (config `"captures"`)
