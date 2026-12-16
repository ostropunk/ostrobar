# Testing ostrobar changes

Every check that passes or fails, in one command:

```sh
tests/run.sh              # quick: no running bar needed, ~10 s; the pre-commit hook runs it
tests/run.sh vm --update /tmp/old   # in the test VM, with the bar running: reloads, restarts, glyphs, nothing moving
```

The bar reloads by itself when a file changes, so the quickest test is to save and look. These
tools make the looking repeatable: the same screenshots before and after a change, compared pixel
by pixel, with real pointer motion for hover.

```sh
T=~/.config/quickshell/ostrobar/tests
$T/shots.sh /tmp/before          # the standard set: bars, every hover card, the keybind views
# … make the change, let the bar reload …
$T/shots.sh /tmp/after
$T/compare.sh /tmp/before /tmp/after
```

`compare.sh` lists every shot with how many pixels differ and where (a bounding box), and writes
`/tmp/after/diff/<shot>.png`: the after shot with the changed pixels in red. Some things always
differ: the clock, counts, SL's minutes, the music progress, and the window behind a card. Look at
the red overlay to see whether anything else did. Hands off the mouse while `shots.sh` runs
(about a minute).

## The tools

| | |
|---|---|
| `run.sh [quick\|vm\|all] [--update <old-dir>]` | the checks below that pass or fail, grouped by where they can run; one line each, exit code = failures. `vm` refuses on a machine that isn't virtual (`OSTROBAR_TEST_HERE=1` overrides) |
| `shots.sh <dir>` | the bar on every monitor, every card pill with a hover view (hovered with real motion), and the views only a keybind opens (calendar, alarms, launcher, music, SL, mail) |
| `compare.sh <a> <b>` | the two sets compared, with red overlays in `<b>/diff/` |
| `padding.py <bar.png> <pills.json>` | each pill's room left and right of what it shows, from the pixels; flags one off by 2 px or more (exit 1) |
| `../check-pill.py <pill> [--orca]` | a pill with the keyboard and a screen reader: every stop in its card and what's said there, what Tab reaches, Esc back; marks what says nothing or only a sign (`ipc call bar navTo <pill>` goes straight to it). For anyone making a pill: it reports, it doesn't judge |
| `contrast_test.py` | readable text as promised: every theme ≥ 4.5:1 with `"contrast": "readable"`, the High contrast themes without it (`devtools/contrast.py`) |
| `imports_test.py` | every Python script the bar or a pill runs finds what it imports (each one with `--help`, run as the bar runs them) |
| `themesave_test.py` | the theme editor's Save (`elements/scripts/themesave.py`) in a scratch config: a theme of yours that reads as one (every colour, inherits base, name, variant, how it was made), a light one beside it, the same name replaces that variant; refused: no name, one of the bar's own themes, colours missing or not #rrggbb |
| `colournames_test.js` | a colour's everyday name (`elements/ColourNames.js`): colours from the xkcd survey (CC0) named as people named them, every colour a name there is, every name in en.json |
| `thememaker_test.js` | the theme editor's colours (`elements/ThemeMaker.js`) for 75 base colours × 4 harmonies × light and dark: every colour there; text 7:1, softer texts and the accent 4.5:1, the faintest text and every hue 3:1; error, success and warning (and accent, highlight) apart in brightness, for red-green colour blindness |
| `alarm_test.js` | which alarm adding one would make again (`pills/clock/Alarm.qml`'s `sameAlarm`): an event sent to the alarm twice gives the alarm already set |
| `ringer_test.js` | a timer and an alarm ringing together (`pills/clock/Ringer.qml`): one answer (close, ↻, the 60 s timeout) stops or restarts both, not only the last to ring |
| `lockkeys_test.js` | the lock keys' lights read each second (`pills/lockKey/LockKeys.qml`'s `tick`): a keyboard with only one of the two lights keeps that one read; looking for the lights again only while none was found |
| `calendarasks_test.js` | the calendar's answer to Share's "events" question (`pills/calendar/Agenda.qml`): one asked while a run reads other days waits for its own run, not the first one's days; those waiting are read together |
| `calendarsync_test.py` | the calendar's sync before and after a change (`pills/calendar/scripts/calendars.py`): through the vdirsyncer pair that holds `~/.local/share/calendars` (the setup's "calendar", or one of your own), and a failed sync told on stderr |
| `mapstyle_test.py` | the map in the theme's colours: a small style recoloured for a dark and a light theme keeps none of its own colours or pictures, its water leans to the theme's blue and its woods to its green, labels in the theme's text colours with a halo of its background; the style fetched left as it was |
| `departures_when_test.py` | a trip's time reaches each departures provider as the right moment whatever zone the computer is in (`when_in`: 09:00 in Helsinki asks SL for 08:00 Stockholm time); no provider reads `--when` as its own time; SL's departure times (Stockholm's, no zone written) read as Stockholm's |
| `calendarzone_test.py` | a new or changed calendar event is written in this computer's zone: `$TZ`, else `/etc/localtime`'s link, else `/etc/timezone`, UTC when none names one (never another country's) |
| `shareids_test.js` | Share's ids (the sender's name and a hash of its key: the same key, the same id, unreadable), receipts, `state` (undefined is "can't say") and `withdraw` (only the sender's own), `ask` (answers as they come, late ones dropped, kept by the question); a receiver with `view` offered only while its pill is on a bar, its answers always; and that no pill names another pill's receiver, uses hooks, hands its settings to its backend, or reads `Share.state` as yes/no; an extra not turned on (config.json `"extras"`) is neither sent to nor asked; every receiver is declared with a sentence in its pill's `"extras"` and listed in docs/reference/extras.md; each type an automation's `"set"` sends has a pill that takes it and takes it back |
| `automations_conditions_test.js` | the automations' `"forecast"` (now, or within `within` hours, at most 12) and `"event"` conditions; for an event: any event with a time for `true` (never an all-day one), words in the title or a calendar's name (an all-day one counts), the one ending last, not before its start nor at its end |
| `mailcompose_test.js` | Send to → Mail: a parcel as text (`Share.asText`: a place, text, links, an event; nothing for a trip or broken data) and the mail's `mailto:` link (subject and body only, encoded): fixed examples |
| `notifstreams_test.js` | which notification stream takes a notification: the first whose apps and urgency match, a `rest` stream made when none catches all, bad entries left out; the default is one stream at the bell; every pill's `"placeable"` names a setting that is a list of named records; what counts as the same news (folded into one): fixed examples |
| `notifmaps_test.js` | `Notifs.qml`'s maps by notification id (arrival times, streams, senders, what was folded into what) lose the ids that are gone, and keep one newer than any seen (its sender can come first) |
| `datetime_test.js` | `DateTime.qml`'s `clock()` ("3:05", "1:02:05"), `duration()` ("25 min", "1 h 5 min") and `when()` (today's time, the past week's day, this year's "3 Nov", the date): the one way every pill writes them |
| `units_test.js` | `Units.qml`'s `number()` (the language's decimal mark), `percent()` ("50%" or "50 %"), `size()` and `mib()` (the language's units: French "Mo", "Gio") |
| `phonesend_test.py` | the phone's SMS script against a stand-in KDE Connect on a bus of its own: after an answer or a new message it waits until the phone tells of it (that message, not another's), and an error is told (skipped without `dbus-run-session` or `python-jeepney`) |
| `capturestate_test.py` | what `capture.sh` writes for the bar is JSON whatever the folder is called |
| `tidy_test.py` | what used to grow for as long as you're logged in, or for good, keeps to its bounds: old forecasts, the mail helper's addresses and notifications, the sender watcher's list (and it takes its `dbus-monitor` along when it's killed) |
| `phonestatus_test.js` | the phone's status script (`Phone.qml`) against a stand-in busctl, then `parseStatus()`: each property read and named on its own, so one that fails (the name) leaves the others their meaning |
| `atlasplugins_test.js` | the atlas's MapLibre plugins (`AtlasPill.qml` `vectorFor()`): one a style, the newest two kept, older ones destroyed (each theme switch made one more for good) |
| `brightness_test.js` | `Brightness.qml` `fresher()`: a read of the lights started before a set had landed keeps the set value (the slider jumped back); later reads as they come |
| `cardgrab_test.js` | `elements/CardGrab.qml` on stand-in cards: one going away (its pill off the bar) leaves every list, a later `alone()` doesn't reach it, a holder gone hands the grab to the newest beside |
| `clipthumbs_test.js` | the launcher's clipboard thumbnails (`Launcher.qml`'s script, a stand-in cliphist, a scratch folder): the newest pictures' kept, any other file removed, and nothing done in a folder not ending in `/ostrobar/clips` |
| `settingslist_test.js` | ⚙'s field for a pill setting (`PillSetting.qml` `fromText()`): a list of numbers with a typo keeps what was set (it saved `[null, 2]`), as a number field does |
| `services_test.py` | background services: each pill's `"service"` names singletons in its folder and says what it gives; the config reference's table lists exactly those; a pill in `"services"` counts as used (its folder, packages, set-up) and entries keep their settings; only backends register in Share |
| `sharewall_test.js` | Share's Wallpaper receiver (`bar.wallpaper`), its code on stand-ins: one picture → the theme on now's `wallpaper.pictures` entry, several or none not taken (and why), state and withdraw (what it replaced back, a picture set since left alone), offered only while the wallpaper follows the theme |
| `keys_test.py` | the keys file (`elements/scripts/keys.py`, `keys/*.json`): presets agree (vim = arrows + h j k l), every action has its key in `elements/BarNav.qml`, sync makes / completes / leaves alone, vim on / off, check's problems (twice, unknown key or action, Hyprland bind, unreadable) |
| `share_test.js` | places made and read by `elements/Share.qml` (geo: URIs and the map links phones share; nothing made up from an address or a short link), and every pill's `Share.accept` names only listed types |
| `rowarea_test.py` | a list with gaps between its rows (a ListView, Column or CardList with `spacing`) uses `RowArea` for its rows, not a MouseArea that fills them: no arrow / hand switching between rows |
| `compositor_test.py` | every window in `Bar.qml` is in `Compositor.stillLayers` (not animated as it resizes: a blink on Hyprland), and every adapter in `elements/compositor/` is loaded |
| `barupdate_test.py` | the bar's own updates (`elements/scripts/barupdate.sh`) on scratch repositories: `check` tells none / current / behind (with the new commits' subjects) / changed / failed; `pull` only fast-forwards, never over changes or commits of the folder's own, and tells a failure in a notification; what's new (`whatsnew.py`): the changelog's new entries (headlines in the check, in full with the docs' links made into file links), nothing going back |
| `structure_test.py` | each folder has one kind of reader: no code outside `commands/`, `devtools/` and `tests/` names a file in them or imports from them (the installer, which the bar runs for you, aside); the XDG folders are read in `paths.py` only, requests made in `web.py` only, shared modules imported, not loaded by their file |
| `web_test.py` | requests to outside services (`elements/scripts/web.py`) against a server on this computer: query, body, headers, the app's name in each; the departures, weather, map and calendar scripts' own requests, run with `python3 -I` |
| `secretservice_test.py` | the keyring through one element (`elements/scripts/secretservice.py`): no `secret-tool` run elsewhere (a locked keyring keeps it waiting for good); against a fake one, `has` never calls lookup, `get` gives up on a hanging one and `unlocked` asks for no secret |
| `notifreply_test.py` | a notification's quick reply by pasting (`notif-helper.py reply`, against stand-ins for wl-paste, wl-copy, hyprctl) puts the clipboard back as it was (a picture as the picture, files as files, a password manager's copy secret again, empty as empty), and gets the reply's text on stdin, never on a command line |
| `autorestart_test.sh` | (where the bar runs: the VM) with config `"reload": "restart"`, changed files start the bar again: a new process, one bar, answering `ipc`; so does a new commit with no file changed (an empty one, taken back with `reset --soft`) |
| `files_test.py` | the bar's own files (defaults, languages, themes, a pill's settings and look) are read with `elements/BarFile.qml`, which reads one caught halfway through a change (git, an editor) again a moment later; and no BarFile has an `onLoadFailed` / `onFileChanged` of its own |
| `layout_test.py` | the layout rules in the code: a pill's tab draws with `Glyph`, nothing is placed beside a box's tabs by hand (`CardHeading`, `CardHeaderRow`), a theme size is compared only with a size |
| `dependencies_test.py` | every program the code runs (notify-send, wl-copy, jq, git, the alarm's sound …) has its package in the pill's `dependencies` or the bar's (`dependencies.json`), so the install helper and `commands/check.py` see it |
| `tabrow_test.sh` | `elements/TabRow.qml` centres every part of a tab across the row (anchored or not, and after the row's height changes), run with `qml6` offscreen |
| `glyphs.sh` | (where the bar runs) text sized by what it draws comes out right: icons, a fallback font's, letters with marks, Japanese, Arabic, an emoji, in the bar's font and in monospace |
| `links.py` | every relative link in the docs leads to a file that's there, and to a heading in it |
| `../devtools/docs.py --check` | the docs' generated parts (each pill's settings and requirements, `docs/reference/requirements.md`) match the files the bar reads; `python3 devtools/docs.py` writes them again |
| `../devtools/catalog.py --check` | `pills/catalog.json` (every pill, for installs that hold only some) matches the pill folders; `python3 devtools/catalog.py` writes it again |
| `configtext_test.py` | `elements/scripts/configtext.py`'s edits of your config (a pill off the bar, one `themeApps` entry) change only that entry: comments, order and spacing stay |
| `configtext_test.js` | the same for `elements/ConfigText.js` (what ⚙ writes: a size, a font, a pill's settings), and its reading: comments, the line of a mistake; `PillFiles.qml` parses a pill's file once per change; run with node |
| `themeapps_test.py` | the apps that follow the theme are the same in every list (`theming/apply.py`, `commands/install.py`, `dependencies.json`, `config.default.json`, the documentation); the browsers with the live autoconfig too |
| `apply_test.py` | `theming/apply.py` on made-up profiles in a scratch home: Firefox and its forks, Zen, Chromium and its kin (off puts their Preferences back exactly), qutebrowser's file |
| `fetch_test.py` | `ostrobar fetch` takes the bar's theme: with no bar running config.json's, a theme of your own from `~/.config/ostrobar/themes` before the bar's, with what it inherits |
| `mailstatus_test.py` | the mail pill's `setup.py --status` asks the keyring whether the password is there (`secret-tool search`), never for it (`lookup`: a locked keyring's prompt); a stand-in secret-tool in a scratch home |
| `install_test.py` | the install helper keeping your config following what's installed (fake programs on PATH, a stand-in pacman): new apps, removed apps, a pill's package gone, `put-in.sh` and LibreWolf |
| `vm_features.sh` | **for the test VM only** (it installs and removes packages, uses sudo): all of the above, then the real thing with the running bar: qutebrowser installed → seen → hooked up; removed → out of `themeApps`; cava's package gone → asked, kept, forgotten; Firefox themed, its autoconfig installed; the setups' `--status`; every pill hot-reloaded (and an update from `OLD=<dir>`). "By hand" below is the rest |
| `sidefold_test.sh` | (where the bar runs) a side bar's pill folds out on hover, its place kept; resting doesn't open its peek, moving onto the fold does (left and right bar); the keyboard folds it out and → opens the peek; the window title folds out; screenshots in /tmp/shots |
| `statefile_test.sh` | (in a Wayland session) what the bar remembers (`elements/StateFile.qml`): a second change made while the bar is busy just after the first is kept, 40 times out of 40; a small config of its own, the bar isn't touched |
| `rowboxes_test.js` | `elements/RowBoxes.qml`: whatever a row changes into, its boxes are as it says and those that stay are kept, run with node |
| `pillsetting_test.sh` | (where the bar runs) changing a pill's setting in ⚙ → Pills keeps ⚙ open, also for a pill beside it on the bar, and the keyboard on what it changed; a number field follows what's set |
| `settingspages_test.sh` | (where the bar runs) every page of ⚙ All settings opens, has a stop for the keyboard and logs no error |
| `notifsopen_test.sh` | (where the bar runs) `notifs toggle` opens and closes the bell's card, `notifs reply` only opens it: open already, it stays |
| `cardgone_test.sh` | (where the bar runs) what waits for a card to close waits for the card itself, however slow the look's animation: a screenshot started from the capture card doesn't show the card; ⚙'s card turns into All settings, and is the card again the next time |
| `sidecard_test.sh` | (where the bar runs) a card beside a side bar is at its own pill: its top at the pill's top in the first section, its bottom at the pill's bottom in the last; a tall one stays on the screen; beside the bar, not over it (left and right bar); screenshots in /tmp/shots |
| `traymenu_test.sh` | (where the bar runs) a tray app's menu in the bar's card: a stand-in tray app (`tray_dummy.py`); with the keyboard its entries (mnemonics gone), a submenu with Back, Esc back out, an entry reaching the app; a left click the app's action, a right click the card (top and right bar); screenshots in /tmp/shots |
| `sideglyph_test.sh` | (where the bar runs) the bar on the left: the clock keeps its time in rows, the calendar its glyph alone until `"sideText": true`, the window title its first letter; screenshots in /tmp/shots |
| `beside_test.sh` | (where the bar runs) a card opened from another card keeps it open: departures open, a trip sent to the map opens it beside; departures closed leaves the map open |
| `sharewallpaper_test.sh` | (where the bar runs) Share's Wallpaper: a picture sent from the capture card's Send to… row with the keyboard becomes the wallpaper of the theme on now (config.json, and what hyprpaper shows); config.json and the wallpaper put back |
| `lastshot_test.sh` | (where the bar runs) the capture card's last screenshot: loaded while its file is there; deleted, the card doesn't ask for it (no "Cannot open") |
| `cardscroll_test.sh` | (where the bar runs) a card taller than the screen scrolls: the capture card's last button (Send to) reached with ↓ is on the screen; ↓ pressed quickly after the navigation starts on a pinned card isn't thrown back to its first button; the sound card (14 apps playing) and the workspaces card (20 windows) end on the screen, their last row too |
| `pythonrows_test.sh` | (where the bar runs, pythonExample on it) a Python pill's new state keeps its card's items: the keyboard stays on the button it pressed and the slider it moved |
| `thumbclose_test.sh` | (where the bar runs) 6 and 20 windows closed at once, as the workspaces card with thumbnails closes and while it's open, don't kill the bar (a picture asked of a closing window ended its Wayland connection) |
| `imfocus_test.sh` | (where the bar runs with an input method, kitty installed) a card opened by a keybind with the pointer over a window stays open; Esc closes it |
| `keyrebind_test.sh` | (where the bar runs with ydotoold, a top or bottom bar) keys.json: made at the bar's start; `bar.right` set to n, a real → no longer moves and n does, put back → moves again; a key in two actions shows the ⚠ until it's put right |
| `hyprbinds_test.sh` | (where the bar runs with ydotoold under Hyprland) the bar's Hyprland binds: keys.json `"hyprland"` made at the start (a launcher bind in hyprland.lua mirrored), the binds file; `ostrobar keys hyprland` with each default: the line added, the bar's media binds moved (commented out), no new config error, one bind per key; a real Super+B puts the keyboard on the bar; `bar.nav` moved to Super+N: the file and Hyprland follow. hyprland.lua, keys.json and the file put back |
| `settingskeys_test.sh` | (where the bar runs with ydotoold) ⚙ → Keyboard shortcuts: keys.json's parts in words, the bar's Hyprland binds not again as `exec_cmd`; + on Right then a real n: in keys.json, and n moves along the bar; Enter on its chip takes it off; + then Esc changes nothing; the only key of the bar's Back stays (its chip says so). keys.json put back |
| `peektype_test.sh` | (where the bar runs with ydotoold, the launcher on it, keyboardVim off) a word starting with h or l typed while the keyboard is on the bar goes into the launcher's search, not to the next pill |
| `imtype_test.sh` | (where the bar runs with fcitx5 and ydotoold) Japanese (mozc: "nihon" → 日本) and Chinese (pinyin: "zhongwen" → 中文) typed into the launcher's search, the pointer on the card and away; an engine not set up is skipped |
| `weathermove_test.sh` | (where the bar runs with the weather pill on it; made-up forecasts, 1.5 s each: `standin`) the bar's place moved while the weather is fetching: the new place's forecast is fetched, not the old one kept under its name |
| `atlasname_test.sh` | (where the bar runs with the atlas pill on it; made-up names, 1.5 s late: `standin`) a place's looked-up name that comes late doesn't rename the place chosen after it |
| `depsearch_test.sh` | (where the bar runs with ydotoold, departures on it; on the made-up board, each search slowed 1.5 s) a stop search typed on while the first is still coming: the first one's results never show, the newer one's do |
| `updatesfail_test.sh` | (where the bar runs, the updates pill on it) a failed check with nothing pending shows the pill; one that went well hides it |
| `depfetch_test.sh` | (where the bar runs with ydotoold, departures on it; on the made-up board) with a fresh board and no reminder, a minute passes without a fetch, and opening the card fetches nothing |
| `depbell_test.sh` | (where the bar runs, departures on it) a reminder by the keyboard: Enter on 🔔 lands on its choice, Enter there sets it and lands back on 🔔, Enter takes it away |
| `mailretry_test.sh` | (where the bar runs with the mail pill and an account: the VM) a mail.py that keeps dying is started 5 times in the first 20 s, then about once a minute or less, not every 4 s; opening the card tries again at once |
| `automationsnow_test.sh` | (where the bar runs: the VM; it changes the config and puts it back) `ipc call automations now` says "no automation now" when no automation's time is now and names the automation when one's is, the season and weather after both |
| `clipempty_test.sh` | (where the bar runs with the launcher and cliphist: the VM; restarts the bar, the history moved aside and put back) the clipboard tab with nothing copied says "Nothing copied yet" and not "Loading…" too, as a screen reader gets it |
| `dndipc_test.sh` | (where the bar runs with the notification pill: the VM) do not disturb by IPC: `notifs dndState` reads it, `notifs setDnd true\|false` sets it whatever it was, `notifs dnd` turns it over; each answers `on` or `off`; put back after |
| `automationtab_test.sh` | (where the bar runs: the VM) ⚙ → Automations keeps Tab's place through an edit: Enter on an automation's "cloudy" chip saves, and Tab goes on to "fog" (each edit made every card anew, Tab started at the top); its config put back |
| `themelook_test.sh` | (where the bar runs with hyprpaper and magick: the VM) ⚙ → Theme's wallpaper and pointer by the keyboard: none of yours says a gradient; yours for this theme is said and shown, Restore default takes it out; an installed cursor theme picked is written and inherited as it is, Restore default brings the coloured one back; its config put back |
| `themeeditor_test.sh` | (where the bar runs with grim, python-pillow and ydotoold: the VM) ⚙ → Theme's editor by the keyboard: the hue moved shows on the bar at once and the apps follow; Cancel brings the colours back; ⚙ closed while editing keeps it as your theme Current; a colour set by hand in a dot's row, and on the colour wheel (shown there when typed, kept on Set); Pick from the screen: ⚙'s panel steps aside, a click picks, the panel and the editor come back (with hyprpicker); a name and Save → a theme file of yours; all put back |
| `cavaremote_test.sh` | (the VM; python-gobject) the cava pill shows only while a player on this computer plays: a stand-in player (`mpris_dummy.py`) named like KDE Connect's mirror of a phone's player keeps it hidden, one named like a local player shows it; cava's `optional` off for the run (a crowded bar gives it way first); config put back |
| `sharequeue_test.sh` | (the VM; dbus-monitor) Share, parcels from outside while "Where should this go?" is still open: A, then B and C → all three asked about, in one notification (B and C replace A's question), none dropped |
| `tray_dummy.py [TITLE]` | a stand-in tray app: one icon with a menu (Open, a line, Options ▸ Notify ✓, _Quit); prints what it's asked (`activate`, `clicked <label>`) |
| `mpris_dummy.py NAME [status]` | a stand-in media player (MPRIS) on the session bus, for tests: it "presses play" a second after it starts; no real player asked |
| `settingsdropdown_test.sh` | (where the bar runs: the VM) ⚙'s drop-downs are lists over the page: Enter opens one on its current choice, the keyboard stays in it, Esc closes it back on the button, a pick is written; a click opens it, a click outside closes it picking nothing (screenshots compared; needs grim and python-pillow); Esc in the fonts' search closes their list, back on the font's row (needs wtype); its config put back |
| `streamready_test.sh` | (where the bar runs, keyring unlocked: the VM) the capture card sees a stream address stored while the bar runs: "Go live" when it opens again (it was checked once, at the start); one kept before is put back |
| `locationrace_test.sh` | (where the bar runs with an unlocked keyring: the VM) the bar's place set many times at once, then once more: that last one is kept, in the bar and in the keyring (one write a key at a time); put back after |
| `turnover_test.sh` | (where the bar runs with the clock, music and capture pills: the VM) IPC calls that turn something over answer the new state, with a `set…` and a `…State`: timer, music, the night light's pause, capture's replay and stream (only off while off: nothing started); put back after |
| `languagestart_test.sh` | (where the bar runs: the VM) a pill's words are there as the bar starts: after a restart, the log names no key the bar couldn't find (`elements/Language.qml` reads the pills' language files when it's made) |
| `still_test.sh` | (where the bar runs, hands off the mouse) nothing in the bar moves while a card is open: hovers every card pill and checks, during the opening animation too, that every pill (its own tabs included) stays put (± 1 px) and that the card opens under its own pill (`ipc call bar pills` gives an open card's `open: {x, width}`). Shows best on a wide screen, where a card would have room to push its row aside |
| `hotreload_test.sh [pill …]` / `--update <old-dir>` | (where the bar runs: the VM) every pill survives a hot reload, the way an update reaches a running bar: a comment added to each pill's QML files in place, then no load error and the pill still on the bar; the files put back. `--update`: the bar started on an older version of its folder (`git archive <rev> \| tar -x -C <old-dir>`, copied to the VM), then the new files written in place, as a merge does (files new in it first: Quickshell doesn't watch a file it never loaded, so one written after the reload began was missed): every pill must still be there. Only `--update` catches a component that's new in the update (the map's `MapPane`, as an inline component, was fine after a restart and gone after a merge). It stops (exit 2) when the bar's IPC sticks at "Not ready to accept queries yet": the bar's state, not the code |
| `glide.py [--click] X Y [X Y …]` | moves the real pointer there in small steps (a temporary uinput mouse); `--click` then left-clicks at the last point; `--drag` presses at the first point and releases at the last |
| `burst.sh <dir> "x,y wxh" <ms> <command…>` | screenshots of one region as fast as grim goes (~22 ms a frame) while the command runs, then `<dir>/sheet.png` with every frame labelled by its time since the command: for timing animations (`… ipc call music toggle`) |
| `presskey.py <code> [times]` | presses a key on a temporary uinput keyboard (`58` = Caps Lock) |
| `accessibility_tree.py [app]` | what a screen reader gets: the bar's accessibility tree, each element's role and name (start the bar with `QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1` when no screen reader runs). A `text:` or `push button:` with nothing after it has no name yet |
| `orca_heard.py -- <command>` | what Orca really says while the command runs (e.g. `ipc call bar navKey …` steps): Orca restarted with its debug output into a pipe, only what it says about the bar kept (never other apps or typed keys: its debug output has passwords), then restarted plain. Don't type while it runs |
| `languagekeys_test.py` | text by key (`Language.t("mail.card.title")`, `tr(…)`): a pill asks only for its own keys and the bar's; the QML and Python engines find the same text (the language's file, the pill's `en.json`, else the key), fill `{name}`, pick plural forms by `count` |
| `language_test.py` | Python and shell text (`elements/scripts/language.py`, install.sh's `T`): a key in the language, else English, else the key; a text that's no key as it is; English on the text console for a language it can't show; `pill.t` and the updates and mail scripts go through it; no pill writes its own words out in its code; no script reads the language files itself |
| `plural_test.py` | the plural rules: the bar's (`Language.qml`) and the Python pills' (`ostrobar.py`) agree for every language, and a plural key gives the right form through `pill.t`; every English text with "{count} <word>s" has its forms, and each language's forms cover what its rule asks for (Polish one/few/many) |
| `node html_test.js` | markup made and read (`elements/Html.js`): escaped, unescaped once, HTML as lines of text, an address in <> kept; no other QML does it by hand |
| `node cardnav_test.js` | the keyboard's way through the card layout elements (`elements/CardNavigation.js`) on made-up cards: reading order, a list's rows, a row's cells, panes, a grid, a scrolling list, landing, "3 of 8" |
| `node clipsecret_test.js` | which clipboard entries the launcher hides as password-like (29 cases) |
| `themeglyphs_test.py` | every theme's icons count as glyphs on a side bar (`Glyph.qml` isGlyph, its ranges read from it): one that doesn't would leave its pill a first letter (⏻ once) |
| `qmljs_test.py` | no JavaScript the bar's QML engine lacks (`String.matchAll`: it runs in node's tests and throws in the bar), no function named like a property's change signal (the file wouldn't load), and no bar `Location` where an unqualified `import QtPositioning` hides it |
| `fstring_test.py` | no f-string with its own quote inside its `{ }` (`f"{tr("x.y")}"`): Python reads it only from 3.12 on |
| `privacy_test.py` | the privacy page tells the truth: every server the code contacts is named in `docs/reference/privacy.md`, a place leaves the bar only through `Location.outward`, which rounds your home (and only it) to one 200 m square with `"roundHome"`; every pill that keeps a history or learns from you says so to ⚙ → Privacy → Forget everything (`Privacy.keeps`), only for itself |
| `secret_fields.py` | every field for a password, PIN or token is in password mode (screen readers then don't say or log what's typed), else lists it |
| `qs ipc … call bar navAudit` | with the keyboard navigation in an open card: what a screen reader hears for each element there, `(silent)` for one with nothing to say. `navKey` answers end in `#n says "…"` too (#n: the stop's place in the card's reading order, the same however it has scrolled; "…" with a list's "3 of 8"): speech checked without listening |
| `lib.sh` | helpers for your own scripts (below) |

`lib.sh`, sourced (`. $T/lib.sh`), gives:

| | |
|---|---|
| `pill <name> [screen] [n]` | where a pill is: `x y` of its middle (`pill weather`) |
| `steady_pill <name> [screen] [n]` | as `pill`, once it has stayed put for a second: after the bar moved or rebuilt (pills give way for a few seconds) |
| `hover <name> [screen]` | glide onto a pill from just below it (above it on a bottom bar), so it opens |
| `ipc …` | `qs -p … ipc call …`, bounded: a bar that doesn't answer in `IPC_LIMIT` seconds (default 20) fails the call with a `FAIL the bar didn't answer` line instead of holding the test |
| `navsays [KEY]`, `navto TEXT [KEY] [TRIES]`, `navon TEXT [KEY] [TRIES]` | the keyboard navigation (`ipc bar navKey`): press KEY (default none) and print what's said there; press KEY (default tab) until a stop's words start with TEXT / are exactly TEXT ("  no stop …" else). Use these, don't copy them into a test |
| `loads`, `wait_reload <n>` | count the reloads so far; wait for the next one after a change |
| `log_lines`, `warnings_since <n>` | the log's warnings since a point (the always-present noise filtered out) |
| `stop_bar`, `start_bar [VAR=value …]` | the two halves of `restart`, for putting a state file back in between |
| `dummy_departures on\|off` | the departures pill on a made-up board (`departures_dummy.py`, provider `dummy`): no real provider is asked. `off` puts the config and the pill's state file back (the bar restarts) |
| `restart [VAR=value …]` | stop Quickshell and start it again, with these set too (`QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1` for `accessibility_tree.py`) (SIGKILL: `qs kill` can crash it, and its crash handler then restarts it as the default config, a second bar) |
| `warp X Y`, `glide …`, `rest`, `pointer` | move the pointer, rest it in the middle of the main screen, where it is |
| `main_screen`, `screen_geom <name>` | the monitor at 0,0; a monitor's `x y w h` |
| `bar_edge <screen>` | where that monitor's bar is: `top` or `bottom` (`hover` and `shots.sh` follow it) |

Positions come from the bar itself: `qs -p ~/.config/quickshell/ostrobar ipc call bar pills`
lists every pill as JSON (monitor, its kind as `type`, what it says as `name` (a tray icon: its app), x, y, size, whether it opens a card). Tests never
depend on where a pill happens to sit.

## Things that fool a test

- **A real service is no test's business.** Providers limit their rates (SL answered "429 Too Many
  Requests" after a day of test runs), and a test that depends on one fails when the service does.
  Tests use stand-ins (`dummy_departures`; `standin` for a pill's script, tests/standin.py); a real
  service is only confirmed by hand, once.
- **A bar just started is still settling** (its first notices at 5 s): a card opened then can be
  closed under the test. Wait until the bar has run ~10 s (`dummy_departures on` does).
- **Warps don't hover.** `hyprctl`'s cursor move tells the bar only about entering and leaving
  it, not about moves inside it. Hover between pills needs `glide.py`; `hover` does that.
- **`sed -i` stops the reload.** It replaces the file, and the reload watcher loses it. Write
  files in place (an editor, `cp` over it, Python). `touch` another QML file to recover.
- **A `.js` library** (`elements/CardNavigation.js`, `.pragma library`) is kept across reloads: a change
  to it needs `restart`, a reload keeps running the old copy.
- **Renaming a singleton's properties** (`Theme.qml`, `Config.qml`, a backend) needs `restart`:
  a hot reload can leave parts of the bar on the old copy ("Unable to assign [undefined]").
  The notification history survives a restart (without the apps' buttons).
- **A new uinput keyboard's first key** is often dropped by GTK windows (the portal's file dialog):
  a lost Esc there is the test, not the bar. `wtype` doesn't reach them at all.
- **Lock keys.** `wtype` can't change Caps or Num Lock (its virtual keyboard has its own state).
  `presskey.py 58 2` can: twice on one device, so you end where you started.
- **A password prompt left open** (the login keyring's after an autologin, a polkit agent's) holds
  the keyboard: the bar's keyboard navigation ends half a second after it starts, and every test
  that uses it fails. `run.sh vm` stops first when one is open: answer it.
- **Screenshots shown scaled down.** Don't read positions off a wide screenshot. Use `pill`, or
  crop and zoom.
- **After a restart**, the window title is empty until a window gets focus.
- **A crowded bar settles.** On a narrow screen, a card closing or a pill's text changing can make
  the give-way steps move a box to the second row and back, or shrink a pill, over a short
  animation. Measure positions once two snapshots in a row agree (`still_test.sh`'s `settle`),
  not after a fixed wait.
- **Ink widths differ by digit.** A pill's text is as wide as what it draws: "11:11" is narrower than
  "10:00" in a monospaced font too. A number that changes by itself uses `Glyph`'s `steadyDigits`.

**Keyboard navigation without key presses**: `ipc bar nav`, then `ipc bar navKey right|down|…`
prints where it is (`calendar card button@1147,105 …`); `type:<text>` types into a field. Space and
Enter *use* what they're on: not on power rows, theme rows or queue rows unless you put it back.

## By hand, in the VM (what a script can't see)

After `tests/vm_features.sh`, with the bar in Swedish for the wording checks (⚙ → Svenska):

1. **Firefox**: dark and light theme, both look right (tabs, address bar, menus, the settings page
   without button-like side items); with the autoconfig, a theme switch shows at once.
2. **Zen** (zen-browser-bin) on a fresh profile with only a light theme seen, the desktop dark:
   Zen's own look, nothing half-coloured.
3. **qutebrowser**: removed, its `config.py` deleted (else the bar's line is still there and it's
   themed again without asking), installed again, Ställ in in the notification → a terminal shows each change;
   then a theme switch recolours an open qutebrowser at once.
4. **The notifications**: a new app → "%1 är installerad" with Ställ in / Hoppa över / Inte nu (Inte
   nu: not again within a day; Hoppa över: `false` in themeApps); a removed app → a quiet "Inte
   installerad: …"; a pill's package gone → "Inte installerat längre: …" with Ta bort / Behåll
   (Ta bort: the pill off the bar, the rest of the config unchanged, a copy kept).
5. **⚙**: the dot while something waits, and the rows "Nya appar" / "Paket borta" with the same
   buttons. A size slider and a font: `config.json` changes in that one entry only (`diff` with the
   copy in `~/.local/state/ostrobar/`).
6. **Python pills**: `"pythonExample"` on the bar: the toggle switches what the bar shows, the
   slider (dragged on a card that's only hovered) moves and stays, a row opens the folder; with
   Super+B the toggle and the slider are reachable (←/→ moves the slider).
7. **The install helper**: `./install.sh --apps` (a list to choose from; only the ones switched on
   are hooked up), a full `./install.sh` (set-up pills say "✓ … is set up", Enter skips; it asks
   "Update your config?", not write; the apps the bar themes by itself are listed).
8. **Swedish**: piller, pillret, pillren wherever a pill is named.
