# Privacy

What the bar keeps about you, where, and what it sends to whom. It says what the program does; it isn't legal advice.

There's no account, no server of ours, no statistics and no crash reports. Those who make the bar receive nothing from it.

## What's kept, on your computer

| What | Where | Until |
|---|---|---|
| Your settings | `~/.config/ostrobar/config.json`, and the last one that worked in the state folder | you delete them |
| Your config and `hyprland.lua` as they were before each run of the set-up | `setup/` in the state folder | you delete them |
| The bar's place and your home | the keyring (service `ostrobar-place`, accounts `location` and `home`), or `config.json` as text when there's no keyring | "Forget everything", or `ostrobar-rs location clearHome` for your home |
| The contact for MET Norway | the keyring (service `ostrobar-weather`, account `contact`), or `config.json` as text when there's no keyring | you empty its field, choose another service, or "Forget everything" |
| Which pill each kind of thing was last sent to (not what was sent) | `share-last.json` in the state folder | "Forget everything" |
| What the automations did last, and since when the apps they name are open | `automations.json` in the state folder | they're done |
| The last forecast, with the place it's for | `pills/weather/` in the state folder | you move, or "Forget everything" |
| The stop, line and walk chosen in the departures' card | `pills/departures/` in the state folder | you delete it |
| Reminders to go | the same place | you remove them, or an hour after the departure |
| Your last five destinations there | the same place | "Forget everything" |
| Pictures of a workspace's windows, while its card is kept open (`"thumbnails"`) | memory only (`$XDG_RUNTIME_DIR/ostrobar-rs/workspaces`, for you alone) | the card closes |
| How often you start each app, and the last 48 characters copied in the launcher | `pills/launcher/` in the state folder | "Forget everything" |
| Small pictures of the pictures you've copied, while the launcher's clipboard is open | memory only (`$XDG_RUNTIME_DIR/ostrobar-rs/launcher`, for you alone) | the card closes |
| What you've copied | by `cliphist`, where its own config says, if you've set it up; the launcher only reads it | you delete it there |
| Covers that a player has on the web, while it plays them | memory only (`$XDG_RUNTIME_DIR/ostrobar-rs/music`, for you alone) | the next cover |
| The package updates that waited at the last check | `pills/updates/` in the state folder | the next check |
| Where the last screenshot is | the pill's folder (`capture/last.json`) | the next screenshot, or Forget everything. The picture itself is yours |
| The address and key you stream to | the keyring only | you send an empty one in the capture's card |
| The parts of the map you've looked at | `~/.cache/ostrobar-rs/atlas` | a layer has over 50 MB: the oldest; "Forget everything" |
| The map's place, its route and where you were found | memory only (its picture in `$XDG_RUNTIME_DIR/ostrobar-rs/atlas`, for you alone) | the bar closes |
| The addresses in your mail, and the senders whose pictures are always shown | files in the mail pill's state folder | ⚙ → Privacy → Forget everything; over 2000 addresses: the least used |
| Mails you've opened, and a draft | memory only (pictures in `$XDG_RUNTIME_DIR/ostrobar-rs/mail`, for you alone) | the bar closes |
| Your mail password | your keyring | you remove it there |
| SMS, and what you've begun to write, while the phone's card is open and the bar runs | memory only | the card closes; what you've begun to write: the bar closes |
| Events sent to the phone | memory only (`$XDG_RUNTIME_DIR/ostrobar-rs/phone`, for you alone) | the bar closes |
| Where a picture is that another pill sent as the wallpaper, and the one before it | `pills/settings/` in the state folder | another takes its place |
| Timers and alarms | `pills/clock/` in the state folder, and your systemd timers | you remove them |

Your home is called "Home" in the bar, and in what one pill gives another: never by its address. (Your calendar's own texts, and what you search for, are shown as they are.)

The state folder is `~/.local/state/ostrobar-rs`. The QML bar keeps its places and the contact in the same spot in the keyring, so what you change or forget here
is changed there too.

**⚙ → Privacy → Forget everything** deletes the places, the contact, what was last sent where, the forecast, your last destinations and what the launcher remembers. Settings and alarms stay. If the keyring
isn't unlocked your places stay in it, and you're told so.

If you keep `config.json` in a public repository: move your places into the keyring first (⚙ → Privacy).

## Who's told where you are

Only the pills that say they need it: ⚙ → Privacy lists them. Now that's the weather, the map and the calendar. A pill is a program, and one you've added yourself can
do what any program can; the bar only decides what it's told.

With `"roundHome": true` they're told the middle of a square, always the same one, instead of your home. So is a pill that gets your home from another pill.

## What's sent

| To | What | When |
|---|---|---|
| The forecast service you chose: SMHI (opendata-download-metfcst.smhi.se), MET Norway (api.met.no), Open-Meteo (api.open-meteo.com), Bright Sky for DWD (api.brightsky.dev) or FMI (opendata.fmi.fi) | The bar's place to four decimals, the name `ostrobar-weather`, and for MET Norway the contact you gave | Every half hour while the weather's on screen, and when you open it |
| Open-Meteo's place search (geocoding-api.open-meteo.com) | The text you typed, your language, and the name `ostrobar-weather` | When you search for a place in the weather's card |
| The forecast service chosen there | The place you picked, as above | When you pick a place or a service |
| The departures' provider you chose: SL (transport.integration.sl.se, journeyplanner.integration.sl.se), transport.opendata.ch, Entur (api.entur.io) or Transitous (api.transitous.org) | The stop's id, and the name `ostrobar-departures` | While the pill is on screen and the board runs low, and when you open it or pick a line |
| The same | The text you typed; a trip's ends and time | When you search for a stop or plan a trip |
| Where the theme's wallpaper is: the National Gallery of Art (api.nga.gov) for ours | The picture's address, and the name `ostrobar-theme` | The first time you wear the theme, unless you have a wallpaper of your own for it |
| GitHub (codeload.github.com) | Which version of the cursor's drawings, and that name | The first time the pointer follows the theme |
| DuckDuckGo, or where the launcher's `search` says | What you typed, from your browser | When you take "Search the web" |
| Your distribution's mirrors, and aur.archlinux.org with an AUR helper | What `checkupdates` and the helper always ask: the package lists, and the names of your AUR packages | A minute after login, every six hours (`checkEvery`) and when you press ↻, while the updates pill is in your config |
| Twitch, YouTube or your own RTMP address | The screen and the sound you chose | While you're live |
| Your mail servers (IMAP, SMTP), from aerc's `accounts.conf` | Your user name and password, what you search for and what you send, over TLS | While the mail pill is in your config and the keyring is open |
| Where a mail's pictures are | That you read the mail, and your address on the internet | You choose Show, or always from that sender |
| The map you look at: tiles.openfreemap.org, or, for the other layers and with `themed` off, tile.openstreetmap.org, tile.opentopomap.org, tile-cyclosm.openstreetmap.fr, tile.memomaps.de or tile.openstreetmap.fr | Which part of it, and the name `ostrobar-atlas` | While a map is open, unless it was fetched in the last week |
| Photon (photon.komoot.io) | The text you typed, where the map is, your language, and that name | When you search on the map |
| Nominatim (nominatim.openstreetmap.org) | The place you pressed, your language, and that name | When you ask what's there |
| Valhalla (valhalla1.openstreetmap.de) or Transitous (api.transitous.org) | A route's two ends, the time, your language, and that name | When you ask for a route, or a pill asks when to leave |
| Your phone, through KDE Connect on your own network | What you send it; it's asked for its battery, and for its SMS while the card is open | While the phone pill is in your config |

The microphone is listened to while the sound's card is open, to show its level. The sound stays on the computer and isn't kept.

Nothing is fetched for the screen while you're away: after 5 minutes without input (`"awayAfter"`, in minutes). The check for package updates goes on.

As with every connection, they see your IP address. What they do with it is in their own privacy policies.
