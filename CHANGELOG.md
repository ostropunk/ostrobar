# Changelog

What changed from one version to the next. The newest is first.

## Unreleased

- Home is called **Home** in the weather's and the map's cards, and where it's sent on, not by its address; the map's card
  leaves out its coordinates too.
- The theme editor's **colour picker** is a square with a strip of hues beside it, as in most drawing programs,
  instead of the round wheel: greyer to the left, darker downwards. The colour's name ("light green") stands beside
  it, in all the bar's languages, and a screen reader says it.
- The bar no longer freezes after ⚙ → Your own theme has been opened a number of times: the colour wheel set
  off a fault in Qt's memory cleaning, which then ran without a pause until the bar was restarted.
- The keyboard in a card: each key press takes about a third of the work, and when Qt's memory cleaning stalls
  the bar (seen in the theme editor) a press takes seconds, not half a minute.
- ⚙ → Theme → Fonts, with the keyboard: Esc in the list's search closes the list, and after Esc or a choice the
  keyboard is back on that font's row (it went to the list of sections).
- A side bar's outermost pills: their card lines up with its pill (⏻'s ended 4 px above it).
- ⚙'s text fields: Esc puts back what was there with the keyboard navigation on too (it kept what was typed),
  after Enter or Esc the arrows move on at once, and a pill's number emptied goes back to the default.
- Sliders are one and the same everywhere, the volume and the music's position too: a small swipe on a touchpad
  moves any of them one step, not many, and the pointer is a hand over the volume as over the others.
- The departures card's trip time (leave at / arrive by) can be set from the keyboard (←/→ on its hours and
  minutes), is read by a screen reader, and follows the 12-hour clock. It could only be scrolled.
- Text fields are the same in the mail, calendar, phone and departures cards: a click anywhere in one gives it
  the keyboard (not only on its line of text), and mail's search says what it's for with the keyboard in it too.
- ⚙ → Pills: changing a setting keeps ⚙ open and the keyboard where it was. It closed itself when the pill
  was in the same row of the bar, and the keyboard went back to the list of sections. A change in your
  config makes only the boxes it's about anew, not the whole row: another open card stays too.
- ⚙: asking for a second set-up while its terminal is open says so (the click did nothing), and choices made
  quickly after each other are all carried out.
- An alarm's label with `<` or `&` in it shows as written in its notifications. A recording into a folder with
  a quote in its name can be stopped from the bar. The mail pill's helper follows `XDG_CONFIG_HOME` for aerc's
  accounts, as the pill does. The on-screen indicator follows a monitor's own `barEdge`. Many paired
  Bluetooth devices: the card scrolls.
- `ostrobar notifs reply` with the bell's card open already: it stays open (it closed). `./install.sh --help`
  and `capture-plugin.sh` show their whole help (it stopped in the middle).
- Less left behind: forecasts for places you've left go after a week, events sent to the phone after an
  hour, the mail helper keeps its 2000 most used addresses, and pictures from mail go after a week without a
  new login too.
- An SMS that can't be sent says so in a notification, and what you wrote is kept in the phone card, in its
  conversation. An answer you've begun stays with its conversation when you look at another.
- Two changes close together to something the bar remembers (alarms, timers, the theme's last variant…)
  are both kept: the second could be undone by the first one being saved.
- An answer or new SMS shows in the phone card once the phone has sent it, not after a fixed 2.5 s.
- The bar is back sooner after a restart. Choosing another sound output no longer shows its volume as
  if it had changed (the on-screen indicator).
- With a slow animation (⚙ → Layout) a screenshot or recording started from the capture card no longer
  has the half-closed card in it: the bar waits for the card, not a fixed time.
- With a keyring that's slow to answer or still locked at start, the weather waits for your place
  rather than fetching Stockholm's first.
- Hyprland's own windows follow the theme: hyprpolkitagent's password box, "not responding", the
  welcome and update windows, open ones too (themeApps `hyprtoolkit`). A
  `~/.config/hypr/hyprtoolkit.conf` of your own is left alone.
- The check for missing fonts (the installer, `commands/check.py`) looks at a theme of your own, and at
  what a theme inherits. ⚙ → Apps calls the cursor by its name in your language.
- Text that came as HTML reads right everywhere: an event's description no longer shows `&lt;` or
  `&#39;` and keeps its paragraphs, a screen reader doesn't say "&amp;" in a notification, and an
  address in angle brackets (`<anna@example.org>`) isn't taken for a tag.
- The mail, calendar and capture setups keep passwords through the bar's one keyring helper: a locked
  keyring nobody unlocks ends the setup with a message after five minutes, not a wait for good.
- Every request to an outside service goes through one place (`elements/scripts/web.py`) and names the
  app; the calendar setup's check of your server didn't.
- Starting the bar asks the keyring for fewer secrets. The capture pill's check for a saved stream
  address no longer fetches the secret (KeePassXC told you each time), and a computer that stays put
  can have your home as the bar's place (⚙ → Privacy → The bar's place, `"location": "home"`): one
  place read at start, not two. Without a battery, ⚙ suggests it.
- The bar's folders come from one place (`Paths`). Screen capture no longer assumes user id 1000 when
  XDG_RUNTIME_DIR isn't set, music finds mpd's playlists under XDG_CONFIG_HOME, and the setup hints
  name where the bar really is. The Python helpers find them the same way (`elements/scripts/paths.py`):
  with no XDG_RUNTIME_DIR, `ostrobar fetch`, the phone pill and the theme's cursor no longer use /tmp.
- Cava's bars and frame rate, the system pill's interval and the map's "locate" are read by their
  backends, as every other pill's are: they hold without the pill (`"services"`) and on every monitor.
- The system, music and cava pills tell their backends they're looked at the one way every pill does
  (`Seen`), not with counts of their own; two counts nobody read are gone (departures, calendar).
- The 12-hour clock reaches the weather card's hours ("6PM 7 8 … 12AM") and the calendar's new-event
  times ("6:00 PM", said that way too).
- Units in your language: the clock's +5 min / +1 h buttons (said as "5 minutes more"), the time to an
  alarm, rain in mm, wind in m/s, the music's "44,1 kHz / 16 bitar", and "degrees Celsius" for a screen reader.
- Settings save again when your config.json is empty (an empty file is the defaults): a change made
  there failed before.
- Counts read right for one and for many in every language: "1 track", "1 hit", "1 picture from the web
  is hidden", "1 saved playlist", and Polish and Romanian forms (3 utwory, 5 utworów) for tracks, hits,
  alarms, playlists, calendars, fonts and packages.
- Numbers read as your language writes them: the decimal mark (2,4 in Swedish, German, French …),
  "50 %" or "50%" (English now writes "50%"), and French sizes in "Mo" and "Gio". Volume, brightness,
  battery, weather, system, Bluetooth, the theme editor, mail sizes and Python pills' meters.
- The map's public-transport legs show their times as your clock setting says (12 or 24 hours) and in
  the bar's language; a departure reminder follows the departures pill's own clock setting.
- Times read the same in every pill: when a mail, a text message or a notification came, a running
  time (music, the timer) and a length (a route) come from one place. The phone's list followed the
  computer's language instead of the bar's; a notification from another year shows the year.
- The T2 Mac image built from a branch pushed under another name (`dev` → `main`) lets the new
  system download ostrobar from the name on GitHub (it asked for `dev`, which isn't there).
- Most themes come with a wallpaper of their own: a public-domain painting (cities among them) from the
  National Gallery of Art, downloaded the first time the theme is used, screen-sized. Your own pictures
  still go first; credits in THIRD-PARTY.md.
- The theme editor's colour wheel shows its colours on an NVIDIA card too: they weren't drawn there
  (only the ring and the sliders showed).
- ⚙'s theme editor has a section of its own, **Your own theme**, under Theme: open as soon as you go
  there, from its top, instead of a button at the end of the Theme page that opened it below the
  fold.
- The keys check (`ostrobar keys check`, the config's problems, ⚙ → Keyboard shortcuts) names a free
  key for an action whose key clashes: its own default first, else Super + a letter for a Hyprland
  bind, a letter for a card, F1–F12 for the bar's navigation.
- ⚙ → Keyboard shortcuts changes your keys: every action of keys.json in words (the bar's Hyprland
  binds, its navigation, each card's), its keys as chips: Enter takes one off, + then a key adds it.
  The bar's own binds no longer show as a bare `exec_cmd` in Hyprland's list. `keys.py set` does the
  same from a shell.
- keys.json stays one action to a line: an action an update or a pill brings is added on a line of
  its own (they were strung on after the last one).
- The bar's Hyprland binds take in the capture keys (Print, Shift+Print, Ctrl+Print, recording, the
  replay buffer, streaming; the capture script runs when the bar doesn't answer) and a bind for each
  mode in config.json (`mode.game`). Binds made through a helper of yours in `hyprland.lua`
  (`cap("shot area", …)`) are read as the bar's command they run, so their keys go into
  `keys.json` and they can be moved over too.
- Keys you can rebind, part 3: the bar's Hyprland binds (Super+B, the launcher, the media and
  brightness keys, Print) are in `keys.json` too, part `"hyprland"`. The bar writes them into a
  file of its own that `hyprland.lua` loads with one line, which the installer and
  `ostrobar keys hyprland` add when you say yes. Binds of the bar's already in `hyprland.lua` keep
  their keys, and can be moved over one by one (asked). A key `hyprland.lua` binds itself is left
  out, so a key never runs two binds. The check says what's still in `hyprland.lua`, what's taken,
  and when the file isn't loaded. The installer no longer edits the example config's media and
  brightness lines (it offers to move them instead). Fixed: ⚙'s Keyboard shortcuts listed
  commented-out binds in `hyprland.lua` as if they were bound.
- Keys you can rebind, part 2: cards' own keys are in `keys.json` too, a part for each pill on the bar
  that has some (mail, calendar, map, launcher: their commands; moving in a list stays the card's), from
  its `<Name>Config.json` `"keys"`; added when a pill goes on the bar, taken out when it comes off. The
  calendar's ? list shows yours. The check adds a card key the bar's navigation takes first.
- Keys you can rebind, part 1: the bar's navigation (Super+B) reads its keys from
  `~/.config/ostrobar/keys.json`, made from a preset the first time (`keys/arrows.json`, or
  `keys/vim.json` with `keyboardVim`); a change holds at once, an update adds only new actions. A key in
  two actions, an unknown key or action, or one Hyprland binds too shows with the config's ⚠ and in
  `ostrobar keys check`; `ostrobar keys vim on|off`. ⚙'s Vim keys and the installer change the file too.
  Cards' own keys come next. `tests/keys_test.py`, `tests/keyrebind_test.sh`.
- Share: **Wallpaper**, a picture sent to the bar (from Snaps' Send To…, the capture card's Send to…)
  becomes the wallpaper of the theme on now, that theme only (config.json `"wallpaper"` `"pictures"`);
  taken back, the one before returns. One picture at a time; offered while the wallpaper follows the
  theme. `tests/sharewall_test.js`, `tests/sharewallpaper_test.sh`.
- Tray: an app's menu opens in a card of the bar's own, in the bar's look, with the arrows, Enter and a
  screen reader (as ⏻'s card): its entries, check marks, a submenu with Back. It opens where the bar's
  cards do, on every bar: on a right or bottom bar the app's own menu never showed. Hovering a tray
  icon opens nothing and doesn't fold it out on a side bar. `tests/traymenu_test.sh` with a stand-in
  tray app (`tests/tray_dummy.py`).
- Side bars: a card opens beside the bar at its own pill. In the top and middle sections its top
  lines up with the pill's top and it grows down; in the bottom section its bottom lines up with
  the pill's bottom and it grows up. A card too tall for that rests against the screen's edge at its
  own size. It used to start at its box's top (or centre on it), often well above the pill. Fixed
  with it: on a side bar the music pill warned "put it last in its box" for nothing.
- Tray: the icons are evenly spaced, also when an app's icon is missing (it took more room on a side
  bar). An app's menu opens beside a side bar, down from its icon (up from it in the bar's last
  section), and stays on the screen at its own size.
- Side bars: the calendar shows the day of the month on a calendar page. Folded out (hovered, or
  the keyboard on it) it shows the full date and your next event ("Mon 14:00 Dentist").
  Theme icon `calendarPage` (an empty page, for the day).
- Side bars: a count (unread mail, notifications, updates, Signal) shows as a small badge on the
  pill's icon, where its number has no room. The lock key's lock is a badge on its keycap.
- Side bars: hovering a pill folds it out sideways over the screen, its text included, laid out as
  on a top bar ("12-13", the window's title); its place on the bar stays as it is. Resting on it no
  longer opens its card: moving onto the folded-out part does, so the pointer can run along the bar
  without opening a card at every pill. With the keyboard (Super+B) the pill you land on folds out,
  and the arrow into the screen (→ on the left bar, ← on the right) opens its peek.
- Side bars show each pill's glyph alone, so a narrow bar reads at a glance; the clock, weather,
  departures and workspaces keep their text (in rows, as before). Each pill has the setting **Text on a
  side bar** (⚙ All settings → Pills, shown while a bar is on a side; config.json
  `{ "<pill>": { "sideText": true } }`). Text too long for the bar shows the glyph instead of
  scrolling; a pill without a glyph shows its name's first letter. Fixed with it: the side bars' limit
  of three rows of words never worked (`\p{L}` in Qt's JavaScript); `tests/qmljs_test.py` now refuses
  `\p{`.
- hyprlock: the date on the lock screen in the bar's language ("lördag 12 december 2026", was
  "Saturday, 12 December 2026"): the bar's long date, its language's own pattern, run in that
  language's locale (`$ob_date`; the locale must be generated, as `sv_SE.UTF-8` in /etc/locale.gen).
  Your own hyprlock.conf: `text = cmd[update:60000] $ob_date` in its date label.
- hyprlock: the keyboard layout under the password field is named in the bar's language ("Svenska", was
  "Swedish"): each layout of Hyprland's main keyboard by its language (iso-codes' translations), with
  what xkb's name adds in brackets ("Engelska (USA)"), as `$ob_layout` (`$LAYOUT[…]`). Your own
  hyprlock.conf: `text = $ob_layout` in its layout label.
- Fixed: while a "Where should this go?" notification was left unanswered, everything sent to the bar
  from outside afterwards was dropped without a word. A new parcel now takes that notification over
  (one notification, the newest asked about). tests/sharequeue_test.sh. Also: `tests/qmljs_test.py`
  refuses two functions of the same name in a QML file ("Duplicate method name" stops it loading).
- The theme editor's colour box: after **Set**, Cancel or Worked out the keyboard stays on the colour's
  square it was opened from, instead of jumping to the top of the page.
- Fixed: the **cava** pill's bars showed (moving to nothing) while YouTube played on your phone: KDE
  Connect mirrors another device's players on this computer, and they counted as playing here. They
  don't now (pills/cava/players.js, tests/cavaplayers_test.js).
- ⚙ All settings: **Contrast** and **Fonts** are on the **Theme** page now, with the colours; the page
  that keeps the sizes, corners, gaps and opacity is called **Layout** (was Look), so its name no longer
  sounds like the theme's. Its motion has a part of its own: **Mode** (animated or reduced) and
  **Duration** (ms), the duration shown only while things move.
- Fixed: with the theme editor's colour wheel open, scrolling ⚙'s page could keep the bar busy for
  good. The wheel worked out all its pixels again whenever Qt repainted it (every frame of a scroll);
  it keeps them now and only works them out again when the lightness or its size changes.
- Tests: every `ipc` call in tests/lib.sh is bounded (`IPC_LIMIT`, 20 s): a bar that stops answering
  fails a test in seconds instead of holding it for minutes. The keyboard-navigation helpers
  (`navsays`, `navto`, `navon`) are shared in tests/lib.sh instead of a copy in each test.
- The theme editor **changes your theme as you go**: the apps in the theme (terminal, GTK, Hyprland…)
  follow a moment after you stop changing it, not only the bar. Nothing to save: closing ⚙ or **Done**
  keeps it as your theme **Current**, and the editor goes on from there next time; **Cancel** puts
  back the theme you had. **Save as a new theme** is still there for a copy by a name.
- The theme editor: **each colour's dot has its name under it; click one to set it by hand** (its
  #rrggbb or from the screen). It stays while you change the base colour, the harmony or the rest
  (ringed), and what follows from it follows (a red set by hand is the error colour too); **Worked out**
  gives it back. Kept in the theme as `made.pins`. The colour square in its row (and the base colour's)
  opens a **colour wheel** (pills/settings/ColourWheel.qml): hue round it, colourfulness outwards (as
  much as the screen can show), the lightness beside it; a #rrggbb typed shows on it; open until Set.
  The editor's #rrggbb fields select their text when you reach them: type to replace it.
- Fixed: **the whole bar could freeze on a Tab** in a card. The keyboard navigation sorted its stops
  with a comparison that isn't quite consistent, and Qt's `.sort()` (C++ `std::sort`) can then run for
  ever. It sorts with a merge sort now (`CardNavigation.sorted`), its walks up through `.parent` are
  capped, and `tests/qmljs_test.py` refuses such a `.sort()`.
- The theme editor's **Set palette** switch, after Robert Henri's set palettes (Ross, The Painter's
  Palette): the theme's other hues (red, orange, … purple, the muted state) are pulled halfway to the
  nearest of the harmony's hues on the painter's circle, so the whole theme keeps to its few hues;
  errors, warnings and successes only a quarter of the way, still told apart by brightness.
- Theme editor, **Pick from the screen**: ⚙'s panel steps aside while you pick (anything under it can be
  picked) and comes back with the colour; picking no longer closes ⚙ and the editor with it. Cards get
  `stepAside` for this (docs/reference/framework.md).
- The theme editor's harmonies: **Maratta's chord** and its mirror, the triad H. G. Maratta suggested
  to Robert Henri's circle (Denman Ross, The Painter's Palette, 1919): hues a fourth, a fifth and a
  sixth apart, counted on Ross's painter's circle of 12 hues (uneven, as a painter's is: red opposite
  green), a triad with a complementary balance.
- The theme editor's harmonies: **One hue**, after Ostwald (Jacobson's Color Harmony Manual): the
  accent, the highlight and the hover all the base colour's hue, a paler tint or a deeper shade of
  it, told apart by lightness alone.
- **Make a theme from one colour**: ⚙ → Theme → Your own theme. Pick a colour (sliders for hue,
  colourfulness and lightness, its #rrggbb, or from the screen with hyprpicker), a harmony
  (complementary, analogous, triadic, split complementary) and dark or light: every other colour is
  worked out (elements/ThemeMaker.js, in OKLCH) and the whole bar shows it while you edit. Text is
  kept readable (7:1, the softer texts and the accent 4.5:1, hues 3:1) and errors, warnings and
  successes differ in brightness, not only in hue, for colour-blind eyes. **Save as a new theme**
  writes it to your themes and switches to it. The settings pill now needs `hyprpicker`.
- Keyboard: a slider's ring goes round its handle, not an empty box round the whole track; the
  outline of a panel of its own (⚙'s All settings) no longer draws a neck from the pill onto its corner:
  the pill and the panel are outlined apart.
- **A theme can have its own wallpaper and pointer, and ⚙ → Theme shows both**: a theme's file may
  name a picture (`"wallpaper": { "url", "licence", "credit" }`, downloaded the first time the theme is
  used and kept as `~/.local/share/ostrobar/wallpapers/<scheme>-<variant>.<ext>`) and a pointer
  (`"cursor"`: its colours, or an installed cursor theme). Yours go first, as before. The Wallpaper
  section is gone: ⚙ → Theme shows, under the themes, the wallpaper in use, where it comes from
  (yours, the theme's, an automation's, a gradient), a field for your own and **Restore default**;
  then the pointer: the theme's coloured one or any installed cursor theme (new config
  `cursorTheme`, used as it is), with Restore default. `cursorColor` / `cursorOutline` default to
  `""` now (the theme's). No theme names a picture yet. `ipc call settings section wallpaper` opens
  Theme.
- **No test asks a real service any more**: the map's place names and the weather run on stand-ins
  (`tests/standin.py`, `standin` in tests/lib.sh) instead of a slowed network; no tc or sudo needed.
- ⚙ → Pills speaks each pill's own language: its name, its settings' names and what they do, the
  values to pick from and More pills' description come from the pill's `languages/` (`pill_name`,
  `description`, `setting.<key>…`; languages/README.md). Every pill, in all 14 languages;
  `devtools/language-check.py` faults a pill missing one. "Opens as" is worded for every card pill.
- **⚙'s drop-downs are real drop-down lists**: the choices open in a list under the button, over
  the page, instead of folding out beside it; a click outside, Esc or scrolling closes it, and the
  keyboard stays in the list while it's open (new `navModal` on a card). Esc in a ⚙ section goes
  back to the section list again (a property named `navBack` hid the function; names_test catches
  that now).
- **Departures: the 🔔 choice no longer closes by itself**: the board's rows were made anew every
  second (the countdown's clock), which closed an open notis/alarm choice and threw the keyboard
  to the card's top. The trip list had the same. A board fetched meanwhile keeps the choice open too.
  New `ipc call departures refresh`. Opened by the keyboard or a screen reader the choice has no
  timeout (Enter picks, Esc closes it); by the mouse it closes after 6 s by the clock (Qt's timers
  can stall and catch up, which closed it after 2 s).
- **Tests no longer ask a real departures provider**: they use a made-up board
  (`tests/departures_dummy.py`, `dummy_departures` in tests/lib.sh); departures.py finds its providers
  by their files.
- **The bell says when another program gets the notifications**: with dunst, mako or swaync
  holding them the bell got nothing and said nothing. Now it turns into a warning sign, its card
  names the program and offers to take the pill off the bar; uninstall the other one and the bell
  takes over by itself. New `--pills-remove`: pills off the bar and out of the background services.
- **⚙ → Apps in the theme asks before setting one up**: switching on an app that isn't set up
  says what the installer will do (which file gets a line; the login screen: sudo), with Set up and
  Cancel; it ran the installer at once before.
- **⚙'s names no longer wrap**: each page's column of names is as wide as its widest name.
- **⚙ → Skärmfångst: "No bar" and "No notifications" are rows, on or off** (the capture card keeps
  them as chips).
- **Automations can turn on a bar mode**: `"mode": "work"` while the automation holds; a mode's
  windows win over it, and one set by hand holds until the next start or end.
- **Automations: an app, and starting one**: an automation can hold while an app's window is open
  (`"app": "steam"`) and start a command when it starts (`"launch"`), closing it again when it ends
  (`"close": true`); ⚙ has rows for both.
- **Pills no longer hide Qt's own `state`**: a Python pill and the network pill each had a property
  of that name, which shadowed Qt's states. tests/names_test.py now catches any of Item's own names.
- **⚙ → Privacy's "Read the privacy page" opens it on a slim install too**: without the docs
  installed it did nothing; now it opens the page on the project's site.
- **⚙: a typo in a list of numbers keeps what was set**, as a number field does (it saved an empty value).
- **A picture deleted from the clipboard history goes from the launcher's thumbnails too**: they
  stayed in memory until you logged out.
- **A pinned card whose pill leaves the bar is let go**: the bar kept it among the open cards, and a
  card going fullscreen later tried to close it.
- **The brightness slider no longer jumps back**: a reading taken just before a change landed put the
  old value back for a moment.
- **Departures rests out of sight**: its every-second clock runs only while the pill is seen or a
  reminder waits.
- **The map no longer grows with each theme switch**: the themed map kept every style's map engine
  while the bar ran; now the newest two.
- **Streaming set up in a terminal shows at once**: the capture card offered setup until the bar
  restarted; it looks again each time it opens.
- **The phone's status when KDE Connect can't give one detail**: a name it couldn't read made
  "reachable" and the battery read the wrong lines.
- **Asking whether mail is set up no longer raises the keyring's unlock prompt**: it checks the
  password is there without reading it.
- **The notification pill no longer grows for as long as the bar runs**: what it kept about each
  notification (arrival time, stream, sender, folding) goes with the notification.
- **No phone paired, no asking every 20 s**: the phone pill, out of sight, looks for one every
  5 minutes.
- **The map names the app as `elements/identity.json` says**: its tiles were asked for under a
  name and page written into the atlas pill, which a fork couldn't change in one place.
- **An alarm days ahead says its date**: one from a calendar event a week off said "tomorrow".
- **The system card's "this bar" memory in MiB**, which it was counted in (it said MB).
- **⚙ → Automations keeps the keyboard's place**: each edit made every automation's card anew, and
  Tab started again at the top of the page.
- **A notification reply by pasting stays out of your clipboard history**: it's copied as sensitive,
  which cliphist leaves out.
- **A text message to your phone no longer shows on a command line**: the phone card passes it to its
  helper on stdin, as a notification's reply already does.
- **"contrast": "readable" reaches a pill's own colours**: a pill theme naming a text role or hue
  (departures' secondary text) kept the theme's raw colour, unreadable on Catppuccin Latte.
- **`ostrobar fetch` shows the theme the bar shows**: one switched in ⚙ (or by `ipc`), and your own
  themes from `~/.config/ostrobar/themes`, which it didn't find.
- **A pill added by the installer goes where the default bar has it**: the installer kept its own
  copy of the default bar, which had drifted (capture, updates, brightness and battery landed elsewhere).
- **`./install.sh --tidy`, `--row`, `--monitor` or `--mode` alone no longer run the whole installer**:
  they say what they go with and change nothing, as `--list` and `--status` already did.
- **One app's theming failing no longer stops the rest**: an error while turning an app's theme off,
  or while reloading it, kept every app after it from its new colours.
- **Departures' minutes in your language**: "5 min", the delay, the walk and a trip's length were
  English words in every language ("5 分" in Japanese now).
- **The calendar's times follow the clock setting**: an event's times, the sunrise and sunset and
  "leave at" show 12-hour times when ⚙ → Date and time (or the calendar's own `dateTime`) says so.
- **Old copies of your config and old place searches are tidied away**: the ten newest copies of
  config.json are kept (they can hold your places), and place-search answers older than a day are
  deleted.
- **Forget everything forgets more**: notifications held by a mode, folded or kept by a pill (and a
  resident one's text in the saved history), mail's learned addresses and pictures even while the
  mail is locked or not running, and the map's tile caches. The keyboard goes straight to its
  "Yes" (and back from "Keep it").
- **IPC calls that turn something over answer, and can be set**: `timer toggle`, `music playPause`,
  `capture replay` / `stream` and `automations pause` say the new state, with `setRunning`,
  `setPlaying`, `setReplay`, `setStream`, `setPause` (true / false) and a `…State` to read it, as
  `notifs dnd` does.
- **Departures, music, launcher and mail sizes grow with the look**: a few were fixed pixels (the
  departure text overlapped its line badge on a bigger look).
- **A Mac's top row can be undone**: the installer keeps a copy of `/etc/modprobe.d/hid_apple.conf`
  before it writes it, and `./install.sh --undo` puts it back (or takes the installer's out).
- **The bar gives way at the right width on a bigger look**: its room was counted with fixed
  margins, right only at 100 %.
- **A test's theme run leaves the login screen alone**: theming/apply.py from a throwaway home no
  longer writes the real login screen's theme.
- **Your place set twice quickly is the one kept**: the keyring writes ran at once, and the one
  that finished last won, not the one set last.
- **⚙ → Bar and Look as forms, one setting a row**: the bar's position, its width (only for a side
  bar), how cards open, what Super+B shows and where it starts, the language, motion and contrast
  are each a row with a drop-down; Vim keys an on / off. The same rule as Automations: only what
  applies is shown.
- **The other ⚙ pages too**: Date and time (the clock, the date, a pattern of your own only when
  "Your own" is chosen, the week's first day, week numbers), Units, Privacy's home and the
  recording count-in are rows with drop-downs; Pills shows a listed value as a drop-down and an
  on / off setting as one switch, as Apps in the theme does.
- **⚙ → Automations shows only what applies, one setting a row**: When is all day, while it's
  light, while it's dark (before or after sunrise / sunset by hh:mm) or clock times; Repeats, the
  interval and the dates each their own row; the theme (the same one or one of the themes) and its
  variant, the night light, wallpaper and do not disturb each a row, with its own on / off.
- **"season" is gone**: every winter is `"repeat": { "every": "year", "between": ["12-01", "02-28"] }`
  now. An automation still asking for a season never holds, and the log says what to write instead.
- **Automations by the temperature**: `"temperature": { "below": 0 }` (°C; `"above"`, or both for
  a range), from the weather pill's answer. ⚙ → Automations: a Temperature row, below / above, each
  a +/− drop-down and its degrees. Light / dark / a theme is a drop-down too now.
- **Automations repeat like calendar events**: `"repeat": { "every": "week", "days": ["mon", "fri"] }`,
  every day, week, month or year, with an interval (2: every other), from and until a date. ⚙ →
  Automations has a Repeats row: a drop-down, the interval, the dates, and a week's days as chips.
- **An automation's start and end picked, not typed**: ⚙ → Automations has drop-downs: All day or
  Part of the day, then Starts and Ends: a time, or sunrise / sunset, before or after by hours and
  minutes. Offsets are written `"sunset-00:30"`, `"sunrise+01:15"` (the shorter `"-30m"` still
  read). Seasons and weather, which take several, stay chips.
- **Rules are now automations**: config.json `"automations"` and `"automationsOn"`, ⚙ All settings →
  Automations, `ipc call automations now | pause`, `ipc call settings section automations`,
  docs/how-to/automations.md. The old names (`"rules"`, `"rulesAuto"`, `"themeRules"`, `"themeAuto"`,
  `ipc call rules …`) aren't read any more: rename the key in your config.json if you have one
  (⚙ shows it as an unknown setting until then).
- **⚙ Rules and Wallpaper buttons by keyboard and screen reader**: a rule's ↑, ↓ and ✕ were signs
  only the pointer reached, and the wallpaper's ✕ was read out as "✕". They are buttons now that Tab
  reaches, and say what they do: "Move rule 2 up", "Remove the picture for dark themes".
- **Sunrise and sunset in your language in ⚙ Rules**: a rule's from / to showed and took only the
  English words. The card shows them in the bar's language ("solnedgång-30m") and takes either;
  config.json keeps "sunrise" / "sunset", so a config reads the same in every language.
- **The lock screen's password field in your language**: hyprlock's field said "Input password..."
  in every language. The bar's theme file now sets `$ob_password` ("Lösenord"), and the hyprlock.conf
  the installer puts in uses it. A hyprlock.conf you have from before: change its `placeholder_text`
  to `$ob_password`. The login screen's words (sddm) and the lock screen's now follow a change of
  language at once, not only the next theme change.
- **Times in the right zone on a computer set to another one**: SL's departures (Stockholm time,
  no zone written) were read as the computer's own time, an hour off in Helsinki; a calendar event
  made where no zone was found was written in Stockholm's. The calendar now follows `$TZ` too, and
  writes UTC when nothing names a zone.
- **A quick reply to Signal keeps what you'd copied**: a copied picture was wiped (it was read back
  as text, found none, and the clipboard was cleared); copied files came back as plain text. Now
  the clipboard comes back in its own type. The reply's text goes to the helper on stdin, not on its
  command line, which anyone on the computer can read.
- **The package lists name what the bar runs**: the bar's own `libnotify`, `wl-clipboard`, `jq`,
  `git` and `xdg-utils`, and the clock's `sound-theme-freedesktop` (without it an alarm rang
  silently). The install helper and `commands/check.py` now see them; tests/dependencies_test.py
  fails on a program run with no package listed.
- **A link in a notification or a mail opens only when it's a web or mail link** (http, https,
  mailto): one with `file:`, a desktop file or an app's own scheme isn't opened (the log says so).
  `Share.openLink(url)` for pills; tests/share_test.js faults a clicked link opened unchecked.
- **"roundHome" reaches the weather and the calendar's place search**: with your home as the bar's
  place, the forecast service and the place search got it exactly; now only to about 200 m, as
  everywhere else. tests/privacy_test.py no longer lets the bar's own place through unrounded.
- **The launcher's empty clipboard tab says one thing**: "Nothing copied yet", not that and
  "Loading…" on top of each other (it waited for the emoji list). A screen reader now hears what an
  empty tab says too.
- **Do not disturb by command, for scripts**: `ipc call notifs setDnd true` / `false` sets it,
  `notifs dndState` reads it; `notifs dnd` still turns it over (for a keybind) and now answers `on`
  or `off`.
- **`ipc call rules now` says "no rule now"** when no rule's time is now, with the season and
  weather after it as before ("no rule now (winter)"); it said only "(winter)".
- **A process in the system card takes the warning colour at 50 % CPU, whatever the scale**: the line was
  measured against a screen size, so with a smaller or larger look it turned at another percentage.
- **Mail gives up on a mail process that keeps dying**: after 40 quick tries (20 s) it shows the
  error and tries again after 1, 2, 4, 8 minutes, then every 10; opening the card tries at once.
  It tried every 0.5 s and started a new one every 4 s for as long as the bar ran.
- **Names spelled out**: `L` is `Language` (`Language.t("<pill>.<key>")`), `A11y` is
  `Accessibility`, `Osd` is `OnScreenIndicator`, `CardNav.js` is `CardNavigation.js`; the Python
  side `elements/scripts/language.py` (`from language import tr`) and `devtools/language-check.py`.
  A pill of your own that uses `L.t` needs `Language.t` now. The bar restarts with this update.
- **No binding loop in the log at start** (`Config.runningOn`, since the language work): the line
  the ⚠ card shows about your config is now worked out where it's shown.
- **Deleting the last rule keeps it deleted**: with a config from before the rename (its
  `"themeRules"`), the old rules came back when the last one was deleted in ⚙. Writing a setting now
  takes its older name out (`themeRules`, `themeAuto`).
- **A reminder can be set with the keyboard again** (Super+B on the departures card): Enter on 🔔
  sent the keyboard to the card's top, so its choice could not be reached. Now it lands on the
  choice, and back on 🔔 once one is picked. In the bar: after an item used with Enter goes away,
  the keyboard goes where the card says (`navFocusHint`), in every pill.
- **Departures asks its provider far less often**: the board is kept and the minutes counted on the
  bar; it's fetched when it runs low (half of the time it covered is left) or is an hour old, when
  the card opens and it's over 2 minutes
  old, when a line is picked and it's over 90 s old, and with the new ↻ in the card. Nothing while the
  session is idle. Only a reminder makes it follow the provider's rate (about once a minute), until
  it's time to leave. It asked every 30 s to 3 minutes, all day and night (settings `boardLow`,
  `boardOld`, `openAfter`, `lineAfter`).
- **Updates are checked every 6 hours while the bar runs** (setting `checkEvery`; 0: only at login
  and ↻): it checked once a login, so a bar left running never heard of new ones. A check that
  failed shows the pill with ⚠ and its error, instead of nothing.
- **A stop search typed on, a trip replanned or a phone thread opened while another loads** no longer
  shows the older answer first and waits for it: the older one is stopped, its answer dropped
  (the phone's "loading" went off with the older answer). Questions where only the newest counts go
  through `elements/Ask.qml` now, the map's too.
- **The map's answers belong to what was asked**: a place's looked-up name or a route that came back
  after another place was chosen went to the new one (place B with A's name, A's route). An older
  search, name or route is dropped now. `ostrobar atlas place` says the place chosen.
- **The weather follows a move made while it's fetching**: the old place's forecast showed under the
  new name (most often at start, with a place kept in the keyring). A forecast fetched for another
  place or provider is dropped and fetched again.
- **h and l type into a peek's search field** (the launcher's, the map's) when the keyboard is on the
  bar: they moved between pills even without `keyboardVim`. With it on they still do, as arrows.
- **A Python pill's card keeps its items when the script sends a new state**: a slider is no longer
  let go mid-drag, the keyboard stays where it was, a list keeps its scroll (every item was made
  again on each line).
- **Text only by key now**: the English-as-key way is gone (`"strings"` in the language files,
  `L.n`, `pill.n`, `tr`'s `%1` values). A text that isn't a key shows as it is;
  `devtools/lang-check.py` faults a call given one. A pill of your own written the old way:
  give each text a key in its `languages/en.json` and call `L.t` with the key.
- **The installer in English on the text console again** for a language it can't show (Japanese):
  it had been in that language since the installer moved to keys.
- **An untitled calendar event** says "(no title)" in your language; mail's errors (no account,
  waiting for KeePassXC, a missing folder or attachment) and "Saved to" too.
- **The bar's own words by key** (`bar.` in `languages/<code>.json` "text"): its elements, the
  config check's messages (from QML and Python, your own pills' too, with their words like "a
  list" said in your language), the rules' light and dark, and the login screen's words. A word the bar asks for while
  it starts is found then, not a moment later.
- **The installer by key** (`bar.` too; `install.sh`'s own reader in bash, before Python is there); its list of past runs says an older run's English in your
  language. Each pill's installer line, "gives" and extras are in the pill's own language files
  (`config.*`, the English still in its `<Name>Config.json`).
- **`./install.sh --access` runs to its end again**: it stopped with an error at the packages
  (⚙ opens it to set up an aid).
- **`./install.sh --list` or `--status` alone no longer runs a whole install**: they go with
  `--apps` or `--access`, and alone they say so and change nothing.
- **The mail and phone setups start on Python before 3.12 again** (an f-string held its own
  quote); `tests/fstring_test.py` keeps it so.
- **More pills have their own text, by key**: battery, bluetooth, brightness, cava, configCheck,
  example, music client, notifications, power, signal, sound, submap, system, window title,
  workspaces, then atlas, clock, launcher, music, phone and weather, then calendar, capture,
  departures and mail (their setups too), and settings. `lang-check` counts a key the code holds for later
  (a ternary, a table) as used.
- **The lock keys' setup speaks your language** (`sudo pills/lockKey/install.sh`): a shell script
  takes its text from `elements/scripts/lang.py say <key>`, which under sudo reads the language
  from the config of whoever ran sudo. `devtools/lang-check.py --confirm` works again (the flag was
  taken for a language name), and it reads the pills' shell scripts too.
- **The lock-key and network pills have their own text** (keys, in their own `languages/`).
- **A pill's words by key were a moment late at start**: each showed as its bare key until its file
  was read (the reads waited for a signal that came after the pills asked). They're read as the bar's
  language is now, at once (`tests/langstart_test.sh`).
- **Text by key, in each pill's own files**: `L.t("mail.card.title")` (and `tr(…)` in Python) looks
  the text up in `pills/<name>/languages/<code>.json`, then the pill's `en.json`; values by name
  (`{name}`), plural forms by `count`. A pill asks only for its own keys and the bar's (`bar.…`).
  `devtools/lang-check.py` checks the keys and lists a translation whose English changed since
  ("needs a look"; `--confirm` after). Text written as its English still works while the pills
  move over. `ipc call lang t <key>` shows a text as the bar would.
- **The updates pill has its own text** (the first one with keys), and the update count now has
  Polish and Romanian plural forms of its own ("3 aktualizacje", "5 aktualizacji").
- **The updates notification was always in English**: its script read the language files as plain
  JSON, which their comments break. The mail notification's "Reply to …", "Open" and "Reply" stayed
  English too. Every Python script now takes its text the same way (`elements/scripts/lang.py`:
  the pill's own translations first, then the bar's).
- **Rules missed calendar events** when two questions about the calendar came at once: the second
  got the first one's days, so its events were missing. Each now gets an answer read for its own
  days.
- **A calendar event deleted or changed in the bar could come back** after the next sync: the bar
  synced a pair named "google", but the calendar setup names it "calendar", so the sync before and
  after the change never ran. The bar now syncs through whichever pair holds
  `~/.local/share/calendars`, and a failed sync shows in the bar's log.
- **Caps Lock or Num Lock stuck on a keyboard with only one light** (no Num Lock light: many laptops,
  Apple keyboards): the pill showed the state from the bar's start and never changed. Each light is
  now read on its own, and only while a lock key pill is seen.
- **A timer and an alarm going off together**: closing (or the 60 s timeout) stopped only the one
  that rang last; the other kept ringing. Now close stops both, and ↻ restarts the timer and snoozes
  the alarm.
- **The cursor can follow the theme**, opt-in (`themeApps` `"cursor": true`; the install helper
  ticks it, an existing config keeps its cursor until you turn it on): the bar colours an installed black-and-white
  cursor theme (Bibata-Modern-Classic if you have it, else Adwaita's) in the theme's colours, its body
  in the accent (`cursorColor` names another: `"orange"`) and its outline in the text colour (`cursorOutline`: `"bg"` or `"#000000"` for a dark edge), Bibata's
  spinner in the theme's hues. A theme
  switch changes it at once. For the right one from login: `hl.env("XCURSOR_THEME",
  "ostrobar-cursor")` (and `HYPRCURSOR_THEME`) in `hyprland.lua`; `./install.sh --apps cursor` adds
  them. Without them the bar sets it as it starts.
- **The bar died when windows closed** right after the workspaces card had shown its thumbnails
  (several at once, or while it was open): a picture asked of a window closing that very moment
  ended its Wayland connection (Hyprland answers it with nothing). The tiles that stay now keep their
  picture, and a window moving up into a tile waits until the windows have been still half a second.
- **The sound and workspaces cards on a small screen**: with many apps playing, or many windows on
  a workspace, they ran off the bottom of the screen. Now they stop at its edge and scroll, like the
  capture card. `ostrobar bar pills` gives an open card's `y` and `height` too.
- **The capture card on a small screen**: taller than the screen (an 800-px one), it ran off the
  bottom. Now it stops at the screen's edge and scrolls: with the wheel, and with the keyboard to the
  button it's on (Send to at the end). Cards get `roomHeight` for this (framework reference).
- **Quick ↓ in a pinned card**: pressed right after the keyboard navigation started, it was thrown
  back to the card's first button a moment later.
- **Cards opened by a keybind with an input method on** (fcitx5, IBus): with the pointer over a
  window they closed at once (the capture card, music, mail …). They stay open now; Esc closes them.
- **Snaps follows the theme** (`themeApps` `snaps`): the picture viewer's colours change at once with
  the bar's theme, open windows too.
- **Pictures in Share** (the `picture` type): below the last screenshot in the capture card, *Send to*
  the phone, *Copy* (the picture itself) or a *Snaps album* (Snaps asks which album and moves the shot
  into its library). Snaps' *Send To…* (Ctrl+Shift+S) hands its pictures to the bar, which asks where
  they go; `ostrobar share sendFrom` for apps like it.
- **The capture plugin after a Hyprland package rebuild**: Arch can rebuild Hyprland (or update
  hyprutils) without a new Hyprland version; the plugin then refused to load ("needs a rebuild") and
  the bar didn't build it again. Now it does, as it starts.
- **The capture card's last screenshot**: moved or deleted, it's no longer asked for (the log had
  "Cannot open"); `ipc call capture toggle` opens the card.
- **Signal once**: a message from your phone's Signal through KDE Connect is folded into the same
  message from Signal Desktop, and with `signal.notices` on the Signal pill takes it out of the bell's
  list too.
- **Mail as a background service**: without the envelope on the bar, new mail still comes as
  notifications, and their Open goes to your mail client: the mail pill's `client` setting, `"aerc"`
  (in a terminal), `"thunderbird"` or a command that takes a `mailto:` link.
- **Send to → Mail** (the extra `mail.compose`): a place, link, text or event from another pill as a
  new mail, in the envelope's mail or your mail client.
- The weather, departures and phone set-ups no longer say "isn't on the bar" for a pill kept as a
  background service.
- **Notifications once**: the same news from two apps (your phone's mail app and the bar's mail) is
  one notification, "also from" the other. With the extras `mail.notices` and `signal.notices` on,
  the bell's list leaves out what the mail and Signal pills on the bar show themselves; the popup
  still comes.
- **Place the notification streams by hand**: ⚙ All settings → Pills → notification → *Place on the
  screen*: a card for each stream, dragged or moved with the keys, saved with Enter.
- **Launcher**: on the emoji and symbol tabs, ←/→ move the cursor in the text again; ↓ goes into the
  grid, where they move between symbols, and ↑ from its top row comes back to the text.
- **Departures**: a line between the options and the departures, and a filter button beside the
  stop that shows or hides the lines and the walk time, as the music pill's queue button (remembered).
- **Notification streams**: popups in groups, each in its own corner of a screen and each seen by
  screen captures or not: chat popups in a stream or a recording, everything else left out with the
  bar. A mode can name the streams that pop up while it's on. The notification pill's `"streams"`.
- Notifications pop up without the bell on the bar too (kept as a background service): in the
  top-right corner of the focused screen.
- **Extras are opt-in**: what pills do for each other, the rules and you (the weather for the rules
  and the calendar, an alarm for an event, the map turned dark by a rule, …) is now each its own
  switch, off until turned on: ⚙ All settings → Pills (a sentence each), the installer, or
  config.json's `"extras"`. Off, the pills do without it: no line, no button, no warning. Your config
  gets the extras of its pills turned on once, so nothing goes away. The list: docs/reference/extras.md.
- The rules' status no longer names a "set" no pill takes, and the brightness pill no longer warns
  when brightnessctl isn't installed.
- **The day's sky in the calendar**: sunrise and sunset, and the day's weather while the forecast
  reaches it, at the top of the day and beside each day in the week.
- **Rules by the forecast**: `{ "forecast": "rain", "within": 2 }` holds when it rains now or the
  forecast says rain within two hours.
- **Rules by your calendar**: `{ "event": "meeting", "dnd": true }` turns on do not disturb while an
  event with "meeting" in its title is on (or `"event": true` for any event, or a calendar's name).
- **Rules set more**: a rule's `"set"` dims the screen (`"brightness": 30`) or turns the map dark
  (`"map-scheme": "dark"`) while it holds, and puts back what was there when it ends. It goes through
  Share, so any pill that takes it can be set by the rules.
- Danish, Norwegian and Swedish: "leave home at" no longer says "walk" when you go by bike or car.
- **Background services**: a pill can be added for what it does without being on the bar. The
  clock's alarms still take events sent to them and ring; the weather still answers the rules; the
  map and departures still say when to leave for an event; the brightness and volume still show on
  the screen. Nothing is shown for them, and they work only when something asks. In ⚙ All settings
  → Pills ("Add only background services"), the install helper's first step, or config.json's
  `"services"`.
- **Rules without hooks**: do not disturb by the clock and rules by the weather now go through Share,
  like everything between pills, so they work with those pills on the bar or as background services.
- **The weather fetches less**: every half hour only while a weather pill is on a screen, otherwise
  only when the rules ask. Departures check the board only while the pill is on the bar or a
  reminder waits.
- **The update notice after a restart**: when the bar started again before you pressed Update, the
  notification it had shown kept its buttons but they did nothing. The bar now tells you again, with
  working buttons; asked twice in one run, the new notice takes the old one's place.
- **No more flicker on a crowded bar**: on a screen just too narrow for the rows, the window title
  could move to the second row and back about twice a second, the pills around it with it (it's
  narrower there than in its own row, so it seemed to fit back). A box that has to go again right
  after it came back now waits until there's room for all it saved.
- **Steady numbers on the bar**: a pill's width followed the ink of its digits, so the pills beside
  the clock, the date, a running timer, the system pill's percentages, battery, sound and brightness
  could move a pixel as the digits changed. They now keep the width of their widest digits.
- **The map light or dark**: chips above the map (Auto, Light, Dark) draw it light or dark whatever
  the theme. The other kind uses the scheme's own light or dark colours, or colours made from the
  theme's when it has none.
- **The map in the theme's colours**: its Standard layer is drawn from vector tiles (OpenFreeMap) by
  MapLibre, in the theme's own colours, and repainted when the theme changes. Needs the package
  `maplibre-native-qt`; without it the map is OpenStreetMap's tiles as before.
- **The map's layers**: chips above the map draw it as standard, terrain, cycling, public transport
  or humanitarian. Its hover card has a search field: typing there opens the map, searching.
- **Send to… learns**: where you sent something last comes first next time, and when only one pill
  takes it the row is one button ("Event to Alarm"). Nothing to set.
- **Departures in another time zone**: a trip planned "arrive by" or "leave at" on a computer set to
  another zone than the provider's (SL: Stockholm, Swiss: Zurich) asked for the wrong hour and could
  find nothing. Fixed.
- **Share, with ids and questions**: what one pill sends another carries an id the sender makes from
  what the thing is, so sending it twice is one thing (an event sent twice to the alarm is one
  alarm), and the sender can ask what became of it (active, done, gone) or take it back. Pills can
  also ask each other: the calendar's leave in time asks "when to leave?", and the map (from home,
  any way) and departures (from your stop, your walk counted) answer, one line each. **Reminder
  then** sends to whoever takes events, not only the alarm. A ringing alarm goes to whoever takes a
  notification (the phone; clock setting `ringElsewhere`). Departures' map button shows the trip
  where trips are shown. No pill names another any more; the old hooks between pills are gone. `ostrobar share catalog`
  lists what's on the running bar: receivers, formats, questions, and how to use each.
- **Privacy**: a page that says what the bar keeps, where, and what it sends to which service
  (docs/reference/privacy.md). Your places (the bar's place and your home) are kept in the keyring
  when there is one, and moved there from config.json once: config.json then says `"keyring"`.
  New setting `"roundHome": true` sends your home only as the middle of its 200 m square, also
  in ⚙ → Privacy. There, **Forget everything** deletes what the bar keeps about you (your places,
  histories, caches with places in them); settings, alarms and accounts stay. The weather pill's
  MET Norway contact is kept in the keyring too.
- **Your home from the map**: ⌂ beside a place's name in the map card makes it your home; the
  calendar's ⌂ is gone (home is set on the map). An event sent to the alarm twice no longer sets two alarms. The map's routes "from your
  place" start at the bar's place (config `"location"`) again, not always central Stockholm.
- **The map remembers**: it opens where you left it while the bar runs; a new place, route or trip
  opens it on that instead, a route shown whole with a margin (the hover map too). The crosshair
  starts over on where you are: geoclue, else your home, else the bar's place; the map's setting
  `"locate": "home"` makes it your home always.
- **A trip on the map**: a journey in the departures card has a map button: the map shows the trip
  you picked, the lines it takes leg by leg, with their times (from every provider; Switzerland
  stop to stop). Pills can hand each other trips and routes as GPX (`application/gpx+xml`), and
  the map takes them from other programs too (`ostrobar share send application/gpx+xml …`).
  A card opened from another card opens beside it and leaves it open. The map shown from a trip
  goes to its own edge, narrower, never fullscreen, and you stay in departures; departures from the
  map's "Plan a trip" takes the keyboard, and Esc takes you back to the map.

- **Leave in time**: with your home set (⌂), an event with a place says when to leave home to be
  there at its start ("Leave home at 08:39 (18 minutes by public transport)"), and **Alarm then**
  sets the clock's alarm for it. The calendar's new `travelBy` setting: `transit`, `walk`, `bike`
  or `car`. Routes are now the bar's own (`elements/scripts/routes.py`), shared with the map.

- **An event, sent on**: the calendar's event card has **Event to…** beside **Place to…**: the
  clock's alarm rings before it starts (the calendar's new `alarmBefore` setting, 15 minutes), and
  the phone gets it as a file its calendar app adds (the phone pill now takes events).

- **An event's place, sent on; your home**: an event with a place finds it on the map when you open
  it. **Send to…** takes it to the map, a trip there (departures) or your phone, and **⌂** makes it
  your home: a new setting, `"home"`, for whatever in the bar needs it (`ipc call location
  setHome|home|clearHome`). The place search is now the bar's own (`elements/scripts/places.py`),
  shared by the map and the calendar.

- **Departure reminders go where you send them**: 🔔 on a departure offers a notification, and
  every pill on the bar that takes an event: the clock (an alarm at the leave time) and the calendar
  (an event in its `defaultCalendar`, on your phone too when the calendar syncs). Pick several; 🔔
  again takes the reminder back from all of them. The departures setting `reminderCalendar` is gone
  (its setup takes it out of your config). Pills can now hand each other events (`text/calendar`,
  iCalendar) through Share.

- **What's new in an update**: the update notification lists the headlines of this changelog's new
  entries, and its **What's new** opens them in full in a window, with Update. After an update (or a
  `git pull` by hand), a notification tells what came in. `ostrobar barUpdates news` opens the
  window ([update the bar](docs/how-to/update-the-bar.md)).

- **The bar tells you when it has an update**: about two minutes after it starts and then every
  12 hours, it asks the repository it came from for a newer version, and offers it once in a
  notification; **Update** puts it in and starts the bar again. It only moves forward, never over
  changes or commits of your own in its folder (then it says to update by hand). Config
  `"checkUpdates": false` turns it off; `ostrobar barUpdates check` looks now
  ([update the bar](docs/how-to/update-the-bar.md)).

- **A card near the screen's edge opens out of its pill**: a card that has to move over to fit on
  the screen (the capture card on a narrow screen) grew from its far edge, so for a moment its pill
  was drawn somewhere else in the bar. It now grows out of the pill both ways, and the pill stays put.
  For developers: `tests/run.sh` (`quick` before a commit, `vm` before an update reaches a bar), the
  rules for working on ostrobar in `CLAUDE.md` and `docs/developing.md`, and the choices behind them in
  `docs/explanation/decisions.md`.

- **The bar no longer blinks when you hover a pill**: its window grows while a card may open, and
  Hyprland animated each resize (the bar's picture stretched and slid in). The bar now asks the
  compositor not to, through one place for what it needs of the compositor (`elements/Compositor.qml`,
  an adapter per compositor in `elements/compositor/`: Hyprland's today, others such as niri can follow).

- **For developers: a log of the bar's starts and restarts**, and why (config `"logRestarts": true`,
  off by default; `devtools/restarts.sh` shows it): files changed, a new commit, `commands/restart.sh`.
  A bar that stopped with no restart (a crash, a kill) is logged at the next start, with the signal
  and Quickshell's crash report when it wrote one. A bar started with `OSTROBAR_*` settings in its
  environment keeps them when it restarts itself.

- **Departures: a trip to a place.** The map's *Send to → Plan a trip* opens the departures card on the
  trip there; SL, Entur and Transitous route to the place itself, Swiss to the station nearest it.

- **An update restarts the bar** instead of reloading it in place, the way that always loads cleanly;
  for developers, `"watchCommits": true` restarts it on a new commit in its folder too (a merge
  Quickshell's watcher missed).
  Config `"reload": "hot"` keeps reloading in place, for working on pills. `commands/restart.sh` is now
  `elements/scripts/restart.sh` (the command stays).
- **Keybinds no longer stop working after a reload**: Quickshell's "Config reloaded" popup, hidden under
  the bar while a card's panel was open, could stay for good, and while it's there Quickshell takes no
  `ipc` calls. The bar keeps the popup away; a change that doesn't load is told in a notification.

- **A locked keyring no longer leaves the bar waiting**: the keyring goes through one element
  (`elements/scripts/secretservice.py`); the capture pill's check at every start had waited for the
  unlock prompt for good, one process per start.

- **Less memory**: the bar's window is only as tall as the bar while nothing is open (it was the bar
  plus 900 px all the time, so a card had room); it grows as the pointer reaches a pill, a card or panel
  opens, ⋯ opens or the keyboard comes to the bar, and shrinks a moment after. About 6-8 MB less per bar
  on each monitor.

- **Capture: a replay buffer and live streaming.** Super+Alt+R (or the capture card) keeps the last
  30 s of the focused monitor in memory all the time; Super+Alt+S saves them as a video, with a
  notification to open it (`"replaySeconds"`). Super+Alt+L goes live to Twitch, YouTube or any RTMP
  address, and again ends it (`"streamBitrate"`, 6000 kbit/s); the pill says LIVE and the time. While
  captures leave the bar out, the stream and the replays go through the screen picker (once; later
  ones reuse the choice of screen, window or region), so the bar stays out of them too. Where
  to stream is asked once (`pills/capture/scripts/setup.py`; the installer offers it) and kept only in
  the Secret Service. Both use the sound chosen for recordings and fall back to the CPU encoder where
  the GPU has none.

- **Slim installs**: an install holds what it uses. `install.sh` on its own clones the core and only
  the pills you choose (a sparse clone, each file fetched when it's checked out: about 4 MB, 7 MB with
  the default bar's pills); the installer offers every pill from `pills/catalog.json` and fetches the
  chosen ones. A pill no bar names any more (main rows, monitors, modes) has its folder taken away at
  the bar's next start, never while it runs, and one notification offers to remove the packages the
  installer put there only for it (it now logs what it installs, and for whom; a package you had
  before is never offered). `--full` clones everything; `./install.sh --slim` makes a full clone slim,
  `--full` brings it all back, `--docs` / `--dev` (and `--no-…`) add the docs or the developer's files.
  A `git clone` stays full, and a full clone is never tidied.
- **⚙ All settings → Pills → More pills**: every pill not on your bar, with what it does, what it
  needs and whether it's downloaded. **Add…** asks which bar (when you have more than one: an edge's,
  a side bar, a monitor's own rows, a mode's bar) and which row, then a terminal fetches it, puts it
  at the end of that row, offers its packages and runs its set-up.
- **The `ostrobar` command** (the installer links it as `~/.local/bin/ostrobar`, with Tab completion
  in bash; `--undo` takes both away): `ostrobar music next`, `ostrobar mode set game`, `ostrobar
  theme set nord` (a scheme alone: its variant last on, light or dark as now; a wrong name lists the
  themes), `ostrobar system get`; `ostrobar music` lists what music can do, `ostrobar commands`
  everything, your own pills' too; a wrong word says what there is. Also `ostrobar check`, `report`,
  `restart`, `log`, and the install helper's options: `ostrobar --pills-add weather --row right`
  (`--bar top|bottom|side-left|side-right`, `--monitor <name>`, `--mode <name>`; `--places` lists
  them).
- **The load check** tells a pill that isn't downloaded in this install from a name that's wrong,
  and a pill renamed since (`"renamedFrom"` in its `<Name>Config.json`) says its new name.

- **The mail client's pointer** switched between the arrow and the hand moving down the list and the
  folders: the gaps between rows belonged to no row. The launcher's, music's, the clock's, the phone's
  and All settings' lists had the same gaps. Rows now reach over them. The mail lists are also left
  alone when a check finds nothing new (every row was made again under the pointer).
- **A narrow screen, and back**: boxes that had moved to the second row (⋯) came back undrawn (a
  centre box: an empty gap until a restart), or stayed there with room to spare (a step came back only
  by the room it saved when taken, which a pill still loading made too large). Changing the rows while
  the bar ran also took the new layout's first steps at once (a smaller bar sent its clock to ⋯).
- **Theming leaves your desktop alone when it runs in another home** (a test's throwaway one): it
  writes its files there but no longer reloads the programs on your screen (a test once swapped the
  wallpaper for its own gradient).
- For pills: `RowArea`, a list row's click and hover area that reaches over the gaps
  (`tests/rowarea_test.py` holds spaced lists to it); `"renamedFrom"` in `<Name>Config.json`; after
  changing a pill's description, settings or packages, run `python3 devtools/catalog.py`.

- **`ostrobar fetch --loop`**: the pill keeps rolling above fastfetch's facts until you press a key
  (or Ctrl+C), then comes round to the front and stops there.

- **fastfetch in the theme** (`themeApps` `"fastfetch"`): plain `fastfetch` shows the ostrobar pill as
  its logo, in the theme's colours, with its keys in the accent. With no fastfetch config of your own
  the bar links its own in; with one, the install helper says what to copy.

- **A logo**: a capsule pill with "ostrobar" on it, "ostro" in the pill's colours and "bar" in the
  accent, shaded to look round, in the bar's font, as an SVG for every theme (`docs/images/logo/`, made by `devtools/logo.py`). **`ostrobar
  fetch`**: fastfetch with the pill as its logo, in your theme's colours, tilted and rolling about its
  long axis until the name comes round to the front; `--style ascii` for letters instead of blocks,
  `--print` for a still logo in fastfetch's own config.

- **The capture plugin is public, as ostrobar-capture** (github.com/ostropunk/ostrobar-capture; no
  "hyprland" in its name): installed in `~/.local/share/ostrobar/capture` (one in the old folder moves
  there by itself, and still loads). After a Hyprland update it says so calmly in a short note while
  the bar builds it again, not a red error.

- **The centre row after a layout change**: changing the rows (a config edit, a mode) could leave the
  centre row's boxes undrawn: a lone `"clock"` there showed nothing. Its list of boxes is now read
  from what's there each time, not patched by events that came in the wrong order.

- **Side bars**: a bar on the left or right edge, `"barEdge": "left"` (⚙ All settings → Bar) or
  more than one at once: `"bar": { "side": { "left": { "width": "wide", "top": […], "middle": […],
  "bottom": […] } } }`, beside a top or bottom bar or alone. Compact or wide (`"barWidth"`), its
  thickness from the font. Every pill stands upright there, its text in rows (21 / 34; a date
  20 / 26 / · / 11 / · / 30; 55 without its %), longer text scrolling; music's title under ▶, cava's
  bars across the bar, the lock key's keycap. Cards, the notification popups (in their own window
  too) and the second row (⋯) open beside it; the narrow-screen steps work along it.
- **F6 between bars**: in the keyboard navigation (Super+B), F6 / Shift+F6 go on to the next / previous
  bar on the screen; Super+B starts on one bar (it started all of a screen's). On a side bar ↑/↓
  move along it; with a screen reader listening, every bar keeps a top bar's keys.
- **All settings → Keyboard shortcuts**: every shortcut Hyprland has now, with what each does (from
  hyprland.lua, its comments too), read again whenever Hyprland reloads (an edit shows at once); the
  bar's own first, in words, and the keys inside the bar.
- For pills: `TabRow` replaces a tab's `Row` (checked by tests/layout_test.py), `TabWheel` a tab's
  wheel area; `Glyph` is an item now (its text, colour, font, icon as before).

- **A mode chooses which notifications come**: `"modes": { "game": { "notifications": { "popups":
  ["discord"], "bell": ["discord", "signal"], "critical": true } } }`. While it's on, only those apps
  pop up / show in the bell; the rest wait (a dot on the bell, said with its name to a screen reader)
  and come back when the mode ends: into the bell, the newest 4 as popups and "+N" on their stack's
  edge. Critical ones come through unless `"critical": false`. Each mode its own lists.
- **Popups take turns**: at most 4 show; more wait, each popup staying `popupSeconds` (a notification
  pill setting, 6), with "+N" on the edges of the cards behind (a click opens the list). Before, a
  fifth pushed the oldest away, and every new popup restarted the others' time.
- **`"announce": false`** (notification pill): new popups aren't read to a screen reader (the list
  in the bell is, as before).
- **A mode without `"bar"` keeps the bar** as it is (it was emptied).

- **A recording stopped right after it starts is saved**, not reported as failed: within its first
  1.6 s, a stop looked like a recorder that died.

- **A count-in before a recording**: config `"captures": { "countIn": 10 }` (or the chips in the
  capture card and All settings → Captures: none, 3, 5, 10 s) shows a big
  number counting down in the middle of the screen (70 % of its height, the bar's font, clicks go
  through) after the area or the screen is picked; the recording starts at zero. Record again (or a
  click on the pill) cancels it. A screen reader hears it through: "Recording starts in 10 seconds",
  each number, "Recording started" (or "Count-in cancelled"), and the capture pill's name says the
  count or the recording's time.

- **Waiting at the screen picker costs nothing**: the recording follows gpu-screen-recorder's log
  for the moment the picture flows, instead of reading it ten times a second while you pick.

- **A commented-out capture plugin line stays off**: `-- pcall(hl.plugin.load, …)` in hyprland.lua
  no longer has the bar load the plugin anyway, and `./install.sh --capture` adds a working line.

- **Two captures in the same second both kept**: a second screenshot (or recording) within the same
  second overwrote the first; it's now named `…-2`.
- **A failed recording names its own error**, not an earlier recording's.
- **Capture rules set after quick changes too**: flipping both capture switches at once, or a Hyprland
  reload while the rules were being set, could leave Hyprland with the older rule.

- **Captures say why they can't be saved**: a screenshot or recording folder you can't write to
  (`~/Videos` owned by another user) gets a notification naming it and the setting that picks another
  (`shotFolder`, `videoFolder`); before, the screenshot did nothing and the recording seemed to run.
  A recording that fails at once says so then, with gpu-screen-recorder's own error.

- **Game mode for every Steam game**: a mode's `"when"` takes `"steam": true`, a window of any game
  Steam started (its process has `SteamGameId`), whatever its class: native games (Slay the Spire 2)
  have their own, not `steam_app_…`. The default game mode has it.
- **New notifications are said to a screen reader** ("Notification from Chat: …"; critical ones at
  once), on the monitor they show on. Before, Orca said nothing.
- **Fixed**: a notification's reply box took typing only after a second click into it (the bar
  didn't have the keyboard when Reply was clicked).
- **Fixed**: stopping a recording while the screen picker was still up did nothing (the recorder
  doesn't hear SIGINT then); now it ends, and the picker closes.
- **Fixed**: the capture plugin's rebuild fetched `main`, not the branch it was installed from.
- **Captures in the settings**: All settings → Captures and the capture card have "No bar in captures"
  and "No notifications in captures", the capture plugin's state and an install button. While
  something is left out, the capture pill records the screen through the screen picker (the screen
  read directly would always hold the bar).
- **The capture plugin, installed**: `./install.sh --capture` (or its question in the full install)
  builds ostrobar-capture for your Hyprland and adds its load line to `hyprland.lua`
  (`--undo` takes it out). The bar builds it again at its start after a Hyprland update
  (`elements/scripts/capture-plugin.sh`), and the ⚠ says when `"captures"` leaves something out
  without it (Hyprland paints it black then).
- **The bar and the notifications in captures, apart**: config `"captures": { "noBar", "noNotifications" }`
  says what screenshots, recordings and screen sharing leave out (`true`: left out, by Hyprland's
  `no_screen_share`, set again after every Hyprland reload). While the two differ, the notifications
  move to a layer window of their own (`ostrobar-popups`), at the same place, so one can be left out
  and the other not; otherwise they stay in the bar's window (no extra window).
- **Recording through the screen picker**: `capture.sh rec start portal` asks the system's screen
  picker what to record and records through Hyprland, so layers kept out of captures stay out. The
  recording starts after you've picked: the picker isn't in it.
- **Recording indicators**: a red microphone beside the sound pill's icon while an app records from
  the microphone, and in its card who ("Microphone in use: …"; not loopbacks, visualisers or the
  bar's own level meter). The capture pill shows a still amber dot while another app records or
  shares the screen through Hyprland's portal (its own recording keeps the breathing red one).
  Screen readers hear both.
- **Notifications stay on the screen**: a pill's popups (the bell's notifications) keep to the same
  rule as its cards (`PillBox.onScreen`): under its tab, and against the screen's edge when they'd
  reach past it (the game bar's bell is near the right one: they ran off it).
- **The second row follows the screen's width again**: when the room for the second row's boxes
  side by side came or went, the bar meant to place them again, but that call couldn't find its
  own function ("homeBoxes is not defined" in the log) and nothing moved until the next change.
- **Bar modes**: another bar while something's going on (`"modes"` in config.json), for every
  monitor. A mode turns on while one of its windows is on a screen (or anywhere, with
  `"background": true`), or by hand (`ipc call mode set game`, `off`, `auto`); a key per mode
  (`ipc call mode toggle game`, Super+G) turns it off until its windows are gone, or, off, goes to
  it: its window, or its `"open"` started and shown (Big Picture). A mode without `"when"` is on
  and off by its key alone. Its bar is made from its own rows: every other pill goes, with its
  memory and polling, and comes back after. `"bar": false`: no bar at all; `"overlay": true`: over
  fullscreen windows too. The first is **game mode**: a Steam game or Big Picture (in any
  language, running in the background too) → notifications, capture and sound (its icon alone:
  the sound pill's new `"level": false`). The volume and
  brightness indicators now run on their own (SoundOsd.qml,
  Brightness.qml), so they show without a bar too.
- **Departures from Norway (Entur) and many more countries (Transitous)**: on, now that ostrobar
  has a public page for their terms (each request names the app and that page). Who the bar is to
  outside services is in one file, `elements/identity.json` (`elements/scripts/identity.py` reads
  it; the weather's MET Norway gets it too): a fork puts its own name and page there
  (CONTRIBUTING.md: Forks).
- **A file caught halfway is read again**: the bar's own files (its defaults, languages, themes, a
  pill's settings and look) were sometimes read in the middle of being replaced (an update by git,
  an editor saving): a language then kept its old texts, a pill its settings empty, until a restart.
  Now such a read is tried again a moment later, a few times (`elements/BarFile.qml`); a file
  that's really broken still says so. `tests/files_test.py` keeps every reader of the bar's files
  on it.
- **The volume on the screen while the bar is hidden**: under a fullscreen window (or on a monitor
  without a bar), a change of the volume (the keys, wpctl) or a mute shows for a moment over
  everything, only the one that changed (the output, or the microphone with its own icon), at the
  bar's edge: its icon, the level and the % ("Muted" while off). Where the bar is in view its pill
  shows it already, and nothing pops up. `elements/Osd.qml`, for any pill;
  the brightness keys use it too (the screen's or the keyboard light's). `{ "sound": { "osd":
  false } }` (or `"brightness"`) turns it off.
- **Lock keys on a keycap**: Num Lock's "1" and Caps Lock's "a" / "A" sit in a square, in their own colour:
  bright with a tiny lock while on, faint while off; the background stays the box's (`"contrast":
  "readable"` lifts the faint one to 4.5:1 too).
- **Workspace previews**: hovering a workspace that isn't on a screen shows what's open there, each
  window's app icon and title; a click on one goes to it (↑/↓ with the keyboard). The workspace
  itself still goes there on a click, and the wheel still steps. `"preview": false` turns it off.
  A right click keeps the card open with the first six windows as a still picture of themselves
  (`"thumbnails"`), one frame each at the tile's size, gone again when it closes. While a card is
  open, its workspace's tab is in the accent colour.
- **The default bar, rearranged**: capture beside the launcher, the clock box anchored in the
  screen's middle, updates in the session box (no longer a `giveWay` step: it would take ⏻ along),
  the tray next to it; brightness and battery in `session` (shown only on a laptop; brightness
  shows its level under it, so it's in the box that never moves to the second row).
- **Pick the box the centre row centres**: `"anchor": true` on a box (`{ "clock": [ … ], "anchor":
  true }`) puts it in the screen's middle whatever is beside it; the others chain off its sides and
  their cards grow away from it. On a pill in a box (`{ "clock": ["calendar", { "clock": {
  "anchor": true } }] }`) that pill is centred, its box around it. By default it's the middle box,
  as before.
- **Two new boxes in the default bar**: `connections` (sound, Bluetooth, network) and `session`
  (Num Lock, Caps Lock, ⚙, ⏻) at the right end. `giveWay` hides `connections` where it hid network
  and Bluetooth; the lock keys no longer move to the second row (they're in the outermost box now).
- **Nothing in the bar moves while a card is open**: a card is drawn over the boxes beside it
  instead of pushing its row aside (on a wide screen, hovering ⏻ shoved the whole right row
  ~270 px left), and it opens under its own pill (a card covering its neighbours slid ~its width
  too far). Its tabs stay put while it grows (at the screen's edge they slid in from the side).
  `tests/still_test.sh` hovers every card pill and checks all three, during the animation too.
- **A card on a bottom bar no longer ends under its tabs**: a view keeps its top row for the box's
  tabs, which on a bottom bar are at its other end; the card is a tab row taller there (sound's last
  line was under them).
- **Mail without an account**: it says how to set it up ("python3 …/pills/mail/scripts/setup.py") and
  doesn't keep trying to start; it starts by itself once aerc has an account.
- **The bar scrolls sideways as the very last resort**: when every step is taken and it still doesn't
  fit (a phone-sized screen, a big scale), the rows lay out as wide as they need and slide. The
  wheel over a gap, Shift+wheel anywhere (a pill's own wheel lets Shift go), a touchpad's sideways
  swipe; ‹ › at the edges show there's more; keyboard navigation keeps its pill in view.
  `"overflow": "scroll"` scrolls instead of using the second row.
- **The second row opens during keyboard navigation** (its pills come after the bar's), and a card
  there covers its neighbours instead of pushing them off the screen. Checked on the bottom edge
  (the row comes up above the bar) and with two monitors (each bar decides for itself).
- **⋯ opens a second row instead of a list.** On a narrow screen the bar moves whole boxes (a box is a
  group you made) to a row under the bar, over the windows, each in its own section; ⋯ opens it on
  hover, a click keeps it open, and its pills are the real ones, cards included. `"hide <name>"` in
  `giveWay` takes a box's name or a pill's (its box moves); the defaults lost "hide cava" and "hide
  phone" (the messages box stays: the notifications' popups show under it).
- **When the steps run out**, more boxes move by themselves, from the rows' inner ends outwards
  (then the centre's from its ends): a row's outermost box stays (the workspaces, ⏻), and so does
  one with popups. The log names them, to put in your own `giveWay`. A second row too full for its
  three sections wraps onto more lines, in the bar's order. A wider screen takes the steps back at
  once (as far as their room fits), and steps follow each other faster (0.4 s).
- **Optional pills give way first.** Cava is `optional`: on a narrow screen it stays away (and off)
  before anything else gives way, and comes back only with room for all of it. `"optional": false`
  on its entry keeps it.
- **No more silently shadowed names**: tests/names_test.py fails on a pill declaring a property the
  framework has, or an id named like a property of its file (cava's bar count, Signal's `shown` and
  the launcher's `compact` each were; the launcher's is `searchOnly` now).
- **The room beside a card is the box's to give** (`PillBox.sideRoomOf`): a pill beside a card that
  grew out of its neighbour gets that column, whoever's card it is. Cava uses it (any side, any edge),
  and gets a `direction` setting for its bars in the bar: "up", "down" or "center".
- **Music opened as a plain card** (not at its box's end) no longer draws under the box's tabs.
  `topFor(mode)` (the room a plain card's tabs take) is now every card pill's, not only the launcher's.
- **Pills shrink away and grow back** instead of popping (cava when the music stops, any pill whose
  `shown` changes); their box stays until they're gone. Not with reduceMotion.
- **Lock keys: small, and switches.** Num Lock is a "1", Caps Lock an "a" or "A"; on, they take the
  focused colour with a tiny lock (no "Num"/"Caps" text: about half as wide). A click switches the key
  where you allow it (an opt-in in the installer: `sudo pills/lockKey/install.sh`, write-only access to
  keyboards); otherwise, and for a remapped Caps Lock key, they show the state as before.
- **Music player: the queue can be hidden.** A ≡ button by the controls shows or hides the queue and
  playlists (the player narrows to the track; remembered across restarts). Its Close × is gone: Esc,
  or a click anywhere that isn't a button, closes it. Play now sits centred under the cover.
- **Music without MPD (YouTube in a browser, Spotify): the player is the track alone.** The empty
  queue column with "available when MPD is the active player" is gone; Close sits in the cover's corner.
- **Beside a card that grows out of its pill (the music player), the other tabs' colour runs down the
  card** and fades into the card's own; it stopped at the tabs in a step. Any box, either bar edge.
- **cava next to the music card**: while it peeks, cava's bars reach down to the card's bottom; in the
  expanded player only the strip down its side is left (the bars in the bar give way to it). On the
  bottom edge both grow upwards with the card (the strip used to stay at the pill).
- **The system card for the keyboard and screen readers**: ↓ steps through CPU, RAM, the GPU, the
  disks, each process and the bar's own use, each said in words ("RAM 12 percent, 0.9 of 7.7
  gigabytes"); it had nothing to step to. A notification's line breaks are no longer read as "br".
- **All settings: the ↺ buttons say what they do** ("Reset") to a screen reader; they said nothing.
- **Mail starts again after a restart.** The folder move left `mail.py` looking for its helper in
  `elements/python`; a daemon started since then couldn't run. `tests/imports_test.py` now runs every
  script once, so a moved import fails a test.
- **Hidden pills rest.** A backend polls for its tab only while one of its pills is seen, on a bar
  or open in ⋯ (`elements/Seen.qml`; both monitors' bars share it): the system pill's sampling and the
  phone's status stop while the bar has hidden them. Services (alarms, new mail) always run.
- **A config written in place no longer flips the bar to its defaults.** A program writing the
  config in place empties it first; read at that moment (and the next change lost), the bar
  showed the defaults, English included. The config is read once more after a change settles, and
  a sudden empty file is only believed if it still is then.
- **Hidden pills stay in reach: ⋯.** What the bar hides for room (`giveWay`) is listed in ⋯ at
  the inner end of its row. Hover shows the list; a click opens a panel like All settings, the hidden
  pills on the left and the chosen one's own card on the right (the pill itself, nothing copied; the
  bar doesn't move). ↑/↓ move in the list, Enter or a click chooses, → goes into the card, Esc back.
  A hidden pill's keybind (calendar, departures, mail …) opens it there too.
- **Cards built as they open.** A card's content can be a Component (`peekView` / `fullView`),
  made when it opens and dropped after: a closed card holds nothing. Measured in a VM, the bar's own
  memory with every card that way: −19 % on one monitor, −22 % on two. Seventeen pills
  (weather, clock, power, updates, Bluetooth, system, sound, capture, notifications, config check,
  calendar, departures, launcher, phone, mail, settings, the example). Music stays as it is: its card grows out of
  the pill, and part of it shows while it's closed.
- **No room for a card: it covers its neighbours instead of pushing them.** An open card pushes the
  other boxes of its row aside; on a narrow screen (or with a long row) that pushed them into the next
  row, where they ran together. Now the bar checks the room first (from the rows as pills, so it
  doesn't change while the card opens): without room the card is drawn over its neighbours, which
  stay where they are. With room, cards look exactly as before. (For a few hours it opened as a
  panel instead, which turned most cards into panels on a full bar.)
- **Found by install tests in a clean machine** (minimal bar without ⚙, a screen-reader user,
  mirrored and bottom layouts, Japanese): the clock no longer needs KDE Connect; an alarm rings on
  the phone through the phone pill (the `phone.ping` hook), only when it's on the bar. The login
  screen's theme followed the bar again (an import left behind by the move to `elements/scripts/`).
  No wallpaper error when hyprpaper or ImageMagick isn't installed. No "dropped operation" warnings
  at a first start. A tray icon the icon theme doesn't have shows the app glyph, not a magenta
  square. The installer: the theme question doesn't mention ⚙ when ⚙ isn't chosen; no screen
  question outside Hyprland (there are no monitors to ask about); Japanese pill descriptions fit
  the terminal; on the text console (no font for Japanese) the installer is in English, the bar in
  Japanese (a language's `"console": false`); no stray colon after `[Y/n]` in the setups.
- **Folders by who they're for**: `tools/` is split. `commands/` holds what you run yourself
  (`install.py`, `check.py`, `report.py`, `restart.sh`), `devtools/` what working on ostrobar needs
  (`docs.py`, `lang-check.py`, `contrast.py`, `check-pill.py`, `demo/`), `tests/` the tests
  (was `tools/test/`), and the shared code moved into `elements/scripts/` (`needs.py`, was most of
  `tools/check.py`; `lang.py`, `configtext.py`, and `ostrobar.py` from `elements/python/`: a Python
  pill's import is unchanged). `tests/structure_test.py` keeps it so.
- **Card layout elements**: `CardList`, `CardRow`, `CardColumns`, `CardGrid` lay a card out from
  the theme's spacing, and the keyboard moves through them by their structure (WAI-ARIA's patterns:
  ↑/↓ in a list, ←/→ along a row, panes, a grid keeping its column), with a list's "3 of 8" for a
  screen reader. The ⚙ card (and All settings → Theme) and Updates use them: ↓ into ⚙ lands on
  the first theme (it was the second), a theme row says "3 of 8", ↑ from "All settings" lands on
  the last theme. Bluetooth, Power, Capture, Sound, System, Config, Notifications and Phone use them too
  (Sound: ↑/↓ from a volume slider keeps to the sliders; a notification says "1 of 25", its place in
  the whole list, not just among the ones in view; so does an SMS conversation). The calendar: the
  month (its bar and the grid) beside the agenda; ↓ from the month bar and ← from the agenda land on
  the day, not the week numbers; the hover calendar says "November 2026, Open the full calendar"
  (it read every number on it) and Enter there lands on today (it was the first week number); the
  event view and the new-event form go top to bottom, their buttons along a row. Departures: the
  stop and its buttons one row, the line chips (over several lines: `CardFlow`, ↑/↓ line to line)
  and the walk time beside them, each departure and trip saying "3 of 12", the credits last. Mail:
  the top bar, then the folders, the messages ("3 of 50") and the message side by side; an open
  message's head (said in full) holds its buttons: ↓ into them, ↑ back to it, ↓ on to the text;
  the compose form top to bottom. Launcher (pinned): the field, the tabs, the results ("3 of 26");
  emoji and symbols a grid (↑/↓ keep the column), each saying its name too ("🎃 jack-o-lantern").
  Clock: the Timer / Alarm tabs, then each pane's rows top to bottom; an alarm is a row (on, every
  day, delete) and says which it is ("07:00, tomorrow · in 14 h, on"; it said "On, on"). The same
  place in the next row only where the rows are alike, with as many cells. Music: the hover card's
  buttons, then its seek bar; the full view's track (seek bar, buttons) beside the queue or the
  playlists ("3 of 12"), whose tabs say which is shown ("Playlists, on"). Weather: the place, now
  (then its wind, rain, humidity, sun), the hours, the days ("3 of 7"). A part that's a stop itself
  is landed on first, before what it holds. All settings: the sections (one stop, ↑/↓ change it)
  beside the one open, each section's rows top to bottom, chips along a row or line to line.
  Python pills' cards too. Entering the full calendar lands on the day (it was the first week
  number). `navSection` is gone: panes side by side are `CardColumns`.
- **Mail filters** over the list of messages: All · Unread · Starred · With attachments (standard
  IMAP search, any server; in a Gmail search too); the Unread button left the top bar.
- **Mail after an update**: the mail process (it outlives the bar, to keep the password) noticed
  nothing when the bar was updated and went on with the old code; now it exits when its script
  changes and the bar starts the new one.
- **Notifications**: the heading and its buttons (Do not disturb, Clear all, now icons) in the
  card's top row, beside the box's tabs, as the other cards have them.
- **The installer on its own**: `install.sh` downloaded by itself (or piped: `curl … | bash`) fetches
  the rest: git if it's missing (with the system brought up to date), ostrobar cloned into
  `~/.config/quickshell/ostrobar` (or the one already there), then the installer there carries on with
  the same options, its questions read from the terminal. How-to: [install with only the
  installer](docs/how-to/install-with-only-the-installer.md) (and how to read it first).
- **cava along the expanded music player**: next to the music pill in its box, cava grows down
  the whole side of the expanded player, as wide as it is in the bar, its bars reaching out from
  the player's edge (on either side).
- **The phone's setup on a fresh install**: run from the text console (before the first login), it
  says that KDE Connect starts with the desktop and which command pairs the phone from there (it
  said the daemon doesn't answer, start it); in the desktop it starts KDE Connect itself if it
  isn't running.
- **Without ⚙, the config by hand**: when the settings pill isn't chosen, the installer says where
  the config is and that the bar follows each save, how to open it in your editor, and offers one
  when there's none (nano: simple; vim: powerful, to be learned).
- **Your settings in a folder of their own from the start**: the installer makes
  `~/.config/ostrobar/config.json` (empty: the defaults) even when nothing is chosen, and says to keep
  that folder in your dotfiles (GNU stow, a git repository) to back it up; a `config.json` still in
  the bar's folder is offered to move there.
- **Installing on a fresh Arch** (tried end to end in a new VM): the installer offers a full system
  update first when Arch's package lists are more than a day old (a fresh install's are as old as
  its medium; the mirrors had dropped a file, and every pill's packages failed with it); the guide
  and the README start with `sudo pacman -Syu --needed git`. No "file not found" warnings at the first
  start (the bar's state files are written then).
- **Mail with any server, not just Gmail**: a mail sent is saved under Sent (only Gmail files it
  by itself: elsewhere it was nowhere), and a search works (it used Gmail's own search words, which
  other servers don't have: now the standard IMAP search in the open folder, with the filters). The
  search field says "Gmail syntax" only on Gmail. Tested with a mail server of its own in the test VM
  (Dovecot, OpenSMTPD).
- **A timer survives a restart of the bar**: running (on to the same end) or paused; it was rung by
  its systemd timer but gone from the pill and the clock panel.
- **The keyboard and screen readers, the rest**: Super+B with a card or panel pinned open goes into
  it (it closed everything); after "All settings" the keyboard is in the panel (it rested on
  nothing); a pinned card doesn't take the keyboard from the navigation (a screen reader announced
  mail's search field); while a message loads the keyboard waits, not on the card's first stop;
  a field that takes the keyboard later (mail's reply) is followed into. Emoji have their names in
  your language (GTK 3's CLDR names), searched with the English ones.
- **Card or panel, your choice**: every pill that opens a card can open as a card (out of its box)
  or as a panel (below the bar): `{ "phone": { "opensAs": "card" } }` on its entry in the bar, or
  ⚙ All settings → Pills (its own way stays the default). Tried for every card pill both ways; the
  calendar and the launcher now also work as cards.
- **Cards stay on the screen**: a card that would reach past the screen's edge rests against it and
  grows the other way from there; its box and tabs stay where they are, partway along the card's
  top (the launcher's card, left of the middle, went off the left edge).
- **`tools/check-pill.py <pill>`**: how a pill does with the keyboard and a screen reader, on the
  running bar: every stop in its card and what's said, what Tab reaches, Esc back, what says nothing
  or only a sign; `--orca`: what Orca really says. For anyone making a pill (it reports, it isn't a
  rule); `docs/how-to/make-a-pill.md` says what comes for free from the elements and what only the
  pill can say. `ipc call bar navTo <pill>`: the keyboard straight to a pill.
- **Card headings in one place**: every card's title beside the box's tabs is centred on them, 16 px
  after them (they were at three heights and three distances); `CardHeading`, `CardHeaderRow`. In
  a panel (Phone, the mail client, All settings) on the panel's top row, 16 px in, the same look:
  each card's heading is right whichever way it's shown.
- **Pills even on both sides**: a pill's icon or text has as much room left as right (measured
  pixel by pixel, within 1 px). Its width was its content + 18 px whatever its inset (⏻: 12 left,
  6 right), and icons were measured by their advance, not by what they draw (`Glyph`). Calendar and
  clock each even (they were 10/6 and 6/10), music's cover and its text too. It holds for any text:
  icons, words, other scripts, emoji, fallback fonts (`InkText`; `Glyph` is it in the bar's font),
  and it's checked: `layout_test.py` (tabs draw with `Glyph`, nothing placed beside the tabs by
  hand), `glyphs.sh` (text measured as drawn), `padding.py` (each pill on screen), all three in
  `vm_features.sh`. The cards look exactly as before (compared pixel
  by pixel); the others keep moving by where things are until they're moved over.
- **Accessibility in the installer**: it asks whether you use accessibility aids (default no), then
  what you need: a screen reader (Orca at login and on Super+Alt+S, a terminal it can read: GNOME
  Terminal or Xfce Terminal, as GNOME Console is silent to Orca; Firefox),
  zoom (GNOME's keys), large text, high contrast, reduced motion, a large cursor, an on-screen keyboard
  (squeekboard). What's there already isn't asked about; `--undo` takes it back, the GNOME settings too.
  ⚙ All settings → **Accessibility** shows which are set up and opens the step in a terminal
  (`install.py --access`). Every question is on the prompt line, with what's chosen, for a screen
  reader. Settings: the section notes and the ⚙ card's "new apps" and "packages gone" texts are read;
  Look's sliders say what they set and their value in words ("Storlek, 125 procent"); a terminal
  opened from the ⚙ card gets the keyboard.
- **From a fresh Arch, by ear** (tested in a fresh VM): the installer sees a console screen reader
  (espeakup, brltty) and starts with it ticked; with a screen reader it offers espeakup, no SDDM (it
  can't be read) but logging in on the console, and says the keys to start from last.
  **Super+B** for the bar is now added by the installer, for everyone (it was only in the dotfiles).
- **The terminal the bar opens** is `$TERMINAL`, else the first one installed (it was kitty): the
  launcher's terminal apps, Update, the apps' set-up, your config in an editor. The updates pill's
  `terminal` setting is `""` by default (the bar's).
- Screen readers: buttons that do something (clear, restart, snooze, connect, Set up …) no longer say
  "off". Nothing in a card is silent any more: rows are read by what they show (mail, launcher,
  notifications, power, sound devices), icon buttons have names (mail, departures, mute, volume), and
  the system card is read out on ↓. The weather card is stepped through part by part: now, wind, rain,
  humidity, sun, the hours (one stop, ←/→ along them) and the days, in words ("0,5 millimeter",
  "2 meter per sekund från norr").
  The clipboard history can live in RAM (cliphist's `db-path` in /run/user/<id>, how-to); the
  Clipboard tab's thumbnails are kept there too, no longer in ~/.cache. The installer sets the clipboard history up when
  the launcher is on the bar: cliphist's watchers at login, the history in RAM, an old one on disk moved.
  The launcher's Clipboard tab hides entries that look like passwords, keys or tokens (copied from
  elsewhere than KeePassXC), on screen and to screen readers; Enter still copies them.
  Fields for secrets must be in password mode (`tools/test/secret_fields.py`); Orca then neither says
  nor logs what's typed.
  The music card reads its own tabs, queue and position ("Position 1:23 av 5:43"), not the pill's
  name; the timer's −5m says "5 min mindre"; a focused field isn't said twice.
- **Mail with the keyboard and a screen reader**: Enter on a message goes into it once it's loaded, on its
  header (subject, from, when, to); ↓ the reply buttons, then the text, read as plain text. The card's
  three columns (folders, messages, the message) keep ↑ / ↓ in their own.
- **Screen capture with a screen reader**: each tile says its shortcut ("Skärmbild: Område, Print").
- **Updates with a screen reader**: each update is a stop ("ripgrep, från 15.2.0-1 till 16.0.0-1"), and
  the refresh button says "Sök efter uppdateringar" (not to be mixed up with "Uppdatera", which installs).
- **Python pills with the keyboard and a screen reader**: every item is a stop and is read (a toggle on/off,
  a slider what it sets); `spoken=` gives an item its words, `pill.show(name=…)` the pill's name, and
  `pill.n()` the plural forms, with the bar's rules (`plural_test.py` keeps them the same). Each language
  file names its decimal mark ("decimal").
- **Settings with the keyboard and a screen reader**: a theme is read before its variants, ↓ goes row by
  row (it skipped rows), All settings says its sections ("Utseende, avsnitt 2 av 9"), Esc in a section
  goes back to the list of sections (it closed the panel); with Super+B too.
- **Departures with a screen reader**: the stop, each departure ("40 mot Tumba, om 8 minuter, 20:41,
  gå om 3 minuter", or "hinns inte") and each trip are stops of their own; the pill says the next one in
  words; a reminder button says which departure; Enter on a destination goes to its first trip.
- **Plural forms** in the language files (`L.n`): "om 1 minut" / "om 6 minuter" from one entry, with each
  language's own forms (Polish three, Japanese one); `lang-check.py` checks them.
- **Keyboard navigation (Super+B)**: Enter uses an element and stays, like Space (it closed the card:
  Enter on a mail opened nothing, a chip on the departure board closed it). Button pills (workspaces,
  the music client, the tray, the lock keys) can be reached and pressed. A window opened from the bar
  gets the keyboard (it went back to the window before). It starts where you left off, not always at the left end
  (`keyboardStart`: an end, the middle or a pill; All settings → Bar).
- **Input methods** (fcitx5, IBus): the bar's fields compose Japanese, Chinese, Korean … (にほん → 日本).
  The installer connects an installed one to the apps and the bar (`QT_IM_MODULES`, started at login),
  and Japanese brings fcitx5 with mozc along. With one, the bar takes no focus grab (it stops the input
  method), cards close on a click elsewhere all the same. Tested in the VM.
- **Calendar events**: a click (or Enter) opens an event in full, with Edit (changed in place, in its
  calendar) and Delete (asks first); Google's events too. Keys much as Google Calendar's: c new
  event, e edit, Delete, d / w day / week view, p / n previous / next, ? lists them.
- **Screen readers**: every pill, button and field tells a screen reader (Orca) what it is, in the
  bar's language; `tools/test/a11y_tree.py` shows what it gets. Hidden cards stay out of
  it: Orca hears only the pills and the open card. With the keyboard (Super+B) Orca says where you are at
  each step. The calendar's days are a grid: the arrows move a day or a week, Home/End and PgUp/PgDn
  too, and each day is read in full (date, today, holidays, how many events); ←/→ in the open
  calendar now move a day, not a month (PgUp/PgDn do that). Enter on a day goes to its events, read one by
  one, and Tab goes through the new-event form in order. [Make the bar easier to see and
  use](docs/how-to/accessibility.md) gathers all of it.
- The phone's "new message" field showed "+Theme.px(46)" in its example number since the last
  release's size change; fixed.
- **Standard sizes**: gaps, margins, controls, cards and text all come in steps from the theme (a
  4 px unit, a 200 px column, named text sizes), and **Size** (All settings → Look, 75–200 %) makes
  the whole bar bigger or smaller. Some cards changed a little to fit the steps (most are 400 wide).
- **Readable text**: `"contrast": "readable"` (All settings → Look) makes every text colour that reads
  under WCAG AA (4.5:1) on the bar just dark or light enough, keeping its hue; and a **High contrast**
  theme, dark and light, at 7:1 (AAA). `tools/contrast.py` measures every theme.
- **Reduce motion**: `"reduceMotion": true` (All settings → Look → Motion): no animation, and nothing
  blinks, breathes, scrolls or bounces by itself.
- **Not by colour alone**: a paused timer shows ⏸, a snoozed alarm its snooze sign, a failed update
  check ⚠, and holidays in the calendar are underlined, besides their colours.
- **All settings**: a big panel from ⚙ (**All settings →**, or `ipc call settings open`) with every
  section down the left: theme, look and bar as in the card, plus **Date and time** and **Units**,
  which until now were in the config file only, and **Pills**: each pill's settings with their help (listed values as chips; a setting that only applies with another's value, like the weather's Open-Meteo `model`, shows only then: `"shownWhen"` in a pill's `<Name>Config.json`), **Apps in the theme**: the installed apps that follow the theme, on or off, **Rules** (a card per rule) and **Wallpaper** (your pictures per theme). The ⚙ card is now the quick one: the themes and the rules switch.
- **°C or °F**: `"units": { "temperature": "fahrenheit" }` in your config, for the weather and the
  system pill; by default it follows the language's region. A pill can have its own.
- **Dates and times your way**: `"dateTime"` in your config sets a 12- or 24-hour clock, the date
  format (presets or your own pattern), the week's first day and week numbers, for every pill; by
  default they follow the language. A pill can have its own (`{ "clock": { "dateTime": … } }`).
  The calendar starts its weeks on that day, with ISO or US week numbers.
- **The docs, reorganised** ([Diátaxis](https://diataxis.fr)): tutorials in `docs/tutorials/` (getting started,
  your first pill), how-to guides in `docs/how-to/` (one task each), concepts and the architecture in
  `docs/explanation/`, the reference in `docs/reference/` (config, commands, keys, requirements, the framework, theme
  files, memory and CPU), and a README in every pill's folder. `docs/guide.md` and `docs/building.md`
  are gone: their text is in those. `tools/docs.py` writes the parts that come from the bar's own
  files; `tools/test/links.py` checks every link.
- **The bar at the bottom**: `"barEdge": "bottom"`, or ⚙ "Bar position". Bars on both edges at once:
  `"bar": { "top": { … }, "bottom": { … } }`. Cards, panels and popups open away from the edge; on
  a bottom bar ↑ goes into a card. One monitor's bar elsewhere: `"monitors": { "DP-1": { "barEdge": "bottom" } }`.
- **For pill makers**: `CardPill { morph: true }` grows the card out of the pill alone, the way the
  music card does (the framework draws the pill, its colour and the text's timing; the view places
  itself from `tabRect` and `bodyRect`). `drawsPill`, `outlineLeft` / `outlineRight` and
  `MorphCard`'s `stage:` are gone.
- **More browsers** follow the theme: LibreWolf, Floorp and Waterfox (like Firefox; LibreWolf at its
  next start only, it has an autoconfig of its own), and Chrome, Brave and Edge (like Chromium: their
  GTK mode). `tools/check.py` no longer asks for a browser (or Thunderbird) you don't have.
- **qutebrowser** follows the theme live (its `config.py` sources the bar's file; the install helper
  adds the lines).
- **Install helper**: `./install.sh --apps [APP …]` hooks up only the apps that follow the theme (an
  app installed later), without the rest; a pill that's set up already (calendar, mail …) is only
  offered again, not set up anew; it says "update" for a config you have; the apps the bar themes
  by itself (the browsers, GTK …) are listed too; the browsers' autoconfig is only offered for the
  browsers in question, and says what an older version is. `ipc call theme apply` writes the apps'
  theme files again.
- **Your config follows what's installed**: after pacman installs an app the theme can reach, the
  bar asks once (Set up opens the install helper for it in a terminal, Leave it out, Not now); an
  app that's removed is taken out of `themeApps`; a pill whose package is removed is offered to be
  taken off the bar (or kept). ⚙ shows a dot and the same choices while something waits. The
  install helper writes only the apps that are installed into `themeApps`.
- **Changes to your config touch only that entry**: taking a pill off the bar or changing one app in
  `themeApps`, or a size or font in ⚙, leaves the rest of the file as you wrote it, comments too
  (docs/guide.md, "The config file").
- **Swedish**: a pill is a *piller* (ett piller, pillret, pillren).
- **Python pills**: toggles, sliders, clickable rows and scrolling lists on the card
  (`toggle`, `slider`, `row(…, action=…)`, `listing`); the example pill uses each.
- **Firefox** follows the theme, like Zen: at its next start, or at once with the autoconfig
  (`theming/apps/autoconfig`, now shared by Firefox and Zen; run its `install.sh` again with sudo, it
  takes the old Zen-only one out). Zen without the autoconfig now gets the colours at its next start too.
- **Zen** keeps its own look in a light / dark scheme the bar hasn't had a theme for yet (its colours
  were missing there before).

## 0.1.0 (2026-11-23)

The first version.

- **Pills** for workspaces, the window title, the Hyprland submap, Signal, music (any player, with
  cava's audio bars), the calendar (khal and vdirsyncer: CalDAV, Google or local), the clock (timers
  and alarms), mail (a full IMAP/SMTP client), notifications, your phone (KDE Connect), public
  transport departures (SL, Switzerland), the weather (SMHI, Open-Meteo, MET Norway, DWD, FMI),
  Bluetooth, sound, the tray, lock keys, the network, the system, updates, screen capture, settings,
  power and a launcher with apps, files, symbols, emoji and the clipboard history.
- **PillBoxes** group pills, in the left, centre or right of the bar; a pill gives way (shrinks or
  hides) when the bar gets crowded.
- **Themes**: seven families, most with light and dark variants, your own themes next to them, and
  the rest of the desktop in the same colours (GTK, Qt, the terminal, window borders, Zen, Chromium,
  Thunderbird, the lock screen, the wallpaper). Rules switch the theme, the night light and the
  wallpaper by the clock or the sun.
- **Settings** in the ⚙ card: the theme, the language (English, Swedish), sizes, the background's
  opacity and the fonts. Your choices are kept in `~/.config/ostrobar/config.json`, checked when the
  bar loads (a broken file falls back to the last good one).
- **Your own pills** in `~/.config/ostrobar/pills`, next to the built-in ones.
- **Keyboard**: Super+B moves through the bar and its cards.
- **The installer** (`install.sh`): Hyprland 0.57 or later, Quickshell 0.3.2 or later, the packages
  each chosen pill needs, the pills' own setups (accounts and passwords go to your keyring), and
  `--undo` for everything it changed.
