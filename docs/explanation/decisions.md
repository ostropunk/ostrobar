# Decisions

The choices that shape ostrobar, each with why, so they aren't argued again by accident. A new
lasting decision gets a line here when it's made; the rules that follow are in
[developing.md](../developing.md#the-rules).

What the QML bar decided still holds where nothing here says otherwise:
[its decisions](https://github.com/ostropunk/ostrobar/blob/main/docs/explanation/decisions.md).

## What changes from the QML bar

- **It took over from the QML bar, name and all** (2026-12-20): it reads the same `config.json`, themes, languages and `keys.json`, and has the
  same command and folders, so the apps' configs that read the theme from there need no change. The move was made once, by hand, for its only
  user: nothing in the bar or the set-up handles a QML bar any more. While this one was made it was called ostrobar-rs, with a state folder of its own.
- **Every pill is a program of its own** (2026-12-16), in any language. A pill that crashes, hangs or
  eats memory then harms only itself. Pills written in QML can't run here, and there's no hot reload: a
  changed pill is started again, alone.
- **Ours use the same API as everyone's** (2026-12-16). They're the showcase, and what they lack others
  lack too.
- **GTK 4 draws the bar** (2026-12-16), picked by trying: GTK 4 and egui drew the same recorded box, and
  both passed (Orca, an input method, silent passwords, focus, NVIDIA). To the eye they were hardly told
  apart. egui was lighter and quicker to open a card the first time, but the layer window, the
  clipboard, pointer shapes, finding fonts and parts of the keyboard's and the screen reader's way would
  have been ours to write and keep, and would have eaten into that. The protocol and the pills know
  nothing of GTK, so the choice touches only the bar.

## Pills as programs

- **A pill is a folder with its program in it** (2026-12-16): the file `pill`, in `~/.config/ostrobar/pills/<name>/`
  or the bar's own `pills/<name>/`, the user's first. The bar's own are built together, so theirs may be
  `ostrobar-<name>` beside the bar's program instead.
- **An instance is a set of settings** (2026-12-16), not a place: the same entry on two screens is one, and what
  it shows is the same on both. A second entry with other settings is `<name> 2`, and so on, in the order
  of the config.
- **A pill that isn't made for this bar yet shows its name, faint** (2026-12-16): its place in the bar is seen, and why
  it's empty. One that isn't there at all is left out, and the ⚠ box says so.
- **A systemd scope per pill** (2026-12-16): its limits hold for all it starts, all of that ends with it, and a bar
  that crashed leaves nothing behind (the next one ends it). Without systemd the pills run all the same, unlimited.
- **A pill that crashes is started again, but not for ever** (2026-12-16). The QML bar went on once a minute; here it stays
  stopped after five in a row, so a broken one doesn't blink all day, and its card has a button that starts it.
- **A pill is asked whether it's there once a minute, and when it's clicked** (2026-12-16): that's when it matters, and
  asking often would wake them all for nothing. One that only prints lines (the simple form) can't be asked.
- **In the simple form each entry is a program of its own** (2026-12-16): it gets one entry's settings when it starts, as it
  always has, so `pill.py`s made for the QML bar run unchanged.
- **The files that come with the bar** (2026-12-16) are in `share/ostrobar` beside the `bin` its program is in, or
  in the folder it was built in, or where `OSTROBAR_SHIPPED` says.
- **A pill is told when nobody can see it** (2026-12-17): the user is away (`"awayAfter"`), or there's no room for its tab. The bar works it
  out once for all. A tab with nothing in it counts as seen, as it may be waiting for what it's to show.

## Cards

- **The bar's window covers the screen, all the time** (2026-12-16), and clicks go through it where there's nothing of
  the bar's. Growing it with each card was tried: Hyprland squeezes the whole bar for a moment along the top, and
  moves it along the bottom and the right. It costs graphics memory, not the bar's own.
- **While a card is pinned, the pointer is the bar's everywhere** (2026-12-16). Else the window it passes over takes the
  keyboard, and the card would close. A click elsewhere closes the card and does nothing more, as with a menu. The QML
  bar used a grab only Hyprland has; this works in any compositor.
- **A window that opens elsewhere doesn't close a pinned card** (2026-12-18): Hyprland gives the keyboard back to the window that had it
  then, which looks like the user going there. Told apart by the compositor's own events (a window opened, then the same one as before is
  active), and the keyboard is taken again. Never in any other case: a launcher or a lock screen takes it without such an event.
- **What opens is built while the pointer rests** (2026-12-16), in the moment before it opens, so it doesn't stutter.
- **A new version of a view changes the widgets that are there** (2026-12-16): what's typed, a slider on its way, the
  keyboard's place and how far it's scrolled are the user's, not the pill's.
- **The bar's own cards are views like a pill's** (2026-12-16): the ⚠ box and a stopped pill's card are drawn by the
  same code, so they can't lag behind.

## Too little room

- **What gives way is reckoned, not tried** (2026-12-16). The QML bar took a step, waited for the bar to settle and looked again,
  and needed safeguards against going back and forth. Here each tab's length is known in full and short beforehand,
  so the fewest steps that make room are taken at once, and taken back with 24 px to spare.
- **A pill marks what goes first in its tab** (2026-12-16): `"extra": true` on a part. So the short form needs no second view,
  and the bar needn't ask the pill for it.
- **Yours is the order** (2026-12-16), as before: `"giveWay"`, with the optional pills before it. Only when it runs out do more boxes
  move by themselves, and never a row's outermost or the ⚠.
- **A side bar's pill folds out over the screen** (2026-12-16), as before, and its card opens from the part that's folded out. One
  whose tab says it all doesn't fold out: its card opens from the tab.

## The keyboard

- **The keyboard follows a part by its `id`** (2026-12-18): when a pill moves it, the next press would else be for another.
  Lists don't move by themselves while they're open; this is for when one does.
- **It's GTK's own focus that moves** (2026-12-16), not a mark of ours: a screen reader, an input method and the
  fields themselves follow by themselves. The QML bar had to say everything aloud itself.
- **The arrows go by how a card is built** (2026-12-16), as in the QML bar. GTK's own go by distance, so ↑ from a list led to
  whatever button was over its middle. Tab goes as it's read.
- **Text is a stop too** (2026-12-16): else a screen reader passes by it, and a long list without buttons can't be
  scrolled. Opened with the mouse, a card starts at its first field or button.
- **↓ opens a card pinned, like Enter** (2026-12-16). In the QML bar it went into the hovered card, which may show less than
  the one a click opens.
- **`keys.json` has only what the user changed** (2026-12-19): the QML bar made it with every action in it, and added those of an update. Here
  an action that isn't in it has the keys it comes with. Both bars can read the same file.
- **The bar knows its shortcuts by their description** (2026-12-19): Hyprland lists them with it. So a key that's bound elsewhere is never bound
  twice, also when a file the bar doesn't read has it.

## From outside, and from pill to pill

- **Commands are a method on the session bus** (2026-12-16): they get an answer, and there's no socket of ours to look
  after. The command is the bar's own program, so there's nothing more to install.
- **The bar routes what pills send, and never reads it** (2026-12-16), as in the QML bar. New is that everyone's a program:
  each may stop or fall silent, so everything asked has a time limit, and failing is an answer too.
- **A receiver is named after its pill** (2026-12-16), and one that calls itself another's is refused: else a mistake in one
  pill would take what's meant for another.
- **What comes from outside is shown, never acted on** (2026-12-16): only a pill that says it just shows such things gets it
  unasked. Else you choose.
- **A theme or language set by a command holds until the config says another** (2026-12-16), over restarts too: it's kept in
  the bar's own state, never written into your config.

## Settings

- **⚙ is a pill like any other** (2026-12-16): what it knows and changes goes through `manage`, which any pill may use that says it
  manages the bar. So others can make their own, and the protocol is shown to be enough.
- **The bar decides what may be written** (2026-12-16): only settings it has, each of its own kind and within its range.
- **A slider tells its value when it's let go** (2026-12-16): what it changes may be the whole bar, and the card it's in with it.
  One that's `live` (2026-12-18) tells it all the way: a volume is heard as it's set.
- **A pill's settings open under its name** (2026-12-16): one at a time, so the page stays short with many pills.
- **A value that's the default isn't written** (2026-12-16): the config has only what's the user's own.
- **A time field tells its time when it's left too** (2026-12-16): the button that uses it is the next thing pressed, and what was
  typed would be lost.
- **An open list starts on what's chosen** (2026-12-16): GTK puts the keyboard on the first entry the first time, so one ↓ went
  to the wrong one.
- **What the language has leaves nothing in the config** (2026-12-16): chosen in ⚙ (it has a star), it's taken out, and follows
  when the language is changed.
- **A page comes with its function** (2026-12-16): dates with the clock, units with the weather, never an empty one before.
- **⚙ works out a theme's colours, the bar only wears and keeps them** (2026-12-19): `preview` and `saveTheme` take any colours, so another
  pill can make themes its own way. The bar checks the names and the colours, never how they go together.
- **The apps follow once a theme's changes rest** (2026-12-19): a slider on its way gives many themes a second, and each would be written for every app.

## The clock

- **The pill rings, and a systemd timer for the same end stands behind it** (2026-12-16): the timer asks the bar first, and rings by
  itself only when there's no answer. So it's on the second while the bar runs, and never silent when it doesn't.
- **A pill waits by the computer's clock** (2026-12-16), not by how long it has waited: asleep, or with the clock set, it wakes
  and looks again. The QML bar's clock could be up to a minute behind after a sleep.
- **A click elsewhere doesn't silence what rings** (2026-12-16), nor does Esc: its panel opens by itself, maybe right under
  a click meant for something else. Its tab and its buttons do, so `closed` says when it was the tab.
- **One answer is for all that rings** (2026-12-16): the timer and an alarm, or two alarms, at once. Nobody should have to find
  out which of them still makes the noise.
- **A missed alarm is told of, not rung** (2026-12-16): ten minutes late it wakes nobody, and may ring in a meeting.
- **An alarm remembers what others call it** (2026-12-16): an event sent again moves its alarm. The QML bar kept a list beside
  the alarms for that, and the two could disagree.
- **All digits are as wide** (2026-12-16), in every pill, where the font can: a number that changes moves nothing beside it.

## The weather, and where you are

- **The bar reads your place, and tells only the pills that say they need it** (2026-12-17): the keyring is asked once, not by each
  pill, and the bar knows which pills that is, so ⚙ can show it. A pill that hasn't said it needs it isn't told.
- **Your home is rounded in one spot** (2026-12-17), before any pill sees it, with `"roundHome"`. No pill can forget to. A place
  one pill gives another is rounded the same way. When home can't
  be read, the place is rounded whatever it is, as it may be home.
- **A place that can't be read is said to be that** (2026-12-17): the QML bar showed Stockholm's weather then. Opening the card tries
  again.
- **Coordinates are never logged, nor on a command line** (2026-12-17), where every program of yours could read them. (But for `location set`,
  which you type yourself.)
- **⚙ isn't told where you are** (2026-12-17): only whether there's a place, and where it's kept. Any pill may say that it manages the bar,
  so what that gives can't hold your home.
- **A place is chosen in the weather's card** (2026-12-17), not in a terminal script. A pill may therefore move the bar, but only one that is
  told its location, and once per use of its card. A faulty pill can't move it by itself.
- **A forecast is fetched before anything is saved** (2026-12-17): the service may not cover the place, or may be down.
- **MET Norway's contact is set in the card and kept in the keyring** (2026-12-17): it may be a mail address, and `config.json` is often
  public. ⚙ doesn't show settings listed in `"secrets"`.
- **Places are searched for on Enter** (2026-12-17), not while typing: one request per search.
- **A keyring that stays locked means nothing's changed** (2026-12-17). The QML bar wrote the place into `config.json` as text then, and
  many keep that file in a public repository. Only with no keyring at all is it written there, and you're told.
- **Places in `config.json` go into the keyring when you say so** (2026-12-17), in ⚙. The QML bar moved them at its start.
- **An open card releases the keyboard and the pointer while a locked keyring is waited for** (2026-12-17): the keyring's password window
  can't be used otherwise. Opening something on the bar meanwhile takes them back.
- **What's taken out of the keyring is looked for again** (2026-12-17): `secret-tool clear` leaves what's locked and says nothing, and
  "forgotten" has to be true.
- **What a pill keeps about you is in its `<Name>Config.json`** (2026-12-17), by a text's key: ⚙ shows it in your language before the pill
  has even started.
- **The weather is asked for by `curl`** (2026-12-17): the system's own certificates and fixes, no library for it in the pills, and a
  test can stand in for it.
- **A service that says no is left in peace for half an hour** (2026-12-17). One that doesn't answer is tried again after 1 minute, then
  2, 4, 8 and 16: the network is often a little late after a start.
- **The forecast of a place you've left is deleted** (2026-12-17), and other pills that ask about the weather aren't told where it is.
- **A container that's one thing is read as one** (2026-12-17): an hour is a time, an icon and a temperature to the eye, and one
  sentence to the ear.

## The map

- **The standard layer is drawn here, in the theme's colours** (2026-12-20, the user's choice): OpenFreeMap's data, read and drawn by the pill. The QML bar
  had MapLibre for it, a large C++ library. Two files do it: `mvt.rs` reads the data, `themed.rs` has a table of what's drawn and how.
- **The names are text, laid over the rest** (2026-12-20): upright, sharp at every zoom, over the route too. They're placed once for a zoom,
  on the world and not on what's seen of it, so none comes and goes while the map is moved.
- **What's drawn differs in brightness, not only in hue** (2026-12-20): water, parks and roads are told apart without telling red from green.

## The sound

- **PipeWire is asked by its own tools** (2026-12-18): `pw-dump` tells each change by itself. A library of its own would need C headers
  and a C compiler for every build of the bar.
- **A volume is set with `pw-cli`, not `wpctl`** (2026-12-18): `wpctl` gives every channel the same volume, and the balance is lost.
- **What was just asked for is what's shown** (2026-12-18), for 0.3 s: PipeWire's answers to a slider on its way come late, and it
  would jump back.
- **The bar decides when a level shows on the screen** (2026-12-18): the pill tells of every change, and only the bar knows whether it's seen.
  A maximised window leaves the bar in view, so nothing shows; the QML bar showed it there too.

## The system's services

- **D-Bus through GIO** (2026-12-18): the bar has it already by way of GTK, so it's no new dependency. Only the pills that use it load it.
- **The network in words is a card** (2026-12-18): the QML bar widened the pill under the pointer, which moved its neighbours.
- **Without NetworkManager there's no network pill** (2026-12-18): the QML bar said "checking…" for ever.

## The music

- **The track is any player's, the queue is MPD's** (2026-12-19): MPRIS has no queue that players agree on. MPD is asked itself, over its socket, and
  tells each change (`idle`), so nothing is polled.
- **A card can grow out of its pill alone** (2026-12-19), with `grown`: the player is its pill, opened. Only at the end of a box, where nothing's in its
  way; elsewhere it's as any card.
- **The sound's bars are numbers, not pixels** (2026-12-19): the plan had `cava` as the first `surface`. A dozen numbers a frame are less to send, sharp at
  every scale, and the bar can place them beside an open card without the pill knowing of it.
- **The bar counts a track's seconds** (2026-12-19): a pill says where it was and that it runs, and sends nothing while it plays.
- **The buttons are over the time, in both cards** (2026-12-19, the user's wish). The QML bar had them under it in the player.

## The compositor

- **Pills ask the compositor themselves, through one crate** (2026-12-18): `crates/compositor` says what the bar and
  the pills need (screens, workspaces, windows, the mode, commands) the same for every compositor, with an adapter for
  each. The protocol has none of it: a pill that needs more (a window's icon) changes itself and the crate, never the
  bar. Each such pill has a connection of its own, which costs next to nothing. Another compositor is another adapter,
  and those pills built again. What only some compositors have is optional (special workspaces, a mode).
- **A pill may have several tabs** (2026-12-18): `tabs` lists an entry's, each with its own cards. The workspaces
  needed it (a tab and a card each, as in the QML bar), and the tray will. A tab whose root is a `press` keeps its click
  for the pill, and its `wheel` too: its card then opens on hover.

- **Popups are the bar's, for any pill** (2026-12-18): a pill says what there is, the bar where and for how long (`popups`), so they look
  the same, keep clear of the cards and are said by a screen reader. Which show and which wait is the pill's to say. One with a field
  to write in has the keyboard until a click elsewhere, which a clear window under it takes: the compositor says nothing of it.

- **The bridge has one size of curve** (2026-12-19, the user's drawing): as high at the tab as at the card, so it's narrowest halfway;
  at the card it reaches twice as far out and flows into the edge. Where the tab is at its box's end, the box's side flows on down into it. At a corner of the screen, with no room
  for that curve, the card's side starts at the neck and goes straight on from it. Cards and panels have the boxes' corners, and an open panel's border goes around the bridge and the box too. The QML bar
  had two (`flareTop`, `flareBottom`).

- **A field picks in a list without leaving it** (2026-12-18): the keyboard stays in the text and the bar moves in the list, so each key is drawn at
  once, whatever the pill is doing, and a screen reader is told where it is. The list's widgets are made only for what's seen: 1500 emoji
  are one element. What's on is the bar's to know; the pill is told.

- **Windows' pictures by Wayland's own protocols** (2026-12-18), not Hyprland's: another compositor only has to say which window is
  which. The pill takes them on a connection of its own, so a window that closes that moment breaks nothing else (in the QML bar it
  ended the bar's). They're files in the session's runtime folder (memory), deleted when the card closes: the bar needs no new way to get a
  picture.

## The apps' icons

- **The bar finds an app's icon, the pill names the app** (2026-12-18): the size, the scale and the icon theme are the bar's to know,
  and a pill in any language gets it. The icons are the desktop's, GTK's icon theme, not the bar's theme's: an app
  looks as it does everywhere else.

## The user's files

- **The QML bar's files, copied as they are** (2026-12-16): `config.default.json`, `themes/` and `languages/`.
  The user's `config.json` and themes are read where they are, so both bars look the same from one config.
- **Your config is changed as text** (2026-12-16): one value, and everything else as you wrote it, also comments inside a
  pill's settings. The change is made to the file as it is at that moment, and checked: if the result would say anything else than
  what was to change, or the file can't be read, nothing is written.
- **What's open stays open when the config changes** (2026-12-16), if its pill is still there: it may be that card that changed
  it. Only another look (a theme) makes it anew, with the keyboard in the same place.
- **A pill may change its own entry, and only settings it has** (2026-12-16). A second entry of the same pill isn't touched.
- **One place for the user's config** (2026-12-16): `~/.config/ostrobar/config.json`. The QML bar also takes
  one in its own folder; this bar has no folder of the user's to put it in.
- **A theme inherits all the way down** (2026-12-16): one that inherits another gets what that one inherits
  too. The QML bar stops after one step, so such a theme lost its icons there.

## Installing it

- **Packages for pacman** (2026-12-19), not a git folder in the home: files are root's, updates come with the system's, and removing
  it leaves nothing behind.
- **A package for each pill** (2026-12-19), with what that pill needs, so nobody gets a mail client's packages for a clock. The cost:
  adding a pill asks for the password. ⚙ is in the bar's own package, as the others are added from it.
- **The set-up runs in the terminal** (2026-12-19), as the user, and is a program of its own without GTK: it works before there's a desktop, and
  with a console screen reader. Each question says again what's chosen, as a reader reads that line.
- **The set-up writes down each change before it's made** (2026-12-19), with a copy of the file, so a run that's stopped half-way can be
  taken back too. Only its own changes are: what the user has written since stays.
- **The bar doesn't look for updates of itself** (2026-12-20): pacman has them, with the rest of the system. Its own program replaced, it starts again
  once pacman is done: the pills' programs are new too, and speak to the bar they came with.
- **What's new is told from the changelog** (2026-12-20): `CHANGELOG.md` comes with the bar, which keeps the one it last started with. The entries
  that came since are listed in the notification, and its button opens them. No version numbers are compared, so a build from a checkout does too.
- **A pill's own set-up is its own program's** (2026-12-20), run in the terminal by the set-up, as `install.sh` is for what needs root: any pill
  can have one, and the set-up knows nothing of calendars or phones.
- **The PKGBUILD is made from the pills' configs** (2026-12-19): what a pill needs is said in one place, and a test compares them.

## The protocol

- **One JSON object a line, over stdin and stdout** (2026-12-16): any language can do it without a
  library, it can be read and recorded as it is, and it ends when the process does.
- **One process per pill, however many screens it's on** (2026-12-16): its data, timers and logic are
  there once. The bar says which screen something happened on, and each can show its own thing.
- **The bar draws, the pill says what** (2026-12-16): theme, keyboard and screen reader come free, and
  look the same everywhere. For what elements can't show there's a drawing (shapes the bar draws), and for
  what shapes can't, the pill's own pixels.
- **The theme's rules are in the API** (2026-12-16): colours are roles, gaps are steps. A colour that
  belongs to the data is said to be one (`{"data": "#1c6bba"}`), so a fixed colour is never a slip.
- **Refused or reported** (2026-12-16): a view that can't be drawn right (too big, an id there twice, a
  fixed colour) is refused and the last good one stays. What only a screen reader would miss is
  reported to its maker and shown: nobody else's pill is refused for it. An unknown colour's name is
  reported too, as it may be a newer theme's.
- **An update is all or nothing** (2026-12-16), and the whole view is checked after it: parts that are
  fine one by one can be too much, or clash, together.
- **What's unknown is passed by** (2026-12-16): a newer pill on an older bar loses the part the bar
  doesn't know, not its view.
- **The old `pill.py` form stays** (2026-12-16) as the simple form, read as leniently as before. A pill
  says it speaks the full API with `"api": 1` in its `<Name>Config.json`.
- **Safeguards are against faults, not against a hostile program** (2026-12-16): a pill runs as you.
  `manages` is said so you can be told, not to stop anyone.
- **One `unsafe` call: `malloc_trim`** (2026-12-20), after a card has closed. The C library keeps what's free for the next time: the map's pill held 38 to
  55 MB with 14 in use, and holds 12 to 15 with it. It takes a number and touches only free memory. Nothing else is let through.
- **A pill with a password keeps its memory to itself** (2026-12-19): `ostrobar_pill::private()`, before it has one. Encrypting
  it there would gain nothing: the key would be beside it. The desktop's portals refuse such a program, so files are chosen by the same
  program started once more, without the password.
- **Others' drawings and pictures aren't in the repo** (2026-12-19): Bibata's cursor and the themes' paintings are fetched when they're first
  used, and kept. The repo stays small and under one licence. A local copy always goes first, so an install package can bring them along.
- **A bar started at login says what it says to the system's journal** (2026-12-20): Hyprland gives what it starts /dev/null as stderr, so
  a panic, GTK's warnings and the pills' faults were lost. The bar puts the journal's stream there, and only there: a terminal or a file stays.
- **Passwords never go through Share** (2026-12-19): not encrypted, not at all. A pill that needs one reads it from the keyring
  itself, so nothing on the way has to be trusted with it.
