# Where things are in the code

## Folders

| Folder | What is there |
|---|---|
| `crates/` | The bar and what it is made of. [See below](#the-bar) |
| `pills/` | The pills, with a folder each. [See below](#the-pills) |
| `python/` | `ostrobar.py`, for pills in Python |
| `themes/`, `languages/`, `keys/` | Themes, texts and keyboard shortcuts that come with the bar |
| `config.default.json` | The usual settings |
| `theming/` | Templates for other apps' colours |
| `capture/` | Installs the plugins for Hyprland: screenshots without the bar, and the magnifying glass |
| `packaging/` | Packages for Arch and Nix. `build.sh` builds everything, and `lay-out.sh` decides where each file is installed |
| `recordings/` | Recorded output from pills, for the tests |
| `examples/` | Examples of [providers](../reference/providers.md), which are the user's own programs that give a pill its data |
| `tests/` | [Tests in a running bar](tests.md) |
| `docs/` | The documentation |
| `install.sh` | Installs the bar without a package |
| `.github/workflows/` | What GitHub runs: the tests, a weekly check of the crates, and the releases |

## The bar

Each file is in `src/` in its folder. The comment at the top of a file says more about it.

### `crates/protocol`

The messages and elements that the bar and the pills use, and their rules.

| File | What it does |
|---|---|
| `message` | The messages, in both directions |
| `view` | A tab, peek or full view |
| `node` | Elements and containers |
| `drawing` | Drawings |
| `look` | Colours and steps |
| `check` | What is refused, and what is reported |
| `line` | Reading a line, with a limit on its length |
| `simple` | The simple form, for `pill.py` |
| `geo` | `geo:` addresses |

### `crates/core`

What the bar works out before anything is drawn. It doesn't use GTK.

| File | What it does |
|---|---|
| `loaded_settings` | Reads all of the user's files |
| `folders` | Where the files are |
| `files` | Saves a file without losing the old one if something goes wrong |
| `home_folder` | Paths that start with "~/" |
| `texts` | Joins parts of a text, and writes lengths of time |
| `config` | The settings, and what is wrong with them |
| `entries` | What is wrong inside the settings, mostly in the pills', and how to correct it |
| `edit` | Changes the settings file without touching the rest of it |
| `json_text` | JSON with comments |
| `manage` | What ⚙ may ask for and change |
| `pill_settings` | A pill's settings, with explanations from the comments in its `<Name>Config.json` |
| `layout` | Which bars a screen has, and the boxes on them |
| `rows` | Adds, moves and removes pills in the settings |
| `box_positions` | Where boxes go |
| `card` | Where cards and panels go |
| `give_way` | What gives way when there is little room |
| `side` | Text on a side bar |
| `theme` | Colours, icons and sizes |
| `own_theme` | A theme made in ⚙ |
| `language` | Texts in the user's language |
| `clock`, `dates` | How times and dates are written |
| `formats` | Which clock, date and unit of temperature the user wants |
| `keys`, `keymap` | Keyboard shortcuts, and how ⚙ shows them |
| `focus_moves` | Where an arrow key goes in a card |
| `element_diff` | Which elements are the same as before when a view changes |
| `pills` | Which pills run, and where their programs are |
| `catalogue` | All pills to choose from |
| `share` | What pills send each other |
| `providers` | The user's own programs that give a pill its data |
| `captures` | What screenshots, recordings and screen sharing show |
| `location`, `keyring` | The bar's location, and what is saved in the keyring |
| `automations`, `sun` | When automations are active, and when the sun rises and sets |
| `limits` | Pauses between restarts, and limits on how much a pill may send |
| `spoken` | What a screen reader says about a tab |
| `changelog` | What is new after an update |
| `terminal` | Questions in the terminal |
| `problem` | What is wrong with the user's files |
| `programs`, `keep_running` | Running other programs, and keeping one running |
| `restarter` | What the bar and `ostrobar-restarter` have agreed on |

### `crates/bar`

The bar itself. Only this and the prompter use GTK.

| File | What it does |
|---|---|
| `app` | Puts everything together. The rows below that begin with `app/` are parts of it |
| `app/automations` | Does what the automations say, and takes it back |
| `app/mode_commands` | Runs a mode's commands when it starts and ends |
| `app/keys` | The shortcuts that work anywhere on the desktop |
| `app/keyring_tasks` | What is kept in the keyring: places, and the pills' secret settings |
| `app/theming`, `app/preview` | Starts `ostrobar-theming`, and shows a theme while it is being made |
| `app/updated` | Restarts the bar after an update, and tells what is new |
| `app/programs` | Runs the bar's own helper programs |
| `hub`, `scope` | The pills' programs, and their limits |
| `window` | A window for each screen and edge |
| `screen_bar` | One bar on a screen: its boxes, what is open, and the cursor |
| `tab`, `nodes` | What a pill shows on the bar |
| `sheet` | An open card or panel |
| `elements` | The elements in a card. `make` creates each of them |
| `choices` | Long lists, where only what is visible is created |
| `canvas` | Drawings |
| `nav` | The keyboard |
| `modes` | Modes |
| `popups` | Small views that open by themselves, such as notifications |
| `indicator`, `large` | The volume, or a countdown, shown over the screen |
| `captures` | Tells the compositor what is left out of screenshots |
| `bar_copy` | The copy of the bar that captures show while a pill is hidden |
| `lens` | The magnifying glass, and loading the plugins for Hyprland |
| `commands`, `ask` | Commands from outside, and the question of which pill gets something |
| `idle` | Whether the user is away |
| `screen_power` | Which screens are off to save power |
| `style` | The theme as CSS |
| `watch` | Files that change |
| `timer` | A task that runs after a while, unless it is stopped |
| `own_cards` | The bar's own cards |
| `log` | Messages |
| `apps` | Apps' own icons |
| `bars`, `cover`, `playhead` | The audio bars, a music cover, and how far a track has come |
| `text_area`, `listening` | A text field with many lines, and a button that waits for a key |
| `pane`, `centred` | Small containers, and centred text |
| `surface` | Pictures that a pill draws itself, such as the map |
| `screen_reader` | Whether a screen reader is running |

### `crates/setup`

`ostrobar setup`. It works without a desktop.

| File | What it does |
|---|---|
| `run` | The steps, and taking a run back |
| `ask` | Questions in the terminal |
| `changes`, `diff` | Changes in the user's files, with copies |
| `summary` | Says in words what changes in the settings |
| `packages`, `system` | Installing packages, and what a pill needs of the system |
| `pills` | Adding or removing one pill |
| `hyprland`, `lua`, `example` | Hyprland's settings |
| `session` | Clipboard history, input methods, and other programs that show notifications |
| `login` | The login screen, or starting without one |
| `keyboard`, `mac`, `screens` | The keyboard's layout, Apple keyboards and the screens |
| `accessibility` | Accessibility aids |
| `apps` | The apps that follow the theme |
| `other_bars` | Other bars that are in the way |
| `plugins` | The plugins for Hyprland: screenshots without the bar, and the magnifying glass |
| `manual_editing` | Editing the settings by hand |
| `report` | `ostrobar report` |
| `wide` | How wide a text is in the terminal |

### `crates/compositor`

What the bar and the pills ask Hyprland for: screens, workspaces, windows and shortcuts.

| File | What it does |
|---|---|
| `hyprland`, `binds` | The adapter for Hyprland. Another compositor would get one of its own |
| `picture` | Pictures of windows |

### `crates/theming`

The bar's theme in other apps, and `ostrobar fetch`.

| File | What it does |
|---|---|
| `apps` | The list of apps |
| `reach` | How each app is found, and what it needs |
| `cursor`, `sddm` | The cursor and the login screen |
| `chromium`, `mozilla`, `gtk`, `qt`, `yazi`, `hyprlock`, `fastfetch`, `wallpaper` | Apps that need more than a file of colours |
| `desk`, `theme_request` | Where the files go, and what the bar asks for |
| `fetch`, `logo` | `ostrobar fetch` and its logo |

### `crates/prompter`

`ostrobar prompter`, a text that scrolls near the camera. [Why it is built like this](prompter.md).

| File | What it does |
|---|---|
| `window` | The box on the screen |
| `reading` | How far the text has come, and when it moves |
| `text`, `settings`, `style` | The text, `"prompter"` in config.json, and the theme |

### `crates/restarter`

`ostrobar-restarter` starts the bar, and starts it again if it crashes. It is one file, `main`.

### `crates/bus`

The system's services over D-Bus, for pills: the network, Bluetooth and the battery.

| File | What it does |
|---|---|
| `session` | Other programs on the session's bus |
| `players` | Music players |
| `files` | Choosing files |
| `notifications` | Notifications that can be answered |
| `test_service` | A made-up program on the bus, for the tests |

### `crates/fuzz`

Only for tests: gives a function lots of broken input, tries events in every order, and starts a D-Bus that only the test uses. [More about it](tests.md#tests-that-run-anywhere).

### `crates/pill`

The kit: ready-made code for pills in Rust.

| File | What it does |
|---|---|
| `program` | The main loop. The connection to the bar is in `lib` |
| `child_program` | Another program that runs for as long as the pill needs it |
| `elements` | Ready-made pieces of a view |
| `settings`, `setup` | Reading settings, and a set-up in the terminal |
| `sent_views` | Sends only what has changed |
| `time`, `units` | Times, dates and temperatures as the user wants them |
| `calendar_event`, `gpx`, `places` | Events, trips and places sent between pills |
| `polyline` | Reads routes in the format that many services use |
| `web` | Asks a service on the internet |
| `retry_pause` | How long to wait before something that failed is tried again |
| `provider` | Asks the user's own programs for data |
| `file`, `temporary_folder` | What a pill saves |
| `temporary_values` | What other pills and automations have set, and what comes back afterwards |
| `keep_order` | Keeps a list still while its card is open |
| `notification` | Notifications |
| `clipboard` | Copies to the clipboard |
| `work` | Work on another thread |
| `wake_limit` | Stops a pill from being woken without rest |
| `memory` | Gives back memory that isn't needed |
| `sent_tabs` | Pills with several tabs |
| `launch`, `latest_command` | Starting other programs, and programs that change something while a slider moves |

To see what the bar makes of your settings, without starting it or writing anything:

```sh
cargo run -p ostrobar-core --example loaded_settings -- DP-1
```

To see what Hyprland tells it:

```sh
cargo run -p ostrobar-compositor --example state
```

## The pills

A small pill is a single file, `main.rs`. In larger pills, `main` decides what happens and `view` what is shown. These are the other files:

| Pill | Files |
|---|---|
| `atlas` | `chart` (where the map is, and drawing it), `tiles` (fetching and saving it), `mvt` (reading map data), `themed` (drawing it in the theme's colours), `names` (names on the map), `services` (places and routes), `locate` (where the computer is), `setup` |
| `brightness` | `light` (reading it, and changing it through logind) |
| `button` | `guard` (refusing commands that are too dangerous) |
| `calendar` | `agenda` (events from khal), `calendars` (folders and colours), `change` (changing events), `month` (which days are shown), `event_place` (where an event is), `share` (events from other pills), `setup` |
| `capture` | `recorder` (recording), `screenshot`, `screen_share` (whether another app is recording), `stand_ins` (programs that take the place of the real ones in the tests) |
| `cava` | `cava_process` (running cava) |
| `clock` | `timer`, `alarms`, `ring` (when time is up), `systemd_timers` (ringing when the bar isn't running) |
| `departures` | `board` (the departures), `provider` (the services, with a file each in `provider/`, and the user's own in `provider/user_provider.rs`), `live_board` (when to fetch), `trip`, `search`, `reminder`, `choices` (what the user has chosen) |
| `launcher` | `apps`, `maths`, `web`, `symbols` (emoji and symbols), `clips` (clipboard history) |
| `lockKey` | `keys` (the lights, and pressing the key) |
| `mail` | `account`, `account_worker` (talking to the server), `login` (when the password may be sent), `imap`, `connection` (encryption), `connectivity` (noticing when the network is back), `draft` (writing and sending), `model` (reading a mail), `html`, `contacts`, `other_programs` (mail from other pills, and the mail program), `test_server` (a stand-in for a mail server, for the tests) |
| `music` | `mpd` (queue and playlists), `covers` |
| `notification` | `server` (receiving them), `notification` (one of them), `list`, `popups`, `popup_groups`, `mode` (what a mode holds back), `window` (the app's window) |
| `phone` | `kde_connect` (KDE Connect), `sms`, `share` (things from other pills), `setup` |
| `settings` | `pages` (the pages in ⚙), and a file each for `apps`, `automations`, `dates`, `desktop`, `theme_editor` and `theme_maker`, `captures` (changing what others may see), `setup_pages` (the pages for accessibility and captures), `aids` (the switches for accessibility), `lens` (the magnifying glass), `keys`, `pill_settings` (also adding pills), `privacy`, `share`, and `elements` (pieces that they share) |
| `sound` | `pipewire` (reading and changing the volume), `microphone` (measuring how loud it is) |
| `system` | `computer` (processor, memory and temperatures), `processes`, `gpu` |
| `tray` | `host` (the icons), `menu`, `watcher` (the list where apps register) |
| `updates` | `check` (looking for updates) |
| `weather` | `provider` (the weather services, with a file for each, and the user's own in `provider/user_provider.rs`), `fetch` (when to fetch), `forecast`, `symbol`, `setup` (choosing a place) |
| `workspaces` | `pictures` (pictures of windows) |

`samples/` in a pill has made-up answers from its services, and what the pill should make of them.
