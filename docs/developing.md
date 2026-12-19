# Developing ostrobar

The rules, where things are, and how to test. Why: [decisions](explanation/decisions.md). What the bar
and the pills say to each other: [the protocol](reference/protocol.md).

## The rules

**The bar and the pills**

- **A pill stands alone.** It needs only the protocol and the shared themes and languages, never
  another pill's crate, files or state. Pills use each other only through Share, by type or question,
  never by name, and work without each other.
- **Our pills use nothing others can't.** What one of them needs goes into the protocol, for everyone.
- **The bar never waits for a pill, and never trusts one.** Hover, keys, Esc and closing are the bar's
  own. Every view is checked before it's drawn; a bad one is dropped, logged, and the last good one stays.
- **Only the bar's own crate knows GTK**: not the protocol, not the pills.
- **The API's version goes up only for what an older side can't live with.** A new message, element or
  field doesn't count: the side that doesn't know it passes it by. So nothing new may be needed for the
  rest to make sense.
- **A list keeps still while its card is open** (the kit's `steady`): each stays where it is, what's gone stays greyed and says so, what's new
  comes last (`announce` it, if the user would want to be told). The next time the card opens it's sorted, without those. Who hears the card, or goes by where things are, would be lost.
- **Fix it for every pill, and keep it fixed**: in the bar or the protocol, not in the one pill where it
  showed, with a test that fails if it comes back. Text included: fallback fonts, other scripts, the
  user's own font.
- **What the bar needs of the compositor goes through one trait**, an adapter per compositor.

**What's seen and heard**

- **Everything visible comes from the theme**: colours by role where they mean something, by hue where
  things are told apart; icons by name; gaps in steps. A fixed colour only when it belongs to the data
  (a line's, a calendar's).
- **Text and icons are centred on what's seen**, not on the font's line box: letters by a capital's height,
  an icon by its own shape.
- **A state is never told by colour alone**: an icon, a word or a number changes with it.
- **Motion can be turned off**: `reduceMotion` stops every animation.
- **A screen reader can tell what everything is**: an icon alone, a picture, a drawing and anything
  made clickable say what they are (`spoken`), in whole words ("minuter", not "min"). This holds for
  our pills; someone else's is told, never refused.
  How it's worded: what tells it apart comes first ("Line 2, 6 min"), what it does rather than how it looks
  ("Close", not "X"), never what kind of thing it is or its state ("button", "on"): the bar tells those. What's the
  same for every pill (kinds, states, places in a list) belongs in the bar, not in a pill's words.
- **A secret is never shown, spoken, logged or sent back**: only `secretField` takes one.
- **Card or panel is the user's choice**; a view's `style` is only its default.
- **Every text by key, in the user's language**; a text with a number has its plural forms.

**The user's things**

- **The user's `config.json` is theirs**: the defaults are never written into it, and a change to one
  value keeps comments and layout.
- **Nothing runs that isn't needed**: a pill polls only while it's seen. A service (an alarm, new mail)
  always runs.
- **Each outside service's terms are kept**: the app named in every request, its limits, its attribution.
- **Something from elsewhere** goes into `THIRD-PARTY.md` with its licence, and only if that allows
  giving it on. A new crate too.

**The code**

- **Names are words**, not abbreviations.
- **Look for it before you write it**: in the kit, then the standard library, then a well-known crate. The plan says what's reused, and why
  anything is made anew. What a second pill needs moves to the kit, and the first one uses it from there.
- **A solution of our own to a common problem has its reason in [decisions.md](explanation/decisions.md)**: why the common one didn't do.
- **A function does one thing.** Clippy warns at 100 lines. The older ones are marked `expect`: shorten them when you change them.
- **Tidying is a commit of its own**, which changes nothing in what the program does.
- **Wait for the event, not for a while**: timers are for what's about time.
- **No `unwrap` or `panic` outside tests**, and no `unsafe` (the workspace's lints).
- **The docs move with the code**, each kind in its place ([Diátaxis](https://diataxis.fr)). Specs
  (memory, packages, versions) stay out of the how and why.

## Files

- `crates/protocol/`: the messages, elements and their rules. `message` (both ways), `view` (tab, peek,
  full), `node` (elements and containers), `drawing`, `look` (colours and steps), `check` (what's refused
  and what's reported), `line` (reading with a limit), `simple` (the form of the QML bar's `pill.py`)
- `crates/core/`: what the bar works out before anything is drawn, without a toolkit. `setup` reads it all
  from `folders`; `config` (the user's over the defaults, and what's wrong with it), `layout` (a screen's bars and
  boxes), `theme` (colours, icons, sizes), `own_theme` (one that's being made in ⚙, and its file), `language` (words by key), `text` (JSON with comments), `keys` (which key does what, and what's in the way), `keymap` (the same in words, for ⚙).
  `cargo run -p ostrobar-core --example setup -- DP-1` shows what it makes of your files, and writes nothing
  `pills` (which run, as which instances, and where their programs are), `place` (where boxes go), `card`
  (where cards and panels go), `clock` (times of day), `dates`, `keys`
  (the user's keys), `steps` (where an arrow goes in a card), `share` (what pills
  hand each other), `give` (what gives way on a short bar),
  `edit` (the user's config changed as text), `catalogue` (every pill there is to choose from, installed or not), `rows` (the bar's rows with other pills in them), `manage` (what a managing pill may ask for and change), `about` (a pill's settings with their help, from the comments in its `<Name>Config.json`), `location` (where the bar is), `keyring` (what's kept there), `side` (text on a
  side bar), `spoken` (what's said for a tab) and `steady` (pauses between
  restarts, and how much a pill may say) are for the bar itself
- `crates/bar/`: the bar, `ostrobar-rs`, the only crate that knows GTK. `app` (puts it together), `hub` (the pills'
  programs), `scope` (their limits), `window` (a layer window per screen and edge), `rail` (the boxes in it, what's open and the
  pointer), `tab`, `nodes` (what a tab shows), `nav` (the keyboard), `modes` (another bar while something's going on), `sheet` (an open card or panel), `apps` (the apps' own icons), `elements` (what's in one, changed in
  place), `choices` (a long list or tiles, of which only what's seen is made), `canvas` (drawings), `pane` (small containers), `listening` (a button that takes a key), `own` (the bar's own cards), `centred` (text in the middle of what's seen), `style` (the theme as CSS), `watch` (files that change), `commands` (from outside), `ask` (where something from outside
  goes), `idle` (whether the user is away), `indicator` (a level on the screen where the bar can't be seen), `large` (a few characters over the whole screen), `captures` (what screenshots leave out), `popups` (pills' small views that come by
  themselves), `log`
- `crates/setup/`: the set-up, `ostrobar-setup` (`ostrobar-rs setup`), without a toolkit. `run` (the steps, and taking a run back), `ask` (questions in the
  terminal), `changes` (what's changed in the user's files, with copies), `diff`, `packages` (pacman, an AUR helper), `hyprland` (the lines in `hyprland.lua`, and its keys that the bar wants), `example` (Hyprland's own config, where there's none), `session` (the clipboard's history, an input method, another program for the notifications), `system` (what a pill needs of the system), `login` (the login screen, Hyprland on the first console), `keyboard` (the system's layout), `mac` (an Apple keyboard), `screens` (each one's resolution and scale), `access` (accessibility aids), `captures` (the capture plugin), `editor` (a config changed by hand),
  `bars` (other bars, where this one goes), `apps` (those that follow the theme: which, their packages and lines), `wide` (how wide a text is)
- `crates/compositor/`: what the bar and its pills ask of the compositor, the same for each: screens, workspaces, windows,
  its mode, keyboards, commands, and each change (`Watch` follows them on a thread of its own). An adapter for each
  compositor; `hyprland` now, and `binds` (its shortcuts). `picture`: still pictures of windows, by Wayland's own protocols. `cargo run -p ostrobar-compositor --example state` shows what it says
- `crates/bus/`: the system's services over D-Bus (NetworkManager, BlueZ, UPower), for pills: `Watch` gives what they say of themselves, and each change; `get` asks once; `call` and `set` have them do something
- `crates/pill/`: for pills in Rust: the connection to the bar (and waiting for a time, or another thread, meanwhile), the main loop
  (`program`), reading settings (`settings`), sending only what's another now (`sent`), the pill's words,
  how the user says times, dates (`time`) and temperatures (`units`), the events pills send each other (`event`), asking a service
  (`web`), places by their names (`places`), what a pill keeps (`file`), and when the sun's up (core's `sun`); `compositor` is `crates/compositor`
- `python/`: `ostrobar`, the module for pills in Python, in the simple form
- `pills/clock/`: the time, the timer and the alarms. `main` (what happens), `timer` (how it's going), `alarms` (which, and when), `ring`
  (time's up), `backup` (the systemd timers that ring without the bar), `view` (what's shown)
- `pills/weather/`: the weather. `main` (what happens), `service` (the five services, and their answers), `fetch` (what's asked for, and
  when), `forecast` (now, the hours and the days), `symbol` (kinds of weather), `setup` (another
  place or service), `view` (what's shown). `samples/` are made-up answers, and
  what the QML bar's script made of them
- `pills/departures/`: the departures. `main` (what happens), `board` (what a provider gives), `source` (the providers, a file each in
  `source/`), `timetable` (when the board is fetched), `trip` (the planner), `search` (stops by name), `kept` (what's chosen), `view` (what's
  shown). `samples/` as for the weather
- `pills/calendar/`: the calendar. `main` (what happens), `agenda` (what khal lists), `calendars` (their folders and colours), `change` (events added, changed, deleted; vdirsyncer), `share` (what other pills send, the `events` question), `place` (an event's place on the map), `month` (which days it shows), `view`
  (what's shown). `samples/`: what khal says of made-up calendars, and what the QML bar's script made of that
- `pills/lockKey/`: Num Lock or Caps Lock. `main` (what's shown), `keys` (the lights, and pressing the key on the keyboards)
- `pills/windowTitle/`, `pills/submap/`: a file each
- `pills/tray/`: the tray. `host` (the apps' icons, followed on the session's bus), `watcher` (the list they register in, when no other
  program has it), `menu` (an app's menu), `main` (the tabs and cards)
- `pills/notification/`: the notifications. `server` (what the apps send, on the session's bus), `note` (one, and what its text says),
  `list` (all of them, and the kept ones), `popups` (which show and which wait), `streams`, `window` (its app's window: gone to, or an
  answer pasted there), `view`.
- `pills/cava/`: the sound as bars. `main` (when it's shown), `sound` (`cava` itself)
- `pills/music/`: the playing track. `main` (what happens), `mpd` (its queue, playlists and modes), `covers`, `view`
- `pills/musicClient/`: the button to your music client, a file
- `pills/signal/`: the button to Signal, a file
- `pills/launcher/`: the launcher. `main` (what happens), `apps`, `maths` (`qalc`), `web`, `symbols` (rofimoji's files), `clips` (`cliphist`), `view`
- `pills/workspaces/`: the workspaces. `main` (the tabs and cards), `pictures` (the windows' pictures, while a card is open)
- `pills/sound/`: the volume. `main` (what happens), `pipewire` (what there is, and changing it, by PipeWire's own tools), `view` (what's shown)
- `pills/network/`: whether it's online, a file
- `pills/bluetooth/`: the devices, a file
- `pills/system/`: the computer's load. `main` (when it's read), `computer` (`/proc` and the sensors), `processes`, `gpu` (`nvidia-smi`, or the kernel), `view`
- `pills/updates/`: package updates that wait. `main` (when it checks), `check` (by the package manager's tools), `view`
- `pills/capture/`: screenshots and recordings. `main` (what happens), `recorder` (gpu-screen-recorder, as units of systemd's), `shot`, `shared` (another app has the screen), `view`
- `pills/mail/`: a mail client. `main` (what happens), `account` (aerc's file, the keyring), `office` (the server's side, on threads of its own), `imap`, `wire` (TLS), `letters` (drafts, SMTP), `model` (a mail, read), `html` (as text), `contacts`, `outside` (what other pills send; the client without an envelope), `view`
- `pills/phone/`: the phone, through KDE Connect. `main` (what happens), `connect` (what it's asked), `sms`, `share` (what other pills send it), `view`
- `pills/atlas/`: the map. `main` (what happens), `chart` (where it looks, and drawing it), `tiles` (fetched and kept), `services` (places and routes), `locate` (geoclue), `view`
- `pills/battery/`: the battery and the power profile, a file
- `pills/power/`: lock, suspend and the rest, a file
- `pills/brightness/`: the screen's and the keyboard's light. `main` (what happens, and what's shown), `light` (`brightnessctl`)
- `pills/settings/`: ⚙. `main` (what it asks and tells the bar), `pages` (a section each), `keys` (the keyboard shortcuts), `apps` (the apps in the theme), `automations` (a form for each), `share` (a picture as the wallpaper), `desktop` (the wallpaper and the pointer), `dates` (date and time), `own` (the pills' own settings), `parts`
- `pills/<name>/`: a pill each: its program, `<Name>Config.json` and `languages/`. Templates: `example` (Rust) and
  `pythonExample`
- `config.default.json`, `themes/`, `languages/`, `keys/`: what comes with the bar, the same files as the QML bar's
- `capture/`: `plugin.sh`, which fetches, builds and loads the capture plugin (a project of its own)
- `packaging/`: `pills.py` (every pill, as its folder has it, and the catalogue of those that could be installed), `licences.py` (the crates' licence
  texts), `arch/` (the packages: `make.py` writes `PKGBUILD` from `PKGBUILD.in` and the pills' configs; `local-repo.sh`)
- `recordings/`: what pills print, a file each. `trial/` is a box of three: a list, a drawing, and a panel
  with fields
- `docs/`: `how-to/` (for who uses it), `reference/` (facts), `explanation/` (why) and this file

## Building one pill

`cargo build --release -p ostrobar-<name>` builds a pill without the bar. A running bar starts the new program; the bar and the other
pills run on. Pills are built in any order, and the bar builds and runs without them.

- **In this repository**: a Rust pill is a folder in `pills/`, with nothing to register. One in another language needs a line in `exclude` in
  `Cargo.toml`.
- **Anywhere else**: a project that depends on `crates/pill` and `crates/protocol`. Put its program, named `pill`, with its
  `<Name>Config.json` in `~/.config/ostrobar/pills/<name>/`.
- **The bar and a pill can be of different ages**: they only share the protocol, and `"api"` is its version.

## Testing

`cargo run -p ostrobar-bar` runs the bar from here (`ostrobar-rs bar nav` then puts the keyboard on it) (build all first, the pills are programs too: `cargo build`). It
reads your own config; `XDG_CONFIG_HOME` and `XDG_STATE_HOME` give it another home. What it has to say is on stderr.

`bash tests/show.sh SCREEN WORKSPACE [SECONDS]` shows it with test pills on a desktop in use, under the bar that's there: in a
home of its own, taking no room and never the keyboard (`OSTROBAR_GUEST`). It writes what it costs.

`cargo fmt --check`, `cargo clippy --all-targets` and `cargo test` before every commit. None of them
needs a running bar or a network.

- `tests/recordings.rs` plays the recordings as the bar would: no view may have a problem.
- `tests/documented.rs` reads every example in [the protocol's page](reference/protocol.md).
- `tests/vm/bars.sh` runs the bar itself: screens, edges, clicks, files that change, a pill's program from start to
  end, and the text's level. In a test machine with Hyprland only: it stops a bar that runs, and moves the pointer.
- `tests/vm/settings.sh`, there too: ⚙ used with the keyboard and the mouse, and what becomes of the config.
- `tests/vm/forms.sh`, there too: ⚙'s automations, wallpaper, pointer and fonts, with the keyboard.
- `tests/vm/keymap.sh`, there too: ⚙'s keys, changed by pressing them, and the bar's shortcuts in Hyprland.
- `tests/vm/apps.sh`, there too: ⚙'s apps in the theme, with stand-ins, and a picture from another pill as the wallpaper.
- `tests/vm/packages.sh`, there too: the packages built, installed, the bar run from them, and set up by `ostrobar-rs setup` in a terminal (`answers.py` answers it).
- `tests/vm/editor.sh`, there too: ⚙'s theme editor with the keyboard and the pointer, the colour from the screen with a stand-in.
- `tests/vm/timer.sh`, there too: the clock and its timer, ringing with the bar and without it. Sound, notifications and music
  players are stand-ins (`ringing.sh`); the systemd timer is real.
- `tests/vm/alarms.sh`, there too: the alarms, the same way, and those that other pills send.
- `tests/vm/dates.sh`, there too: ⚙'s page for date and time, and the clock following it.
- `tests/vm/weather.sh`, there too: the weather, with stand-ins for the services and the keyring: what's asked for and when, the place,
  the card, and what's said when something's wrong.
- `tests/vm/departures.sh`, there too: the departures, with a stand-in for the provider: what's asked for and when, the board, another stop, a trip, reminders.
- `tests/vm/calendar.sh`, there too: the calendar, with the real khal and made-up calendars: the month, a day, a week, an event, the keys, and khal failing.
- `tests/vm/icons.sh`, there too: the apps' own icons in a tab and a card (look at the picture), and that they're level with the rest.
- `tests/vm/sound.sh`, there too: the volume, the devices and the apps, with outputs nobody hears, and the level on the screen.
- `tests/vm/network.sh`, there too: online or not, with a bus of its own and a stand-in for NetworkManager (`service.py`).
- `tests/vm/bluetooth.sh`, there too: the devices, the same way with a stand-in for BlueZ.
- `tests/vm/system.sh`, there too: the load, with work of its own to see and a stand-in for `nvidia-smi`.
- `tests/vm/updates.sh`, there too: package updates, with stand-ins for `checkupdates`, `yay` and `notify-send`, and a real terminal.
- `tests/vm/capture.sh`, there too: screenshots, recordings, the replay buffer and streaming, with stand-ins for the recorder and the keyring; what captures leave out is looked at for real.
- `tests/vm/mail.sh`, there too: mail, with a real IMAP server (dovecot) on the VM and made-up mail; `smtp.py` takes what's sent.
- `tests/vm/atlas.sh`, there too: the map, with stand-ins for its services and geoclue: the pointer and the keys on it, search, routes, what others send.
- `tests/vm/automations.sh`, there too: what the automations set, hold back from and take back, with a test pill's weather and a stand-in for hyprsunset.
- `tests/vm/modes.sh`, there too: the bar's modes, by windows, a key and a command, and the notifications they keep back.
- `tests/vm/phone.sh`, there too: the phone, with a stand-in for KDE Connect (`connect.py`) and made-up messages.
- `tests/vm/battery.sh`, there too: a laptop's battery and power profiles, the same way with stand-ins for UPower and its profiles.
- `tests/vm/tray.sh`, there too: apps with tray icons (`trayapp.py`, a stand-in), their clicks and their menus.
- `tests/vm/notification.sh`, there too: an app's notifications (`noteapp.py`, a stand-in, also for another server): popups, answers, the
  list, do not disturb, streams.
- `tests/vm/launcher.sh`, there too: the launcher, with stand-ins for the browser and the terminal, and a clipboard history of its own.
- `tests/vm/cava.sh`, there too: the bars, on the bar and beside the player's cards, with the real `cava` and a sound nobody hears.
- `tests/vm/music.sh`, there too: the track, its cards and the commands, with the real MPD, made-up tracks nobody hears, and a stand-in player (`mprisapp.py`).
- `tests/vm/signal.sh`, there too: the button to Signal, with a terminal as Signal, and its notifications left out of the bell's list.
- `tests/vm/musicClient.sh`, there too: the button, with a terminal as the music client, on two screens.
- `tests/vm/services.sh`, there too: pills that run without being on the bar, and their choice in ⚙.
- `tests/vm/power.sh`, there too: each action, with a stand-in for `systemctl`.
- `tests/vm/brightness.sh`, there too: the lights, with a stand-in for `brightnessctl`, and the level under a fullscreen window.
- `tests/vm/held.sh`, there too: when a pinned card keeps the keyboard, and when it gives it up and closes.
- `tests/vm/live.sh`, there too: a pill built, replaced, removed and added while the bar runs, one of them built outside this repository.
- `tests/vm/setup.sh`, there too: changing place and service in the weather's card, with the keyring open, locked and missing, and a pill that
  moves the bar without permission.
- `tests/vm/keyring.sh`, there too: the real GNOME Keyring (`gnome-keyring`), open and locked, and its password window.
- `tests/vm/pills.sh`, there too: the pills' own settings in ⚙, with `sky`, which has one of every kind.
- `tests/vm/config.sh`, there too: the config changed while a card is open, and by the pills.
- `tests/vm/narrow.sh`, there too: what gives way as the screen gets narrower, the second row, scrolling, and a side bar's
  fold-out.
- `tests/vm/seen.sh`, there too: a pill is told when the user is away, and when there's no room for it.
- `tests/vm/share.sh`, there too: commands from outside, and two pills (`giver`, `taker`) that send to and ask each other.
- `tests/vm/keys.sh`, there too: the bar driven by the keyboard alone, and what a screen reader is told at each step.
  `orca.sh` writes out what Orca says (read it), `im.sh` types Japanese through an input method.
- `tests/vm/cards.sh`, there too: cards and panels opened, pinned, used and closed, on every edge and two screens.
- `tests/vm/bad.sh`, there too: a pill that misbehaves (`tests/vm/badPill`), one way at a time, and only it may suffer.
  `bash tests/vm/bad.sh hang flood` for some of them.
- No test asks a real service: stand-ins only.
