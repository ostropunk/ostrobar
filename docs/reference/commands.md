# Commands

You can control the bar from a terminal, a script or a keyboard shortcut. For example, this changes the theme:

```sh
ostrobar theme set nord
```

- `ostrobar commands` lists every command, including those of your pills.
- `ostrobar theme` lists the commands for `theme`.
- In bash, press Tab to complete a command.

For scripts: a command that works ends with exit code 0. One that fails ends with 1, and prints the reason to stderr.

## General

| Command | What it does |
|---|---|
| `ostrobar` | Starts the bar |
| `ostrobar restart` | Restarts the bar |
| `ostrobar setup` | Starts [the set-up](setup.md) |
| `ostrobar log` | Shows messages from the bar and its pills since the computer started. Add `-f` to keep following them, or any other option for `journalctl` |
| `ostrobar report` | Collects what is needed to report a fault: versions, pills, missing packages, problems and warnings. Your home folder and mail addresses are hidden, but read it through before you post it |
| `ostrobar prompter speech.txt` | Shows a text that scrolls near the camera, which is hidden in recordings and screen sharing. [More about it](../how-to/prompter.md) |
| `ostrobar fetch` | Runs fastfetch with the bar's logo. `--loop` keeps the logo moving until you press a key |

## The bar

| Command | What it does |
|---|---|
| `ostrobar bar toggleKeyboard` | Moves the keyboard to the bar, or back |
| `ostrobar bar focusPill clock` | Moves the keyboard to that pill |
| `ostrobar bar pills` | Lists every pill on every screen, as JSON |
| `ostrobar config problems` | Shows the problems that ⚠ on the bar tells you about |
| `ostrobar config open` | Opens your settings file in your text editor |

## Theme and language

| Command | What it does |
|---|---|
| `ostrobar theme get` | Shows the current theme |
| `ostrobar theme set nord/dark` | Changes the theme. With only `nord`, it stays light or dark as it is now |
| `ostrobar theme light` | Changes to the theme's light version. `dark` and `toggle` work the same way |
| `ostrobar lang get` | Shows the current language |
| `ostrobar lang set sv` | Changes the language |

These changes aren't written to your settings. They last until you change the theme or the language there.

## Magnifying glass

| Command | What it does |
|---|---|
| `ostrobar lens toggle` | Turns the [magnifying glass](../how-to/accessibility.md#magnifying-glass) on or off. `on` and `off` choose, and `get` answers `on`, `off` or `none` if it isn't installed |
| `ostrobar lens zoomIn` | Makes it enlarge more until it is turned off. `zoomOut` makes it enlarge less |

## Modes and automations

| Command | What it does |
|---|---|
| `ostrobar mode get` | Shows which [mode](../how-to/bar-modes.md) is on |
| `ostrobar mode set game` | Turns on a mode |
| `ostrobar mode set off` | Turns modes off, whatever windows are open |
| `ostrobar mode set auto` | Lets the open windows decide again |
| `ostrobar mode toggle game` | [Turns a mode on or off](../how-to/bar-modes.md#turn-a-mode-on-and-off-yourself). Without a name, it uses the first mode that has a `startCommand` |
| `ostrobar automations now` | Shows what the [automations](../how-to/automations.md) are doing |
| `ostrobar nightLight toggle` | Pauses the night light until its time ends, or resumes it |
| `ostrobar nightLight setPause true` | Pauses the night light. `false` resumes it |
| `ostrobar nightLight pauseState` | Shows whether the night light is paused |

## Your location

The bar has a location, used for the weather and sunset, and can also know your home.

| Command | What it does |
|---|---|
| `ostrobar location get` | Shows the bar's location: name, latitude and longitude |
| `ostrobar location set Stockholm 59.33 18.07` | Changes it |
| `ostrobar location getHome` | Shows your home |
| `ostrobar location setHome "Main street 1" 10.5 20.25` | Changes your home |
| `ostrobar location clearHome` | Forgets your home |
| `ostrobar location setAtHome true` | Uses your home as the bar's location. `false` keeps them apart |

Locations are saved in your keyring. If the keyring is locked, nothing is changed. If you don't have a keyring, the location is saved as
readable text in `config.json`, and the command tells you so.

## Sending something to a pill

| Command | What it does |
|---|---|
| `ostrobar share send geo "geo:59.33,18.07" "Stockholm"` | Sends something to a pill that can show it, here a place to the map. The last part is a name for it, and is optional. If several pills can show it, you choose one |
| `ostrobar share receivers` | Lists what your pills can receive, as JSON |

## The pills

A command works only while its pill is running. Those called `toggle` open the pill's card, or close it.

**clock**

| Command | What it does |
|---|---|
| `ostrobar clock timer` | Opens or closes the timer |
| `ostrobar clock timer start 10` | Starts a timer of 10 minutes |
| `ostrobar clock timer toggle` | Pauses or resumes the timer |
| `ostrobar clock timer setRunning true` | Resumes the timer. `false` pauses it |
| `ostrobar clock timer reset` | Resets the timer |
| `ostrobar clock timer state` | Answers `running`, `paused` or `stopped` |
| `ostrobar clock alarm` | Opens or closes the alarms |
| `ostrobar clock alarm add 07:30` | Sets an alarm that rings once |
| `ostrobar clock alarm remove 07:30` | Removes an alarm |
| `ostrobar clock alarm stop` | Stops what is ringing. `snooze` lets it ring again later |

**capture**

| Command | What it does |
|---|---|
| `ostrobar capture toggle` | Opens or closes the card |
| `ostrobar capture screenshot area` | Takes a screenshot of an area. `window` and `screen` work the same way |
| `ostrobar capture record` | Starts a recording with the same choices as the last one, or stops it |
| `ostrobar capture stopRecording` | Stops the recording |
| `ostrobar capture replay` | Starts or stops keeping the last seconds in memory. `setReplay true` or `false` chooses, and `replayState` answers `on` or `off` |
| `ostrobar capture saveReplay` | Saves the last seconds |
| `ostrobar capture stream` | Starts or stops streaming. `setStream true` or `false` chooses, and `streamState` answers `on` or `off` |

**launcher**

| Command | What it does |
|---|---|
| `ostrobar launcher toggle` | Opens or closes the launcher |
| `ostrobar launcher tab emoji` | Opens it on a tab: `apps`, `emoji`, `symbols`, `kaomoji` or `clipboard` |
| `ostrobar launcher search firefox` | Opens it with that text typed in |

**music**

| Command | What it does |
|---|---|
| `ostrobar music toggle` | Opens or closes the player |
| `ostrobar music togglePeek` | Opens the small card with the current track |
| `ostrobar music playPause` | Plays or pauses. `setPlaying true` or `false` chooses |
| `ostrobar music next` | Next track. `previous` goes back |
| `ostrobar music playState` | Answers `playing`, `paused` or `no player` |

**notification**

| Command | What it does |
|---|---|
| `ostrobar notification toggle` | Opens or closes the list |
| `ostrobar notification doNotDisturb` | Turns do not disturb on or off. `setDoNotDisturb true` or `false` chooses, and `doNotDisturbState` answers `on` or `off` |
| `ostrobar notification clear` | Clears the list |
| `ostrobar notification openNewest` | Opens the latest notification |
| `ostrobar notification replyToNewest` | Lets you write an answer to the latest notification that can be answered |

**Other pills**

| Command | What it does |
|---|---|
| `ostrobar atlas toggle` | Opens or closes the map |
| `ostrobar atlas open "geo:59.33,18.07?q=Name"` | Shows a place on the map |
| `ostrobar atlas chosenPlace` | Shows the chosen place: its name, a tab, and its position |
| `ostrobar atlas scheme dark` | Makes the map `light`, `dark` or `auto`. Without a choice, it follows your settings |
| `ostrobar battery get` | Shows the battery's level |
| `ostrobar brightness up` | Makes the screen brighter. `down` makes it darker |
| `ostrobar brightness set 50` | Sets the screen's brightness, from 0 to 100 |
| `ostrobar brightness get` | Shows the brightness |
| `ostrobar brightness keyboardUp` | Makes the keyboard's light brighter. `keyboardDown` makes it darker |
| `ostrobar calendar peek` | Opens the month |
| `ostrobar calendar open` | Opens the whole calendar |
| `ostrobar departures toggle` | Opens or closes the departures |
| `ostrobar departures refresh` | Updates the departures now |
| `ostrobar mail toggle` | Opens or closes the mail. `compose` writes a new mail, `fullscreen` fills the screen, and `unlock` asks for the keyring |
| `ostrobar phone ring` | Makes your phone ring |
| `ostrobar phone status` | Shows whether the phone can be reached, and its battery |
| `ostrobar settings open` | Opens ⚙. `close` closes it |
| `ostrobar settings section theme` | Opens a page in ⚙: `theme`, `editor`, `look`, `bar`, `keys`, `dateTime`, `units`, `privacy`, `pills`, `apps`, `accessibility`, `captures` or `automations` |
| `ostrobar system get` | Shows processor use, memory use and the processor's temperature |
| `ostrobar updates check` | Looks for updates now |
| `ostrobar updates update` | Installs updates, in a terminal |
| `ostrobar updates count` | Shows how many updates are waiting |
| `ostrobar weather refresh` | Gets a new forecast, if the current one is more than 10 minutes old |
| `ostrobar weather setup` | Opens the card where you change place or weather service |

## Use a command as a shortcut

Many commands already have [a shortcut or can get one](keys.md#shortcuts-anywhere-on-the-desktop). For any other, add a line to your
`hyprland.lua`:

```lua
hl.bind("SUPER + M", hl.dsp.exec_cmd("ostrobar launcher tab emoji"))
```

A few pills, such as the weather, have no command that opens their card. For those, use `ostrobar bar focusPill weather`. It moves the keyboard to the pill and opens its small card.
