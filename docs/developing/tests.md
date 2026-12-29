# Tests

There are two kinds: tests that run anywhere, and tests that need a running desktop.

**No test contacts a real service or uses real accounts.** They use stand-ins, which are small programs that answer instead of the real ones.

## Tests that run anywhere

```sh
cargo test                       # everything
cargo test -p ostrobar-weather   # one pill
```

Some of them guard the project's rules:

| Test | What it checks |
|---|---|
| `crates/core/tests/rules.rs` | No code depends on a pill, and the bar names no pill. Every text exists in every language. Every crate is in `THIRD-PARTY.md`. No name is too vague |
| `tests/documented.rs` in `crates/protocol` | Every example on [the protocol's page](../reference/protocol.md) is right, also on [the one about sharing](../reference/sharing.md), and nothing is left out |
| `tests/recordings.rs` | Recorded output from pills can be drawn without problems |

Tests whose names start with `fuzz` give a function thousands of broken inputs, to find what makes it crash or hang. Add one for everything that
reads what comes from outside, with `crates/fuzz`. They are quick, and use the same inputs each time. To look for more, let them run longer
with new inputs, here for ten minutes:

```sh
OSTROBAR_FUZZ_SECONDS=600 cargo test --release -p ostrobar-mail fuzz
```

If one fails, it says which file the input is in.

To try events in every order, such as clicks and answers that come late, use `explore` in the same crate. It finds every state that they can lead to.

Some tests start a D-Bus of their own with `dbus-daemon`, through `PrivateBus` in `crates/fuzz`. Nothing they do is seen on your desktop.

The install script has a test of its own. It uses a made-up package manager, so it installs nothing:

```sh
bash tests/install.sh
```

A few tests of the bar need a display, such as that typed text stays in its field. They get one of their own that isn't shown on your desktop, from
`gtk4-broadwayd`, which comes with GTK 4:

```sh
bash tests/fields.sh
```

The checks that the tests in `tests/vm` share also have a test. It makes sure that each of them fails when it should:

```sh
bash tests/vm/checks-test.sh
```

GitHub runs all of these for every push ([test.yml](../../.github/workflows/test.yml)).

## Tests in a running bar

These are in `tests/vm`. **Run them only in a virtual machine with Hyprland**, never on your own desktop: they stop the bar and move the mouse. You can send a change without having run them. Say so in the pull request.

```sh
bash tests/vm/weather.sh
```

Each check prints a line that starts with `ok` or `FAIL`. The last line says how many failed, and the script ends with an error if any did.
A warning or a crash in the bar's log is a failure too. If your test causes a warning on purpose, give `finish`, on its last line, a pattern
for it. First find out where the warning comes from, and write the reason in a comment above the line.

When a test ends, the bar and every program that the test has started are stopped, and its folder is removed. That is so also after an error, or if the test took too long. If a program can't be stopped, the test fails. What the test has changed in the desktop, such as a screen that it added, you put back
yourself: give those commands to `at_end`, near the top. Don't set a `trap` for `EXIT`, since that would replace all of this.

A test's pictures are in a folder with its name under `/tmp/shots` in the virtual machine, until the same test runs again.

A search that finds nothing proves nothing until it has found something: the text may be misspelled, or the bar may word it in another way now.
So use `expect_none` for what must not be there, and give it an example of what it looks for. For something that you count, also check that the
count isn't 0 when the thing is there. `checks-test.sh` tells you if you have forgotten.

Run the ones for what you have changed. If they still fail after a fix, also run those for what works together with it.

### The bar itself

| Test | What it tries |
|---|---|
| `bars.sh` | Screens, edges, clicks, changed files, starting and stopping a pill, and a bar that crashes |
| `cards.sh` | Opening, pinning, using and closing cards and panels, on every edge and two screens |
| `keys.sh` | Using the bar with the keyboard alone, and what a screen reader is told |
| `screen-reader.sh` | That pills are told when a screen reader runs. That the screen reader is told which pills open a card, and where in a list you are |
| `im.sh` | Typing Japanese in a card with the input method fcitx5 and mozc |
| `pinned-card-keyboard.sh` | When an open card keeps the keyboard, and when it gives it up |
| `narrow.sh` | What shrinks or moves on a narrow screen, the second row, and scrolling |
| `pill-visibility.sh` | That pills are told when nobody is watching |
| `icons.sh` | Apps' own icons in a tab and a card. Look at the picture |
| `modes.sh` | Modes, by window, key and command, and the notifications they hold back |
| `automations.sh` | What automations change and take back |
| `config.sh` | Changing settings while a card is open |
| `share.sh` | Commands, and pills that send things to each other |
| `services.sh` | Pills that run without being on the bar |
| `changes.sh` | What is open or on its way when a pill, its entry or its tab goes away |
| `bad.sh` | A pill that misbehaves. Only that pill may suffer. `bash tests/vm/bad.sh hang flood` runs only some of the cases |
| `live.sh` | Building, replacing, removing and adding a pill while the bar runs, and replacing the bar itself |

### Settings and installation

| Test | What it tries |
|---|---|
| `settings.sh` | ⚙ with keyboard and mouse, and what is written to the settings file |
| `settings-pills.sh` | The pills' settings in ⚙, using `sky`, a test pill with one of every kind |
| `settings-automations.sh` | Automations, wallpaper, cursor and fonts in ⚙ |
| `keymap.sh` | Changing shortcuts in ⚙, and the bar's shortcuts in Hyprland |
| `apps.sh` | Themed apps, accessibility and captures in ⚙, and a picture from another pill as wallpaper |
| `editor.sh` | The theme editor |
| `dates.sh` | Date and time in ⚙, and that the clock follows |
| `prompter.sh` | The prompter: its keys and commands, the setting that hides it in captures, and what it costs |
| `packages.sh` | Building and installing the packages, and running the set-up. `answer_questions.py` answers its questions |
| `theming.sh` | The files written for other apps |

### Your place and the keyring

| Test | What it tries |
|---|---|
| `bar-and-home-place.sh` | The bar's location and your home |
| `weather-setup.sh` | Changing place and service in the weather card, with the keyring open, locked and missing |
| `keyring.sh` | The real GNOME Keyring |
| `keepassxc.sh` | The real KeePassXC, started late, unlocked late, and locked while something is saved |

### Pictures

`readme.sh` isn't a test. It takes the pictures in the README, with made-up events and weather. Look at them before you use them.

### Pills

| Test | What it tries |
|---|---|
| `timer.sh` | The clock and its timer, with and without the bar running |
| `alarms.sh` | Alarms, also those sent by other pills |
| `weather.sh` | The weather |
| `providers.sh` | The weather and the departures from the user's own programs |
| `departures.sh` | Departures, trips and reminders |
| `calendar.sh` | The calendar, with the real khal and made-up calendars |
| `mail.sh` | Mail, with a real mail server (dovecot) and made-up mail |
| `atlas.sh` | The map, search and routes |
| `capture.sh` | Screenshots, recordings, replay and streaming |
| `hidden.sh` | That a hidden app isn't in a single picture, also when it closes and when Hyprland reads its config |
| `chosen.sh` | That captures show only the chosen apps, also when the plugin goes away. Needs ostrobar-capture built in `~/dev/capture` |
| `shared_screen.sh` | That the screen to share shows the real one without what is hidden, and that the bar stays away from it. Needs ostrobar-capture built in `~/dev/capture` |
| `bar_copy.sh` | That captures show the bar without a hidden pill, and that the user still sees all of it. Needs ostrobar-capture built in `~/dev/capture` |
| `lens.sh` | The magnifying glass: the settings page, the commands and what the bar passes on. Needs ostrobar-cursor-lens built in `~/dev/lens` |
| `notification.sh` | Notifications, replies, do not disturb and streams |
| `launcher.sh` | The launcher and the clipboard history |
| `music.sh` | Music, with the real MPD and made-up tracks |
| `mistakes.sh` | Mistakes in the settings of the pills, and the buttons on ⚠ that correct them |
| `button.sh` | Buttons and switches for the user's own commands |
| `musicClient.sh` | The button for the music player |
| `cava.sh` | The audio bars, with the real cava |
| `sound.sh` | Volume, devices and apps |
| `signal.sh` | The button for Signal |
| `phone.sh` | The phone and its SMS |
| `network.sh` | Whether the computer is online |
| `bluetooth.sh` | Bluetooth devices |
| `battery.sh` | The battery and power profiles |
| `brightness.sh` | Screen and keyboard light |
| `power.sh` | Lock, suspend and the rest |
| `system.sh` | Processor, memory and graphics card |
| `updates.sh` | Package updates |
| `tray.sh` | Tray icons and their menus |
| `workspaces.sh` | Workspaces and pictures of their windows |
| `compositor.sh` | The window's title, submaps and the lock keys |

### Tools for the tests

| File | What it does |
|---|---|
| `checks-test.sh`, `check_zeros.py` | Try the checks that the tests share. They need no virtual machine |
| `probe.sh` | What all the tests share: starting the bar (`start_bar`), pressing keys (`press_key`), what a tab says (`tab_text`) and where it is (`tab_center`), waiting (`wait_until`), checking the result (`expect`), and looking for warnings at the end (`finish`) |
| `magenta_window.sh` | A window that `hidden.sh`, `chosen.sh`, `shared_screen.sh` and `bar_copy.sh` look for in captures |
| `lock_screen.py` | Locks the screen for a few seconds, for `chosen.sh` and `shared_screen.sh` |
| `panel.py` | A panel of another program, which pushes the bar down in `bar_copy.sh` |
| `orca.sh`, `orca-pills.sh` | Show what a screen reader is told, and what Orca says, also on the way through the bar's own pills |
| `ringing.sh` | Stand-ins for sound, notifications and music players. Used by the tests that ring |
| `answer_questions.py` | Runs a program in a terminal and answers its questions |
| `record_focus.py`, `focused_details.py`, `accessible_parts.py` | Say what a screen reader is told: where the keyboard is, more about that place, and the names of everything on the bar |
| `fake_screen_reader.py` | A stand-in for a screen reader |
| `dbus_service.py` | A stand-in for the system's services, such as Bluetooth, the network and the battery |
| `fake_kde_connect.py`, `smtp.py` | Stand-ins for KDE Connect, and for a server that sends mail |
| `notification_app.py`, `trayapp.py` | Made-up apps with notifications and with a tray icon |
| `mprisapp.py`, `player.py` | Stand-ins for music players |
| `make_wallpapers.py` | Makes plain pictures to use as wallpaper |
| `watch_captures.py` | Takes pictures of the screen without pause, and counts those that show what is hidden |
| `check_focus_ring.py`, `check_tab_alignment.py` | Measure in a picture whether the keyboard's ring and a tab's text are in the right place |
| `hyprcursor.py` | Says what Hyprland finds in a cursor theme |
| `giver`, `taker`, `sky`, `badPill`, `changer`, `grid`, `recorded`, `simple` | Pills made for the tests |
