# Decisions

This page explains the choices that shape ostrobar. It is for those who change the code, so that nobody undoes a choice without knowing the reason for it.

Add a new decision here when it is made: what was decided, when, and why. The rules that follow from them are in [developing](../developing.md#the-rules). The words
used here are explained [there too](../developing.md#how-it-fits-together).

## The foundations

- **Every pill is a program of its own** (2026-12-16), in any language. If a pill crashes, hangs or uses too much memory, only that pill suffers. A pill that has
  changed is restarted alone.
- **Our pills use the same protocol as everyone else's** (2026-12-16). They show what is possible. If ours lack something, so do others.
- **The bar is drawn with GTK 4** (2026-12-16). We tried both GTK 4 and egui with the same box. Both worked with screen readers, input methods and NVIDIA cards, and looked
  nearly the same. egui was lighter and opened the first card faster. But with egui we would have had to write a lot ourselves: the window on the desktop, the
  clipboard, finding fonts, and parts of the keyboard and screen reader support. The pills don't know about GTK, so this choice only affects the bar.

## Pills as programs

- **A pill is a folder with a program in it** (2026-12-16), called `pill`. The user's own folder is searched first, and then the bar's. The bar's own pills are built together and are
  called `ostrobar-<name>`, next to the bar's program.
- **An instance is a set of settings, not a place** (2026-12-16). The same pill on two screens is one instance and shows the same thing. If it has other settings in another place, that is a
  second instance, `<name> 2`.
- **A pill that isn't ready shows its name, faintly** (2026-12-16), so that you can see its place and why it is empty. A pill that doesn't exist is left out, and ⚠ says so.
- **Each pill runs in a systemd scope** (2026-12-16). Limits then apply to everything the pill starts, and all of it stops together with the pill. Without systemd, the
  pills run without limits.
- **A pill that crashes is restarted, but not forever** (2026-12-16). After five crashes in a row it stays stopped, so that it doesn't blink all day. Its card has a button to start it.
- **A bar that crashes is restarted in the same way** (2026-12-29). A small program, `ostrobar-restarter`, starts the bar and waits for it to end. Nothing restarts the bar if you stop it or log
  out. We didn't use a systemd service. The bar must also work without systemd, and everyone would have had to change how their desktop starts it.
- **The bar checks that a pill answers once a minute, and when you click it** (2026-12-16). That is when it matters. Asking more often would wake every pill for nothing. Pills in
  the simple form can't be asked.
- **In the simple form, each entry in the settings is a program of its own** (2026-12-16). It gets its settings when it starts.
- **The files that come with the bar** (2026-12-16) are in `share/ostrobar` next to the program's `bin` folder. For a bar that you build yourself, they are in the folder it was built in. `OSTROBAR_SHIPPED` can name another place.
- **A pill is told when nobody can see it** (2026-12-17), because there is no room, and separately that the user is away (2026-12-25). The screen is usually still on then, so
  what is shown must stay right, and only the network can rest. The bar works this out once for all pills. A screen that is off to save power shows nothing, so a pill that is only
  on such screens is hidden. The compositor tells the bar about that (wlr-output-power-management). With a compositor that doesn't, every screen counts as on. So does a screen where somebody uses the bar, in case the compositor never says that it is on. A pill with nothing to show
  still counts as seen, since it may be waiting for something.

## Cards

- **The bar's window covers the whole screen all the time** (2026-12-16), and clicks pass through where the bar has nothing. We tried making the window larger when a card opens, but Hyprland
  then squeezed or moved the whole bar for a moment. The large window uses some graphics memory.
- **While a card is pinned, the bar has the mouse everywhere** (2026-12-16). Otherwise the window under the cursor would take the keyboard, and the card would close. A click outside closes
  the card and does nothing else, as in a menu. This works in any compositor.
- **A pinned card stays when a window opens elsewhere** (2026-12-18). Hyprland then gives the keyboard back to the last window, which looks the same as if the user had gone there. The bar can tell
  them apart from the compositor's events, and takes the keyboard back only in that case. A launcher or a lock screen can still take it.
- **A card is prepared while the cursor rests** (2026-12-16), just before it opens, so that it opens smoothly.
- **A new version of a view changes what is already there** (2026-12-16). What the user has typed, a slider being moved, the keyboard's place and the scrolling belong to the user and
  aren't lost.
- **What a pill doesn't accept goes back after three seconds** (2026-12-26). A switch shows what the user chose at once. A pill that can't do it often sends nothing, because its view is the same as before. So the bar
  looks by itself. A shorter time would make a slow switch go back and forth. A text that the user is writing is never changed.
- **The bar's own cards are made like a pill's** (2026-12-16), with the same code, so that they always work the same way.
- **The links in a text are created for screen readers before the text is shown** (2026-12-24). GTK 4.24.2 has a fault that can end the program. It happens when a text with a link had the keyboard and is then hidden, and a screen reader asks for all parts. While GTK registers the text it creates the parts for its links, and each of them registers the text once more. Only one of the two is removed. `tests/vm/mail.sh` checks for it. This can be
  removed when GTK has fixed it.

## Too little room

- **The bar calculates what has to give way** (2026-12-16). It knows how long each pill is in its full and short form. It can then take just the steps needed, all at once. It takes them back when there are 24
  pixels to spare.
- **A pill marks what can be left out** (2026-12-16), with `"extra": true`. It doesn't need a second view, and the bar doesn't have to ask.
- **The user decides the order** (2026-12-16), with `giveWay`. Optional pills go first. Only when that isn't enough does the bar move more boxes, and never the first or last in a row, or ⚠.
- **On a side bar, a pill folds out over the screen** (2026-12-16) and its card opens from there. If the bar already shows everything, the pill doesn't fold out.

## The keyboard

- **The keyboard follows a thing by its `id`** (2026-12-18). If a pill moves something, the next key press would otherwise land on something else. Lists don't move while open, so this
  is for the exceptions.
- **The bar uses GTK's own focus** (2026-12-16), not a mark of its own. Screen readers, input methods and text fields then follow by themselves.
- **Arrow keys follow how the card is built** (2026-12-16). GTK goes by distance, so ↑ from a list could end up on any button above it. Tab goes in reading order.
- **The keyboard also stops at plain text** (2026-12-16). Otherwise a screen reader would skip it, and a long text without buttons couldn't be scrolled. When you open a card with the
  mouse, the keyboard starts at the first field or button.
- **↓ opens the full card, as Enter does** (2026-12-16). The small card may show less.
- **`keys.json` only has what the user has changed** (2026-12-19). Everything else has its usual keys.
- **The bar recognises its shortcuts by their description** (2026-12-19), which Hyprland lists. The bar then never takes a key that is used for something else. That is true even if the key is set in a file that the bar doesn't read.

## Commands, and what pills send each other

- **Commands go through D-Bus** (2026-12-16). They get an answer, and we don't need a connection of our own to look after. The command is the bar's own program, so there is nothing more to install.
- **The bar passes on what pills send, without reading it** (2026-12-16). A pill may stop or not answer, so every question has a time limit, and "it failed" is also an answer.
- **A receiver is named after its pill** (2026-12-16). A pill can't use another's name, so a mistake can't take what is meant for someone else.
- **What is taken back waits for its receiver** (2026-12-26). If the receiver is starting again just then, it is told afterwards. Otherwise an alarm that the user has removed could still ring. The bar keeps at most 64
  for each sender, and only until the bar itself stops.
- **What comes from outside is shown, never acted on** (2026-12-16). Only a pill that says it just shows things gets them without asking. Otherwise the user chooses.
- **A theme or language set with a command lasts until the settings change** (2026-12-16), also after a restart. The bar remembers it by itself and never writes it to the user's settings.

## Settings

- **⚙ is a pill like any other** (2026-12-16). It uses `manage`, which any pill may use if it says so. Others can make their own, and it proves that the protocol is enough.
- **The bar decides what may be written** (2026-12-16): only settings that exist, of the right kind and within their limits.
- **A slider sends its value when you let go** (2026-12-16), since a change can redraw the whole bar. A slider marked `live` (2026-12-18) sends it all the time, so that you can hear the
  volume as you change it.
- **A pill's settings open one at a time** (2026-12-16), so that the page stays short.
- **Values that are the same as the usual ones aren't written** (2026-12-16). The settings file only has the user's own choices.
- **A time field also sends its time when you leave it** (2026-12-16). Otherwise it would be lost when you go on to press a button.
- **A drop-down list opens at the current choice** (2026-12-16). GTK starts at the top the first time, so ↓ went to the wrong one.
- **Choosing the language's usual format removes the setting** (2026-12-16). It then follows when the language changes.
- **A page in ⚙ is added together with what it controls** (2026-12-16), so there are never empty pages.
- **⚙ works out a theme's colours, and the bar only uses and saves them** (2026-12-19). Another pill can then make themes in its own way. The bar checks the names and the colours, but not
  whether they look good together.
- **Other apps change when a theme has settled** (2026-12-19). While a slider moves there are many themes a second, and each would be written for every app.
- **What captures leave out is one setting** (2026-12-25), `captures`, for the bar, the popups, single pills and apps. Pills and apps can only suggest that they are private. Without the plugin, one hidden pill can turn the whole
  screen black in every screenshot, and nobody should get that without having chosen it.
- **Captures show a copy of the bar without the hidden pills** (2026-12-26), if the plugin is loaded. [The copy](../developing/captures.md#a-copy-of-the-bar) lies under the bar all the time, because a bar that
  changes when a capture starts would be late, and would miss screenshots.
- **Without the plugin, the whole bar is hidden as long as one pill is** (2026-12-25). Hyprland can only hide a whole layer. Hiding too much is safe. There was a plan where the bar told a plugin which of its parts may be shown. It was stopped the same day, because it was too complicated for what it gave.
- **When a pill or an app is hidden, all notification popups are too** (2026-12-25). When an app is hidden, so is the bar. The user can choose to show them anyway. Hiding only Mail otherwise still showed the sender and the subject
  of each new mail. To tell by the sender's name which popup to hide isn't safe enough, since the name can be missing or late.
- **Hiding the prompter is a setting** (2026-12-25), done with Hyprland's rule as for the bar. A first version took pictures of the screen to check that nobody saw it. That was much code for a roundabout check, and it was taken away.
- **A layer whose name begins with `ostrobar-private` is hidden by its own program** (2026-12-25). The bar's rules in the file that Hyprland loads hide it too. The capture pill then knows that something is hidden, without knowing which programs there are.

## The clock

- **The pill rings, with a systemd timer as a backup** (2026-12-16). The timer asks the bar first, and rings only if it gets no answer. The alarm is exact while the bar runs, and never silent when it
  doesn't.
- **Pills go by the computer's clock** (2026-12-16), not by how long they have waited. After sleep, or if the clock is changed, they look again.
- **A click outside doesn't stop the ringing** (2026-12-16), and nor does Esc. The card opens by itself, perhaps just as you click on something else. The pill and its buttons stop it.
- **One answer stops everything that rings** (2026-12-16). Nobody should have to find out which alarm it was.
- **A missed alarm is only mentioned** (2026-12-16). Ten minutes late, it wakes nobody and may ring in a meeting.
- **An alarm remembers which event it came from** (2026-12-16). If the event is sent again, the alarm moves with it.
- **All digits are equally wide** (2026-12-16), if the font allows it, so that nothing moves when a number changes.

## The weather, and where you are

- **The bar reads your location and tells only the pills that need it** (2026-12-17). The keyring is asked once, and ⚙ can show which pills know.
- **An update doesn't ask the keyring again** (2026-12-22). The old bar gives the new one your location directly, never in a file or anywhere other programs can see it. If you're being asked to unlock the keyring, the update waits until you've answered. `ostrobar restart` does read the keyring again.
- **Your home is rounded in one place** (2026-12-17), before any pill sees it. No pill can forget to do it. If the bar can't tell whether a place is your home, it is rounded too.
- **If your location can't be read, the bar says so** (2026-12-17). Showing the weather for another place would be misleading. It tries again when you open the card, and as soon as the keyring is unlocked.
- **Coordinates are never logged or written on a command line** (2026-12-17), where other programs could read them. The exception is `location set`, which you type yourself.
- **⚙ isn't told where you are** (2026-12-17), only whether there is a place and where it is saved. Any pill can say that it manages the bar, so this must not reveal your home.
- **You choose your place in the weather card** (2026-12-17). A pill can change the bar's location only if it is told the location, and only once for each time you use its card. A faulty pill
  can't do it by itself.
- **The forecast is fetched before a new place is saved** (2026-12-17). The service may not cover it.
- **The contact for MET Norway is kept in the keyring** (2026-12-17). It can be a mail address, and many people share their `config.json`. ⚙ doesn't show settings listed under `"secrets"`.
- **Places are searched for when you press Enter** (2026-12-17), not while you type. That is one request for each search.
- **If the keyring stays locked, nothing changes** (2026-12-17). The place isn't written to `config.json` instead, since many people share that file. That only happens if there is no keyring at all, and
  you are told.
- **Places in `config.json` move to the keyring only when you ask for it** (2026-12-17).
- **An open card lets go of the keyboard and mouse while the keyring asks for your password** (2026-12-17). Otherwise you couldn't type it.
- **After deleting something from the keyring, the bar checks that it is gone** (2026-12-17). `secret-tool clear` skips what is locked without saying so.
- **What a pill saves about you is described in its `<Name>Config.json`** (2026-12-17). ⚙ can show it in your language before the pill has even started.
- **Pills use `curl` to fetch things** (2026-12-17). It uses the system's certificates and security updates, and tests can easily replace it.
- **A service that refuses is left alone for half an hour** (2026-12-17). One that doesn't answer is tried again after 1, 2, 4, 8 and 16 minutes. The network is often a little late after a start.
- **The forecast for a place you have left is deleted** (2026-12-17). Other pills that ask for the weather aren't told where it is.
- **A group that means one thing is read as one** (2026-12-17). An hour in the forecast is a time, an icon and a temperature to the eye, but one sentence to the ear.

## The map

- **The standard map is drawn by the pill, in the theme's colours** (2026-12-20, the user's choice). It uses data from OpenFreeMap. MapLibre could do it, but is a large C++ library. Two files are enough:
  `mvt.rs` reads the data and `themed.rs` says what is drawn and how.
- **Names are drawn on top of everything** (2026-12-20), upright and sharp at every zoom. They are placed once for each zoom level, so that none of them appear or disappear while you move the map.
- **Things on the map differ in brightness, not only in colour** (2026-12-20). Water, parks and roads can be told apart without telling red from green.

## Sound

- **The pill uses PipeWire's own tools** (2026-12-18). `pw-dump` reports each change by itself. A library would need a C compiler every time the bar is built.
- **The volume is set with `pw-cli`, not `wpctl`** (2026-12-18). `wpctl` makes all channels equally loud, and the balance is lost.
- **For 0.3 seconds, the pill shows what you asked for** (2026-12-18). PipeWire's answers come a little late, and the slider would jump back.
- **The bar decides when to show the volume on the screen** (2026-12-18). The pill reports every change, but only the bar knows whether it can be seen.

## System services

- **D-Bus goes through GIO** (2026-12-18). GTK already needs it, so nothing is added. Only pills that use it load it.
- **The network's state in words is a card** (2026-12-18). Making the pill wider would move its neighbours.
- **Without NetworkManager there is no network pill** (2026-12-18), as it would have nothing to show.

## Music

- **Any player can show its track, but only MPD its queue** (2026-12-19). Players don't agree on how to share a queue. MPD is asked directly, and reports changes by itself.
- **A card can grow out of a single pill** (2026-12-19), with `grown`. The player is its pill, opened. This only works at the end of a box, where nothing is in the way.
- **The sound bars are sent as numbers, not pictures** (2026-12-19). It is less to send and sharp at every size, and the bar can place them next to an open card.
- **The bar counts a track's seconds by itself** (2026-12-19). The pill says where the track was and that it is playing, and then doesn't have to send anything.
- **The buttons are above the time in both cards** (2026-12-19, the user's wish).

## The compositor

- **Pills ask the compositor themselves, through `crates/compositor`** (2026-12-18). It gives the same answers whatever the compositor, with an adapter for each. The protocol isn't involved, so a pill that
  needs something more doesn't require a change in the bar. What only some compositors have, such as special workspaces, is optional.
- **A pill can have several tabs** (2026-12-18), each with its own cards. The workspaces and the tray need it. A tab whose outermost element is a `press` handles its own clicks and wheel, and its card opens when the cursor
  rests on it.
- **Popups are drawn by the bar, for any pill** (2026-12-18). The pill says what to show, and the bar decides where and for how long. They look the same, don't cover the cards, and are read by a screen reader. A popup
  with a text field keeps the keyboard until you click elsewhere.
- **The bridge between the bar and a panel has one curve** (2026-12-19, the user's drawing). It is narrowest halfway, and flows into the panel's edge. At the end of a box or in the corner of the screen, the side
  goes straight down instead. An open panel's border goes round both the bridge and the box.
- **You can choose in a list while typing** (2026-12-18). The keyboard stays in the text field while the choice in the list moves, so it is quick and a screen reader follows. Only visible rows are created, so 1500
  emoji are one element.
- **Pictures of windows use Wayland's own protocols** (2026-12-18), so another compositor only has to say which window is which. The pill has its own connection for this, so a window that closes at the wrong moment doesn't
  disturb anything else. The pictures are kept in memory, and deleted when the card closes.

## App icons

- **The pill names the app, and the bar finds its icon** (2026-12-18). The bar knows the size and the icon theme, and pills in any language can use it. The icons come from the desktop's icon theme, so an app
  looks the same as everywhere else.

## The user's files

- **The settings file is changed as text** (2026-12-16). One value is changed, and the rest stays as the user wrote it, with comments. The bar then checks that the result means what it should. If not, nothing is
  written.
- **What is open stays open when the settings change** (2026-12-16), since that card may be what changed them.
- **A pill may change its own settings, but nothing else** (2026-12-16). If the pill is there twice, the other one isn't touched.
- **The user's settings are in one place** (2026-12-16): `~/.config/ostrobar/config.json`.
- **Themes inherit all the way** (2026-12-16). A theme also gets what its parent has inherited.

## Installation

- **Packages, not a folder in the user's home** (2026-12-19). Updates come with the system's, and nothing is left behind when the bar is removed.
- **One package for each pill** (2026-12-19), so that nobody has to install a mail program to get a clock. The price is that adding a pill asks for your password. ⚙ is included with the bar, as it is used to add the
  others.
- **The set-up runs in the terminal** (2026-12-19) and doesn't need GTK. It works before there is a desktop, and with a screen reader in the text console. Each question repeats what is chosen, as the reader reads
  only that line.
- **The set-up writes down each change before making it** (2026-12-19), with a copy of the file. A run that was interrupted can then also be taken back. What the user has changed since is left alone.
- **The bar doesn't look for its own updates** (2026-12-20). The package manager does. When the bar's program has been replaced, it waits until pacman is done and then restarts, since the pills are new too.
- **What is new comes from the changelog** (2026-12-20). The bar compares `CHANGELOG.md` with the one from its last start and shows the new entries. No version numbers are needed, so it also works when you build from the
  source.
- **A pill's own set-up is part of the pill** (2026-12-20). The bar's set-up only runs it, and knows nothing about calendars or phones.
- **The Arch package file is made from the pills' settings files** (2026-12-19). What a pill needs is written in one place, and a test checks that they agree.

## The protocol

- **One line of JSON for each message, over stdin and stdout** (2026-12-16). Any language can do it without a library, it can be read and recorded as it is, and it ends when the program does.
- **One program per pill, however many screens it is on** (2026-12-16). Its data and timers then exist only once. The bar says which screen something happened on.
- **The pill says what to show, and the bar draws it** (2026-12-16). Theme, keyboard and screen reader then work without any effort from the pill. If the elements aren't enough, a pill can send a drawing made of
  shapes, or its own picture.
- **Colours are names and spaces are steps** (2026-12-16). A fixed colour has to be marked as belonging to the data (`{"data": "#1c6bba"}`), so it is never there by mistake.
- **Serious faults are refused, and small ones reported** (2026-12-16). A view that can't be drawn correctly is refused, and the last good one stays. If only a screen reader would miss something, the view is
  shown and the fault is logged. So is an unknown colour, which may come from a newer theme.
- **An update is used completely or not at all** (2026-12-16), and the whole view is checked afterwards. Parts that are fine by themselves can clash.
- **Unknown things are skipped** (2026-12-16). A newer pill on an older bar loses the part that the bar doesn't know, not the whole view.
- **There is a simple form for small pills** (2026-12-16). It is forgiving: a missing field is fine. A pill that uses the full protocol says `"api": 1` in its `<Name>Config.json`.
- **The safeguards are against mistakes, not against hostile programs** (2026-12-16). A pill runs as you and can do what you can. `manages` is there so that you can be told, not to stop anyone.
- **There is one `unsafe` call, to `malloc_trim`** (2026-12-20), after a card closes. The C library otherwise keeps freed memory for later. The map used 38 to 55 MB with only 14 in use, and now uses 12 to 15. The call takes a
  number and only touches free memory. Code that is made from the description of a Wayland protocol has more of them.
- **The mail pill stops sending a password only when the server refuses it** (2026-12-25), after 8 times in a row. A server that is busy or hangs up says nothing about the password. The pill then goes on trying, and in the end only once an hour. All its connections share one count, so that no click sends a wrong password once more.
  Whatever goes wrong, it never logs in by itself more than 3 times in 30 seconds and 60 times in an hour. That limit is in the one place where all logins to the server are made.
- **A pill with a password protects its memory** (2026-12-19), with `ostrobar_pill::private()`, before it reads the password. Encrypting it there wouldn't help, as the key would be next to it. The desktop's file chooser
  refuses such a program, so the pill starts itself once more, without the password, to choose files.
- **Pictures made by others aren't in the source** (2026-12-19). The cursor's drawings and the themes' paintings are downloaded when first used. The source stays small and under one licence. A local copy is used
  first, so a package can include them.
- **A bar started at login writes to the system's journal** (2026-12-20). Hyprland throws away what its programs say, so faults were lost.
- **Passwords never go through the bar to another pill** (2026-12-19), not even encrypted. A pill that needs a password reads it from the keyring itself.
