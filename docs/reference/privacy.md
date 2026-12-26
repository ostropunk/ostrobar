# Privacy

This page lists what ostrobar saves about you, and what it sends to others. It describes what the program does. It isn't legal advice.

**In short:**

- There is no account, no tracking and no crash reporting. Nothing is sent to the people who make ostrobar.
- What the bar remembers is saved on your own computer.
- Pills that get information from the internet, such as the weather, contact only the services listed below.
- Passwords are kept in your keyring, never in a file. If you use Google's calendar, the key that Google gives instead of a password is in a file.

## Delete what the bar remembers

Click ⚙, choose **Privacy** and then **Forget everything**. This deletes your locations, the last forecast, recent destinations, saved mail
addresses, what the launcher has learned, and more. In the tables below, "Forget everything" shows what it covers.

Your settings, timers and alarms stay. If your keyring is locked, the locations in it can't be deleted, and the bar tells you so.

## Your location

Your location and your home address are saved in your keyring. If you don't have a keyring, they are saved as readable text in `config.json`.
If you share that file with others, for example on GitHub, first move them to a keyring under ⚙ → **Privacy**.

- **Which pills know it:** only those that need it: the weather, the map and the calendar. ⚙ → **Privacy** lists them.
- **What they show:** your home is always called "Home", never by its address.
- **Make it less exact:** with `"roundHome": true` in `config.json`, pills get a point near your home instead of the exact place.

Pills are programs. The bar decides what it tells them. But a pill that you have added yourself can do what any other program can do, and the bar can't stop it.

## What is sent to others

As with any website you visit, these services can see your IP address. Their own privacy policies say what they do with what they get.

Most of the bar's requests also say that they come from ostrobar.

| Pill | Sent to | What is sent | When |
|---|---|---|---|
| **Weather** | The service you chose: SMHI, MET Norway, Open-Meteo, Bright Sky or FMI | Your location, within about 10 metres. To MET Norway also your contact, if you gave one | Every half hour while the pill is visible, when you open it, and when you choose a place or a service |
| | Open-Meteo | What you type, and your language | When you search for a place |
| **Departures** | The service you chose: SL, transport.opendata.ch, Entur or Transitous | The stop | While the pill is visible, and when you open it or pick a line |
| | The same | What you type, or the start, end and time of a trip | When you search for a stop or plan a trip, or another pill asks when to leave |
| **Weather** and **Departures** | [A program of your own](providers.md), if you have added and chosen one | The same as above. What the program does with it is up to the program | The same as above |
| **Map** | OpenFreeMap, or the service behind the map layer you chose | Which part of the map you look at | While the map is open, unless that part was fetched in the last week |
| | Photon | What you type, which part of the map you look at, and your language | When you search |
| | Nominatim | The place you clicked, and your language | When you ask what is there |
| | Valhalla or Transitous | The start, end and time of the trip, and your language | When you ask for a route, or another pill asks when to leave |
| **Calendar** | Photon | The event's place as it is written, the bar's location, and your language | When you open an event that has a place |
| | Your calendar server or Google, if you chose one in the set-up | Your login, and the events you add, change or delete | Every 15 minutes, and when you change an event. The program vdirsyncer does this |
| **Mail** | Your mail servers | Your user name and password, your searches, and the mail you send. The connection is encrypted | While the pill is in use and the keyring is open |
| | Where a mail's pictures are stored | That you have opened the mail | Only when you choose to show pictures, once or always for that sender |
| **Capture** | Twitch, YouTube or your own address | The screen and the sound you chose | While you stream |
| **Launcher** | DuckDuckGo, or the search engine you chose | What you typed, through your browser | When you choose to search the web |
| **Phone** | Your phone, over your own network | What you send to it, and questions about its battery and SMS | While the pill is in use. SMS only while the card is open |
| | Google, from your phone | Where the route starts and ends, and how you travel | When you send a route to the phone, and it opens there |
| **Music** | Where the player's album covers are stored | Which cover | When a track plays whose cover is on the internet |
| **Updates** | Your distribution's servers, and the AUR if you use it | A request for the package lists, and the names of your AUR packages | One minute after start, every six hours, and when you press ↻ |
| **Themes** | The National Gallery of Art, for our themes. Otherwise where the theme's picture is stored | Which picture | The first time you use a theme, unless you have your own wallpaper for it |
| | GitHub | Which version of the cursor | The first time the cursor follows the theme |
| **Plugins for Hyprland** | GitHub | A request for the plugin's source | When you install the magnifying glass or the capture plugin, and after a Hyprland update |

When you have been away for five minutes, the pills stop fetching what they show on the screen. You can change the time with `"awayAfterMinutes"`. The check for
updates goes on.

**The map** can ask your system's location service, GeoClue, where the computer is. GeoClue has its own settings for how it finds out. With
`"locate": "bar"` in the map's settings, it isn't asked.

**The microphone** is used while the card of the sound pill is open, to show its level. The sound isn't saved or sent anywhere.

### Addresses of the services

| Service | Address |
|---|---|
| SMHI | opendata-download-metfcst.smhi.se |
| MET Norway | api.met.no |
| Open-Meteo | api.open-meteo.com, geocoding-api.open-meteo.com |
| Bright Sky (data from DWD) | api.brightsky.dev |
| FMI | opendata.fmi.fi |
| SL | transport.integration.sl.se, journeyplanner.integration.sl.se |
| Swiss departures | transport.opendata.ch |
| Entur | api.entur.io |
| Transitous | api.transitous.org |
| OpenFreeMap | tiles.openfreemap.org |
| Other map layers | tile.openstreetmap.org, tile.opentopomap.org, tile-cyclosm.openstreetmap.fr, tile.memomaps.de, tile.openstreetmap.fr |
| Photon | photon.komoot.io |
| Nominatim | nominatim.openstreetmap.org |
| Valhalla | valhalla1.openstreetmap.de |
| National Gallery of Art | api.nga.gov |
| GitHub | codeload.github.com, github.com |

## What is saved on your computer

Unless another place is given, it is in `~/.local/state/ostrobar`. The pills' files are in `pills/` there.

### In files

| What | Where | Kept until |
|---|---|---|
| Your settings | `~/.config/ostrobar`, and a copy of the last version that worked | You delete them |
| Copies of files that the set-up changed | `setup/` | You delete them |
| Which apps and parts of the bar are hidden in captures, for Hyprland | `captures/hyprland.lua` | You change it, or delete the file |
| Which pill you last sent each kind of thing to, but not what you sent | `share-last.json` | Forget everything |
| What the automations did last, and since when the apps they follow have been open | `automations.json` | The automations are done |
| Which [mode](../how-to/bar-modes.md) was on last, and its `onEnd` command | `mode.json` | The mode changes |
| Downloaded wallpapers, the cursor and the plugins | `~/.local/share/ostrobar` | You delete them |
| **Weather:** the last forecast and its place | `pills/weather/` | You change place, or Forget everything |
| **Departures:** your stop, line and walking time | `pills/departures/` | You delete the file |
| **Departures:** reminders | `pills/departures/` | You remove them, or an hour after the departure |
| **Departures:** your last five destinations | `pills/departures/` | Forget everything |
| **Map:** parts of the map you have looked at | `~/.cache/ostrobar/atlas` | Forget everything. Above 50 MB per map layer, the oldest are deleted |
| **Mail:** addresses from your mail, and senders whose pictures you always show | The mail pill's folder | Forget everything. Above 2000 addresses, the least used are deleted |
| **Calendar:** your events | `~/.local/share/calendars`, or the `folder` you chose | You delete them |
| **Calendar:** which events came from other pills, and when they end | `pills/calendar/` | The other pill takes the event back |
| **Calendar:** the key that Google gives instead of a password | `~/.local/share/vdirsyncer/google-token` | You delete the file |
| **Launcher:** how often you start each app, and the last 48 emoji, symbols and kaomoji you picked | `pills/launcher/` | Forget everything |
| **Capture:** where the last screenshot is. The picture itself is yours to keep or delete | `capture/last-screenshot.json` in the pill's folder | The next screenshot, or Forget everything |
| **Clock:** timers and alarms | `pills/clock/`, and systemd's timers | You remove them |
| **Notifications:** the last 100 | `pills/notification/` | Newer ones take their place, or Forget everything |
| **Updates:** the list from the last check | `pills/updates/` | The next check |
| **Settings:** which picture another pill sent as wallpaper, and the one before it | `pills/settings/` | You choose another |
| **Settings:** the size, theme and app settings you had before you turned on an accessibility switch | `pills/settings/` | You turn on the same switch again |

Your clipboard history is saved by another program, cliphist, if you use it. If the set-up turned it on, the history is only in memory. Otherwise, the settings of cliphist decide where it is. The launcher only reads it.

### In your keyring

| What | Saved as | Kept until |
|---|---|---|
| Your location and your home | service `ostrobar-place`, accounts `location` and `home` | Forget everything. `ostrobar location clearHome` removes only your home |
| Your contact for MET Norway | service `ostrobar-weather`, account `contact` | You empty the field, choose another weather service, or Forget everything |
| The address and key you stream to | | You send an empty one in the capture card |
| Your mail password | | You remove it from the keyring |
| Your calendar password, or the client secret for Google's calendar | service `ostrobar-calendar` | You remove it from the keyring |

If you don't have a keyring, the locations and the contact are saved as readable text in `config.json`. The others are never saved
outside the keyring.

### Only in memory

These are never saved to disk, and other users of the computer can't read them.

| What | Kept until |
|---|---|
| Pictures of the windows on a workspace | You close the card |
| Small versions of pictures you have copied, in the launcher | You close the launcher |
| Album covers that the player gets from the internet | The next cover |
| The map's place and route, and where you were found | The bar closes |
| The places of events that the calendar has looked up | The bar closes, or Forget everything |
| Mail you have opened, and one you are writing | The bar closes. If you close the card while you write, the mail is also saved in the Drafts folder of your mail account |
| Your SMS | You close the card |
| An SMS you have started to write | The bar closes |
| Events you send to the phone | The bar closes |
