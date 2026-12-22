# The protocol

What the bar and a pill say to each other, version 1. The bar starts the pill; the pill prints to
stdout and reads stdin, one JSON object a line, UTF-8, at most 1 MiB. What it prints to stderr goes to
the log. Why it's made this way: [decisions](../explanation/decisions.md#the-protocol).

A message, element or shape that one side doesn't know is passed by, and so is a field. Fields marked
`?` can be left out. So the version, `"api"`, goes up only for what an older side can't live with: a new message, element or field isn't that,
as long as the rest makes sense without it.

The pointer, the keys, Esc and closing a card are the bar's own: it does them without waiting for the pill.

- [A small pill](#a-small-pill)
- [The bar to the pill](#the-bar-to-the-pill)
- [The pill to the bar](#the-pill-to-the-bar)
- [What a pill may use](#what-a-pill-may-use)
- [Managing the bar](#managing-the-bar)
- [A view](#a-view)
- [Elements](#elements)
- [Containers](#containers)
- [Drawings and surfaces](#drawings-and-surfaces)
- [Looks](#looks)
- [What's refused, what's reported](#whats-refused-whats-reported)
- [The simple form](#the-simple-form)

## A small pill

The bar says hello, the pill answers and shows its tab and its peek:

```json pill
{"msg": "hello", "api": 1, "commands": ["refresh"]}
{"msg": "show", "place": {"instance": "disks"}, "part": "tab", "view": {"name": "Disks", "root": {"type": "text", "id": "used", "text": "42%"}}}
{"msg": "show", "place": {"instance": "disks"}, "part": "peek", "view": {"name": "Disks", "root": {"type": "column", "children": [{"type": "meter", "label": "/", "value": 0.42}, {"type": "button", "label": "Check again", "action": "refresh"}]}}}
```

Someone presses the button; the pill says only what changed:

```json bar
{"msg": "action", "place": {"instance": "disks", "screen": "DP-1"}, "action": "refresh"}
```

```json pill
{"msg": "update", "place": {"instance": "disks"}, "part": "tab", "nodes": [{"type": "text", "id": "used", "text": "43%"}]}
```

## The bar to the pill

`place` is `{"instance", "screen"?}`: which of the pill's entries in `config.json`, and on which screen.
`part` is `tab`, `peek` (hovered) or `full` (pinned). `request` is a number the asking side makes up;
the answer carries it back.

| `msg` | Fields | |
|---|---|---|
| `hello` | `api`, `pill`, `instances`, `surroundings`, `stateDir` | The first message. `instances`: each entry's settings, defaults filled in. `stateDir`: the pill's own folder |
| `settings` | `instances` | They changed |
| `surroundings` | `surroundings` | They changed: `language`, `locale` (`sv_SE`), `dateTime`, `units`, `theme`, `light`, `reduceMotion`, `colors` (the theme's, as `#rrggbb`), `keys` (the pill's own, each action with its keys as they are now), `mode`? (the [mode](../how-to/bar-modes.md) the bar is in: its `name`, and what its entry `says`), `service`? (it isn't on a bar: [without being on the bar](#without-being-on-the-bar)), `screenReader`? (one runs: what moves by itself may wait until it's asked for) |
| `location` | `location` | Where the bar is, `{"name", "lat", "lon"}`, to a pill whose `hello` `needs` it: when it's known (it may have to come from the keyring first) and each time it's another. null: it can't be read. Where the user lives it has `"home": true`, and the name is the word for home, never the address: show no more of it than that. With the user's `"roundHome"` home is told only to about 200 m |
| `kept` | `request`, `outcome` | The result of `move` or `keep`. Done, and where it's kept: `keyring` or `config` (as text: there's no keyring). Not done: `locked`, `away` (the keyring isn't running), `refused` or `failed`. The new `location` or `settings` are sent first |
| `seen` | `seen` | Whether anybody can see it. False: it's hidden for room on every bar, or the user is away (`"awayAfter"` in config.json). Fetch nothing then |
| `prepare` | `place` | The pointer or keyboard came to the tab: a card may open in a moment |
| `opened` | `place`, `part`, `rows` | `rows`: how many rows of text a panel has room for on that screen. Its card is open: `peek` while hovered, `full` when it's pinned. A pill with only a peek shows that pinned too |
| `closed` | `place`, `byTab`? | `byTab`: by a click on its tab, not by one elsewhere, Esc or another card |
| `action` | `place`, `action`, `value`? | An element was used. `value`: true or false, a number, a text, or `{"secret": "…"}` from a `secretField` |
| `click` | `place`, `button` | A click on the tab that doesn't open or close a card: `left`, `middle`, `right` |
| `key` | `place`, `action`, `at`? | One of the pill's own keys, in its pinned card: the `"keys"` of its `<Name>Config.json` (`{"mail.reply": ["r"]}`), or what the user has for them in `keys.json`. Only what nothing in the card takes: a letter typed in a field isn't one. `at`: the `id` of the part the keyboard is on (the nearest around it that has one) |
| `call` | `request`, `command`, `args` | A command from outside ([commands](commands.md)), one of those in its `hello`. Answer: `reply`, within 10 s |
| `popupGone` | `place`, `group`?, `id` | A popup has been there for its `seconds` |
| `ping` | `request` | Answer with `pong`, or the pill counts as hung |
| `forget` | | The user wants nothing kept about them: what the pill's `<Name>Config.json` names in `"keeps"` is to be deleted |
| `changed` | | To a pill that `manages`: something `manage` gives may be another now. Ask again |
| `managed` | `request`, `result` | What `manage` gave: `{"Ok": …}` or `{"Err": "why"}` |
| `bye` | | The bar closes, or the pill was taken off it: end by yourself |

Share, when others send to this pill or ask it:

| `msg` | Fields | |
|---|---|---|
| `parcel` | `request`, `receiver`, `id`, `from`, `parcel` | Answer: `receipt`. An `id` that came before is an update |
| `withdraw` | `receiver`, `id` | The sender takes it back |
| `parcelState` | `request`, `receiver`, `id` | Answer: `parcelState` |
| `question` | `request`, `receiver`, `question`, `data` | Answer: `answer` |

Share, the answers to what this pill sent or asked:

| `msg` | Fields | |
|---|---|---|
| `targets` | `request`, `targets` | Who takes that type |
| `sent` | `request`, `id`, `info` | `id` is null when it wasn't taken |
| `state` | `request`, `state` | `active`, `done`, `gone`, `unknown` |
| `answer` | `request`, `by`, `answer`, `last` | One answer; `last` when no more will come |

## The pill to the bar

A `place` without a `screen` means every screen. Its `tab` is one of an entry's tabs, when it has several (`tabs`); the bar's
`place` has it too.

| `msg` | Fields | |
|---|---|---|
| `hello` | `api`, `commands`?, `receivers`?, `manages`?, `needs`? | The answer to the bar's. `manages`: it changes the bar itself. `needs`: what of the user's it has to be told, a list: `"location"`. No other pill is told |
| `show` | `place`, `part`, `view` | The whole part |
| `update` | `place`, `part`, `nodes` | Each node takes the place of the one with its `id`. All of them, or none |
| `hide` | `place` | Nothing to show: the tab goes, with its cards, until its next `show` |
| `tabs` | `place`, `tabs` | An entry with several tabs (a workspace each), their ids in order: each is shown with a `place` with its `tab`, and has its own cards. Those left out go. At most 64, each once, an id at most 64 bytes |
| `open` | `place`, `part` | Its card, `peek` or `full`. Without a `screen`: on the one the user is on |
| `close` | `place`, `away`? | Its card. `away`: true for a window that comes or is gone to: the keyboard isn't left on the bar |
| `indicate` | `icon`, `level` (0 to 1), `text`, `off`? | A level that was changed (the volume). Shown on the screen for a moment where the bar can't be seen: under a fullscreen window, or on a screen without one. `off`: faint |
| `large` | `text`, `spoken`? | A few characters (at most 4) in the middle of the screen the user is on, as large as there's room for, over everything: a countdown. Clicks go through. It stays until the next; `text` `""`: it goes. `spoken`: what a screen reader says, with or without a text |
| `popups` | `place`, `group`?, `spot`?, `over`?, `captured`?, `popups`, `more`? | [Popups](#popups) |
| `announce` | `place`, `text` | Something on its open card that the keyboard isn't on has changed, such as a new row: a screen reader says it. Nothing is shown, and without an open card nothing is said. Only what the user would want to be told |
| `set` | `instance`, `setting`, `value` | Its own setting, one of those in its `<Name>Config.json`, written into that instance's entry in the user's `config.json`; null: back to the default. `settings` comes back when it's there. Settings that no longer apply (`"shownWhen"`) are removed |
| `keep` | `request`, `instance`, `setting`, `value` | Like `set`, for a setting listed in `"secrets"` in its `<Name>Config.json`: `value` is `{"secret": "…"}` and goes into the keyring (service `ostrobar-<pill>`, account the setting); `config.json` then says `"keyring"`. Empty: removed. ⚙ doesn't show these settings. Answer: `kept` |
| `move` | `request`, `location` | Moves the bar to a place the user chose, `{"name", "lat", "lon"}`. Requires `needs`: `location`, and an action in the pill's card within the last 5 s; each action allows one move. May wait for the user to unlock the keyring. Answer: `kept` |
| `reply` | `request`, `ok`, `text` | To `call` |
| `pong` | `request` | To `ping` |
| `manage` | `request`, `command`, `data` | What the bar knows, and changes to it ([managing the bar](#managing-the-bar)). Answer: `managed` |
| `receipt` | `request`, `info`, `why`? | To `parcel`. `info`: what the sender may tell ("Alarm 07:40"); null: not taken, and `why` |
| `parcelState` | `request`, `state` | To `parcelState` |
| `answer` | `request`, `answer` | To `question`; null: can't answer it |
| `targets` | `request`, `kind` | Who takes this type? |
| `send` | `request`, `to`, `parcel` | Answer: `sent` |
| `withdraw` | `to`, `id` | |
| `state` | `request`, `to`, `id` | Answer: `state` |
| `ask` | `request`, `question`, `data` | To any pill that can answer |

A parcel is `{"type", "data", "label"?, "key"?}`: `type` a standard format (`geo`, `text/calendar`,
`text/uri-list`, `text/plain`), `notification` (a text to show) or `picture` (files, a path on each line), `key` what the thing is to its sender, so that sent again it's updated, not doubled. A
receiver is `{"id", "types"?, "questions"?, "label", "icon"?, "shows"?}`: `id` is `<pill>.<what>`, and
`shows` means it only shows what it gets.

Never a password or another secret in a parcel, a question or an answer: each pill reads its own from the keyring.

A receiver is off until the user turns it on (`"extras": {"clock.alarm": true}` in `config.json`); off, it's as if it
weren't there. A pill has 10 s to take a parcel and 30 s to answer a question. One that doesn't, or stops meanwhile, fails for
who asked, so nobody is left waiting. What a pill receives may change: another `hello` says all of it again. Answers are kept for 15 minutes for the pill that asks the same again.

The bell asks `notice`, with `{"entry", "app", "title"}`, about each notification that comes: true means the pill that answers shows it, so
the bell leaves it out of its list. The popup still shows.

```json pill
{"msg": "hello", "api": 1, "receivers": [{"id": "clock.alarm", "types": ["text/calendar"], "label": "Alarm", "icon": "alarmClock"}]}
{"msg": "receipt", "request": 7, "info": "Alarm 07:40"}
```

## What a pill may use

A pill that goes wrong harms only itself. These are the bar's limits:

| | |
|---|---|
| Memory | 512 MB, and no swap. Over it, the pill is ended |
| Processor | one core's worth. Over it, the pill is slowed down |
| Messages | 200 at once and 100 a second after that; each 8 KB counts as one more. Over it, they're read more slowly, so the pill waits |
| Lines on stderr | 50 at once and 2 a second after that. Over it, they're left out of the log, and counted |
| An answer to `ping` | within 5 s, or it's shown as not answering; after 10 s more it's started again. It's asked once a minute, and when it's clicked |

`"limits": {"memory": 1024, "cpu": 200}` in its `<Name>Config.json` (MB, and per cent of a core) sets other ones
for a pill that needs them.

A pill that ends without being told to (`bye`) is started again after 1, 2, 4 and 8 s. The fifth time in a row it stays stopped, with
a ⚠, and a card with the last it said on stderr and a button that starts it. One that ran for a minute isn't in a row any more. When its program file changes it's started
again at once.

The limits are for all it starts, and all that's left of it is ended with it. So a program that's to live on by itself (an
app, `xdg-open`) has to be started outside: `systemd-run --user --scope`, or `pill.start([…])` in Python. Without systemd
there are no limits of memory and processor.

## Popups

Small views that come by themselves (a notification), under the pill's tab on the screen the user is on, the first nearest the bar. With no
tab there they're in the screen's top right corner. While a card is open on that bar they wait. `popups` has all there are, at most 8; those left
out go, and an empty list takes all away. What's used in them comes as an `action`, so its name has to say which one it was.

| Field | |
|---|---|
| `id` | Its name: the same again is the same popup, changed |
| `view` | As a card's. Its `width` is the first one's. With `focus` it has the keyboard, to write in a field; when the user goes elsewhere the `back` there is sent |
| `seconds`? | How long it stays. Then `popupGone` comes, and the pill takes it out of the list. Time stands still while the pointer is on it. None: it stays |
| `urgent`? | Its border is red, and a screen reader says it at once |
| `silent`? | A screen reader doesn't say its `name` as it comes |

`more` is a node after the last (a button, "+3"). `group` keeps some apart from the others, with a place of their own: `spot` is `corner` (`top-right`,
`top-left`, `bottom-right`, `bottom-left`), `x`? and `y`? (pixels from it) and `screen`?. `over`: over a fullscreen window too.
`captured`: whether screenshots and recordings show them; without it as the user has it (`"captures"` in `config.json`).

```json pill
{"msg": "popups", "place": {"instance": "mail"}, "popups": [{"id": "7", "seconds": 6, "view": {"root": {"type": "text", "text": "Lunch?"}, "name": "Mail from Anna: Lunch?"}}]}
```

## Without being on the bar

A pill may be of use without a tab: a clock's alarms, a notification when the battery is low. One that says what it gives then, in its
`<Name>Config.json` (`"service": "Alarms, which ring with a notification."`, in its languages' `config.gives`), can be added to `"services"` in
`config.json`. It's run and told as any other, but for `seen`, which is false, and what it shows isn't shown.

## For the set-up

`ostrobar setup` reads these in `<Name>Config.json`:

| | |
|---|---|
| `"dependencies"` | The packages the pill needs. With `cliphist` it offers to record the clipboard, with `hyprlock` a lock screen |
| `"takes"` | Names the pill has on the session's bus, which one program can have. With `org.freedesktop.Notifications` it points out another program that has it |
| `"system"` | What it needs of the system: `install.sh` in the pill's folder, which is run with sudo when the user says yes. `"makes"` is a file it makes, by which it's known to be done. `--remove` takes it out again. Its texts in the pill's languages: `system.name`, `system.about`, `system.ask`, `system.done`, `system.there` |
| `"setup"` | `true`: its program has a set-up for a terminal. `ostrobar setup` runs it in the pill's folder with `setup` (and `--dry-run`: change nothing), `setup --status` (a line on what's set up; it fails when nothing is) or `setup --undo`. `OSTROBAR_LANG` is the user's language and `OSTROBAR_SETTINGS` the pill's settings, as JSON. To have some of them changed, it writes those, an object, to the file `OSTROBAR_CHANGES` names (null: the default): the user's config gets them when they say yes. In Rust: the kit's `setup` |
| `"hyprland"` | The pill's [shortcuts](keys.md#shortcuts-anywhere-on-the-desktop). With `"menu": true` one is what Hyprland's example opens as its menu |

## Managing the bar

A pill that says `"manages": true` in its `hello` may ask what the bar knows and change the user's config. ⚙ is such a pill, and does nothing
that another can't.

| `command` | `data` | What it gives |
|---|---|---|
| `get` | a list of names | An object with each: `settings` (what holds now) and `own` (the user's), both without `location` and `home`, `places` (`bar` and `home`, each `keyring`, `config` or empty, and `atHome`), `theme` (`name`, `light`, `made`: how ⚙ made it, or null), `themes` (each with `name`, `scheme`, `title`, `variant`, `light`, `order`, `colors`), `language`, `languages` (`code`, `name`), `keys` (below), `sizes` (those of `"look"`: `key`, `least`, `most`, `value`, `own`), `pills` (those on the bar, an object for each entry: `pill`, `instance`, `title`, `opens`, `opensAs`, `sideText` (null when it isn't on a side bar), `settings` with `key`, `name`, `note`, `kind`, `value`, `default`, `own`, `options`, `extras` with `id`, `says`, `on`, `told` (where the bar is) `keeps` (what it keeps about the user, in their words), `gives` (what it does without being on the bar, or empty), `kept` (it's in `"services"`) and `onTheBar`), `others` (the pills neither on the bar nor kept: `pill`, `title`, `about`, `gives`, `needs` (packages), `installed`), `bars` (where a pill can be put: `at` (the keys to it: `bar`, `bar/side/left`, `monitors/DP-1`), `screen` and `mode` (whose own it is, or null), `edge` (empty: none is given), `rows`), `automations` (`some`: there are any, `on`: they're followed, `now`: what they do, in the user's language), `wallpaper` (`shown`: the picture's file, `themes`: it's the theme's own, with its `credit` and `licence`, `key`: the user's one in `"pictures"` that the theme takes, or empty, `now`: an automation's, while it holds) |
| `set` | `key`, `member`?, `value` | null. One setting written into the user's `config.json`, or one entry of an object there; `value` null: back to the default. One the bar doesn't have, or of another kind, isn't written |
| `setPill` | `pill`, `instance`, `key`, `value` | null. One setting in that entry of the pill's, or `opensAs` (`"card"`, `"panel"`) or `sideText`; `value` null or the default itself: taken out. Settings that don't apply any more with it (`"shownWhen"`) go too |
| `setService` | `pill`, `on` | null. Kept for what it does without being on the bar, or not any more (`"services"` in `config.json`). Its `extras` are turned on with it |
| `place` | `{"atHome": true}` or `false`, or `"intoKeyring"` | Where it's kept. The bar's place is the user's home, or its own again; or the places written in `config.json` go into the keyring. It may wait for the user to unlock that. Coordinates are neither given nor set here; `move` sets the bar's place |
| `forget` | | An empty text. The places go, and what the bar remembers; every pill on the bar gets `forget` |
| `preview` | `light`?, `colors` (names and `#rrggbb`), or null | null. They're worn over the theme's until it's null, a theme is saved or the pill stops. Nothing's written |
| `saveTheme` | `name`, `light`, `colors` (all but `clear`), `made`? | `theme`: its name in the config. Written as a theme of the user's, and it's the one that's on. One of the same name and lightness is replaced. Errors: `name` (no letters or digits in it), `builtin` (one of the bar's own) |
| `setKeys` | `part`, `action`, `keys` | null. An action's keys written into the user's `keys.json`: only actions and keys the bar knows, and one of the bar's own (`part` `bar`) needs at least one |
| `apps` | | The installed apps that can have the theme, a list: `app` (its name in `"themeApps"`), `title` (empty for what isn't a program), `needs` (`file`, `line`: what's missing for it to read the theme; without a `file` a command to run once) |
| `setUp` | | What [the set-up](../how-to/install.md) can do by itself: `access` (a list of pairs: an accessibility aid, and whether it's set up), `capture` (whether the capture plugin is loaded, or null where that isn't known) and `command`, to start it with: `--access` or `--capture` goes after it, in a terminal |
| `open` | `"config"`, `"privacy"` | null. The config in the user's editor, or what's kept and sent |

`keys`: `parts`, each with `part` (as in [`keys.json`](keys.md)), `title` (the pill's name, empty for the bar's own) and `actions` (`action`,
`label`, `keys`, `wrong`: what's wrong, in words); `others`, the compositor's own keys (`keys`, `does`, `label` if it's one of the bar's
commands, `note`, `digits`: from and to, when it's several); and `needs`, the `file` and `line` the compositor's config lacks to have the bar's, or null.

```json pill
{"msg": "manage", "request": 1, "command": "get", "data": ["theme", "sizes"]}
{"msg": "manage", "request": 2, "command": "set", "data": {"key": "look", "member": "radius", "value": 8}}
```

## A view

| Field | |
|---|---|
| `root` | The one node everything is in |
| `name` | What a screen reader calls it, and its card's heading |
| `width`? | `XS`, `S` (the default), `M`, `L`, `XL`, `Full` (as wide as the screen has room for) |
| `style`? | `card` (the default: grown out of the box), `panel` (under the bar) or `grown` (the pill itself turns into it, with the box's other tabs beside it in the card, when the pill is at the end of its box the card grows away from; else as `card`). The user's choice wins |
| `focus`? | The `id` of what gets the keyboard when it opens |

A tab uses only `root` and `name`.

Every node has a `type`, and can have:

| Field | |
|---|---|
| `id`? | Its name in the view: what an update replaces, and how the bar knows it again (the keyboard's place, what's typed, how far it's scrolled) |
| `spoken`? | What a screen reader says instead of what it shows ([how to word it](../how-to/write-for-a-screen-reader.md)). `""` on what only shows something: passed by. On a container with nothing to use in it: all of it is one thing (an hour's weather), one stop for the keyboard and said as one |
| `grow`? | Takes the room that's left in its container |
| `extra`? | On a tab: left out when the bar is short of room (the user's `"giveWay": ["shrink <pill>"]`). What's left has to say the most important |
| `only`? | On a tab, in a `line` or `column`: shown only there. `across`: a bar along the top or bottom. `side`: upright on a side bar. `folded`: folded out from one |
| `wheel`? | In a card, or a tab's root: an action for the wheel over it. Its `value` is how many steps, up is more. Only a shorter way: the same has to be there for the keyboard. On a `slider`, ← and → send it too (1 or -1) instead of moving it, so they can go past its end |
| `back`? | In a card: the action Esc sends while the keyboard is in it, instead of closing the card: a step back (an event → its day). The nearest around the keyboard wins; none: Esc closes |

## Elements

`action` is a name of the pill's own: it comes back in an `action` message. `icon` is one of the theme's
by name, or a character of the icon font; one of a family the theme hasn't (`workspace.steam`) is the family's (`workspace`). One with
steps (`battery`, `batteryCharging`, `brightness`) is followed by how far, in %: `battery.45`.

| `type` | Fields | `action` comes with |
|---|---|---|
| `text` | `text`, `size`?, `color`?, `bold`?, `wrap`? | |
| `heading` | `text` | |
| `rolling` | `text`, `size`?, `color`?, `bold`?: a line that takes the room it gets, and moves along in it when it's longer | |
| `rich` | `runs` (`[{"text", "bold"?, "italic"?, "underlined"?, "action"?, "hint"?}]`), `size`?, `color`?, `lines`?: text over several lines, at most `lines`. A run with an `action` is a link: only a shorter way, the same has to be there for the keyboard. `hint`: shown while the pointer is on it, such as where it goes | nothing |
| `glyph` | `icon`, `size`?, `color`?, `breathes`?: it goes fainter and back all the while, for something that's going on | |
| `appIcon` | `app`, `size`?, `faint`?: an app's own icon from the desktop's icon theme, half again as big as text of that size. `app`: the app's id (`firefox`), an icon's name or a picture's path. None there: the theme's `app` icon | |
| `avatar` | `picture`?, `app`?, `icon`, `faint`?: a round picture (a path, or an icon's name) with the app's icon on its corner. No picture: the app's icon; none either: `icon` | |
| `button` | `label`?, `icon`?, `action`, `accent`?, `listens`?: a text ("Press a key…"). Used, it shows that and takes the next key pressed, whatever it does in the bar (one the compositor has never comes); Esc, or going elsewhere, gives it up | nothing; with `listens` the key, as `keys.json` has it (`Super+Shift+r`) |
| `chip` | `label`, `icon`?, `on`, `plain`?, `action`: a choice among several. `plain`, for many: small text without a box or an icon, what's chosen brighter and underlined | true or false |
| `row` | `label`, `value`?, `icon`?, `app`?, `color`?, `action`?: clickable with an `action`. `app`: as in `appIcon`, shown instead of `icon` when there is one | nothing |
| `toggle` | `label`, `icon`?, `on`, `action` | true or false |
| `slider` | `label`, `value`, `min`? (0), `max`? (100), `step`? (1), `text`?, `color`?, `live`?, `action` | the number, in whole `step`s, when it's let go or has rested a moment; with `live`, all the way as it's moved. A `text` that starts with the value (`"8 px"`) follows it meanwhile |
| `textField` | `label`, `placeholder`?, `text`?, `action` (on Enter), `edited`? (an action as it's typed), `icon`?, `picks`?, `ready`?. `picks`: the `id` of `choices` that the arrows, Page Up, Page Down and Enter go to while the keyboard stays in the field; the pill's own keys go before the bar's there. `ready`: in a peek it has the keyboard as soon as that's open, and typing in it opens the full view, where a field with the same `id` goes on with the text | the text |
| `textArea` | `label`, `text`?, `rows`, `action` (on Ctrl+Enter), `edited`? (an action when the typing has rested a moment, or the keyboard goes elsewhere): a text of many lines, `rows` high | the text |
| `secretField` | `label`, `placeholder`?, `action`: never shown, spoken or logged | `{"secret": "…"}` |
| `timeField` | `label`, `minutes` (after midnight), `action` (on Enter, and when it's left with another time) | the minutes |
| `dropDown` | `label`, `options` (`[{"value", "label"}]`), `value`, `action` | the option's `value` |
| `choices` | `items`, `current`?, `rows`, `tiles`?, `empty`?, `at`?, `alone`?, `action`: many to choose from, in a list or as `tiles` (only their `label`, large). Always `rows` rows of text high; `empty` is said when there are none. An item: `{"id", "label", "lead"?, "on"?, "detail"?, "value"?, "icon"?, "app"?, "color"?, "picture"?, "faint"?, "spoken"?}` (`lead` before the label, faint; `on`: the one it's about now, highlighted; `detail` under the label, `value` on the right, `color` the icon's, `picture` a file, `""` while it's made). The bar moves among them; they start at `current` when shown, and when the ids are others. `at`: an action with the id of the one the keys came to, among tiles also the one under the pointer. With `alone` and `at` another `current` moves the keys there. A `textField` `picks` in it and has the keyboard; with `alone` it has it itself | the item's `id` |
| `meter` | `label`, `value` (0 to 1), `text`?, `color`? | With `label` `""` and no `text` it's the line alone, and needs `spoken` |
| `badge` | `count`: on the corner of what it's stacked on | |
| `picture` | `path`, `ratio`?: with one (its width for a height of 1, 0.1 to 10) it's as wide as there's room for, with the whole picture in the middle, and takes that room before there's a picture too (`path` `""`). Without: as big as the file says, or smaller | |
| `cover` | `path`?, `icon`, `rows`? (1, at most 20): a square picture, filled and rounded, that many rows of text high; on a tab as high as an icon. `icon` when there's none. Needs `spoken`, or `""`. In a `grown` card it comes from the one with the same `id` on the tab | |
| `bars` | `values` (0 to 1 each, 1 to 128 of them), `direction`? (`up`, `down` or `center`), `colors` (from where they start to their tip): upright bars beside each other. On a tab as high as that, and beside a card that has `grown` out of another pill of its box they use the room there: taller, or down its side. New `values`, as many, only move them. Needs `spoken`, or `""` | |
| `playhead` | `at`, `length`, `runs`?, `step`? (5), `action`: where in something that plays it is, in seconds. The bar counts on by itself while it `runs`; ← and → go a `step`. Needs `spoken` | where it was moved to, in seconds |
| `separator` | | |

## Containers

| `type` | Fields | |
|---|---|---|
| `column` | `gap`?, `align`?, `children` | One under the other |
| `line` | `gap`?, `align`?, `wrap`?, `children` | Side by side; with `wrap`, over several lines |
| `grid` | `columns`, `gap`?, `children` | Equal columns, filled row by row. The last child, if it `grow`s, takes the columns that are left |
| `table` | `gap`?, `children`: `line`s | One under the other, with their parts under each other too: each column is as wide as its widest. A part that `grow`s takes what's left |
| `stack` | `children` | On top of each other, the last uppermost |
| `scroll` | `rows`, `end`?, `child` | Scrolls when it's higher than that many rows of text. `end`: it's shown from its end, and stays there as more comes, until the user scrolls up |
| `frame` | `color`?, `padding`?, `child` | A background |
| `tinted` | `color`, `at`?, `length`?, `runs`?, `child` | A tab's root, or a root `press`'s child: all of the tab in that colour, paler on a light theme, with text that reads on it. With a `length`, a line along it shows how far it is, as in `playhead` |
| `press` | `action`, `aside`?, `child` | Anything, made clickable. `aside`: an action for a click with the middle or right button, only a shorter way to something else there. As a tab's root: a click is its action, not its card (that opens on hover, or by `open`). Further in on a tab: that part's own click, only a shorter way |
| `group` | `current`, `arrows`?, `children` | One keyboard stop: the arrows move inside it, `current` is the `id` it's on, or where it starts: while the keyboard is in it the bar knows better. With `arrows`, an action, they're told to the pill instead (`left`, `right`, `up`, `down`), which says what's `current` then; the keyboard goes along. A view's `focus` on the group is on that part |

`gap` and `padding` are 2 when left out. `align` is `start` (the default), `center`, `end` or `fill`.

## Drawings and surfaces

`drawing` has a `width` and `height` of its own, which the bar scales to the room it gets, `shapes`, and
`areas`?: the parts that can be used, each a keyboard stop (`x`, `y`, `width`, `height`, `action`, `spoken`).

| `shape` | Fields |
|---|---|
| `rect` | `x`, `y`, `width`, `height`, `radius`?, paint |
| `circle` | `x`, `y` (its middle), `radius`, paint |
| `path` | `d` (as in SVG), paint |
| `text` | `x`, `y`, `text`, `size`?, `color`?, `anchor`? (`start`, `middle`, `end`) |

Paint is `fill`?, `stroke`?, `strokeWidth`? and `opacity`? (0 to 1). A fill is a colour, or a gradient:

```json pill
{"msg": "show", "place": {"instance": "weather"}, "part": "peek", "view": {"name": "Weather", "root": {"type": "drawing", "spoken": "Warmer until three", "width": 100, "height": 40, "shapes": [{"shape": "path", "d": "M0 30 L60 5 L100 20 L100 40 L0 40 Z", "fill": {"colors": ["accent", "clear"], "from": [0, 0], "to": [0, 40]}}]}}}
```

`bars` that move are shown once and then updated:

```json pill
{"msg": "show", "place": {"instance": "cava"}, "part": "tab", "view": {"name": "Audio bars", "root": {"id": "bars", "type": "bars", "spoken": "", "values": [0, 0.5, 1], "direction": "up", "colors": ["accent", "highlight", "warning"]}}}
{"msg": "update", "place": {"instance": "cava"}, "part": "tab", "nodes": [{"id": "bars", "type": "bars", "spoken": "", "values": [0.1, 0.4, 0.9], "direction": "up", "colors": ["accent", "highlight", "warning"]}]}
```

`surface` (`rows`, `action`, `still`?, `path`?, `width`?, `height`?, `frame`?) is the pill's own pixels, as a map has. It's as wide as there's
room for and `rows` rows of text high. `path` is a file with `width` × `height` pixels of four bytes (blue, green, red, alpha; the colours
multiplied by it), row by row and nothing else. Write each to another name and rename it, then send the node again (an `update`) with another `frame`.
Keep the file in `$XDG_RUNTIME_DIR`. `action` comes back with a text, its numbers in the surface's pixels:

| Text | When |
|---|---|
| `size 800 600 1` | It has got its room, or another: width, height, and how many pixels go on one of the layout's. Draw that size |
| `drag -4 10` | It was dragged, so far since the last one |
| `zoom 1 300 200` | Steps of the wheel (up is more), and where |
| `press 300 200` | The right button |
| `key left` | `left`, `right`, `up`, `down`, `pageup`, `pagedown`, `home`, `end`, `plus`, `minus`, `equal`, while the keyboard is on it |

With `still` only `size` comes, and the keyboard passes it by. In a popup nothing comes: it has no surfaces.

`pad` (`width`, `height`, `shapes`, `x`?, `y`?, `step`?, `action`) is a drawing to point in, such as a colour to pick. The bar marks
`x` and `y` (0 to 1, across and down) and moves the mark with the pointer and the arrows, an arrow by `step` (0.02). With only one of them it
moves only that way. `action` comes as it's moved, with a text: `0.25 0.8`. `spoken` says what's there, in words; send it anew as that changes.

## Looks

- **Colours**: by role: `bg`, `bgRaised`, `bgHigh`, `bgSelect`, `border`, `text`, `textSoft`, `textDim`,
  `textFaint`, `textOnAccent`, `accent`, `highlight`, `success`, `warning`, `error`, `buttonText`,
  `buttonHover`, `focused`, `urgent`, `muted`. By hue: `red`, `orange`, `yellow`, `green`, `aqua`, `blue`,
  `purple`. And `clear`. A role where it means something, a hue where things are told apart. One that belongs to the data: `{"data": "#1c6bba"}`.
- **Steps**, for `gap` and `padding`: 0, 0.5, 1, 1.5, 2, 3, 4, 6, 8 (one is 4 px at 100 %).
- **Text sizes**: `tiny`, `small`, `body` (the default), `medium`, `title`, `display`.

## What's refused, what's reported

A refused view isn't drawn: the last good one stays, and the log says why. A reported one is drawn.

| Refused | |
|---|---|
| Too big | Over 2000 parts (each of the `choices` is one), 32 inside each other, or 5000 shapes and areas; a line over 1 MiB |
| Ids | One that's there twice, also among an element's `choices`; a field, a scroll or `choices` without one; an update of one that isn't there |
| Looks | A bare `#rrggbb`, a data colour that isn't one, a gap or padding that's no step |
| Numbers | A meter or opacity outside 0 to 1, a picture's `ratio` outside 0.1 to 10, a slider whose `min` isn't below its `max` or whose `step` isn't above 0, `minutes` of 1440 or more, no columns or rows, a drawing or surface without a size, a number too big to draw with |
| Empty | A button with neither label nor icon, a gradient of fewer than two colours |

| Reported | |
|---|---|
| No `spoken` | A button with only an icon, a `surface`, `press`, `picture`, `cover`, `playhead`, `bars`, `pad` or `drawing` (`""` when it's only for show) or area; a field without a label |
| No `name` | On the view |
| Names that aren't there | A colour the theme doesn't have, `focus`, `current` or `picks` of an unknown `id` |

## The simple form

A shorter way to write a small pill, used by `python/ostrobar.py`. A pill speaks it unless its `<Name>Config.json` has
`"api": 1`. Each line is all it shows:

```json simple
{"text": "42%", "icon": "folder", "color": "warning", "card": {"title": "Disks", "width": "S", "items": [{"type": "bar", "label": "/", "value": 0.42}]}}
```

It gets `{"event": "open"}`, `{"event": "click", "button": "middle"}` and
`{"event": "action", "action": "refresh", "value": …}`.

With `"hidden": true`, or neither `text` nor `icon`, the pill isn't on the bar. Without a `card`, a left click goes to the pill.

These are the items a card can have. Each may also have `spoken`, the text for a screen reader.

| `type` | Fields |
|---|---|
| `text` | `text`, `style` (`bold`, `dim`, `soft`), `color` |
| `heading` | `text` |
| `row` | `label`, `value`, `icon`, `color`, `action` (makes the row clickable) |
| `bar` | `label`, `value` (0 to 1), `text`, `color` |
| `buttons` | `buttons`: a list, each with `label`, `icon`, `action`, `accent` |
| `toggle` | `label`, `icon`, `on`, `action` |
| `slider` | `label`, `value`, `min` (0), `max` (100), `step` (1), `text`, `color`, `action` |
| `list` | `items`: a list of rows. `show` (8): how many are seen before it scrolls |
| `separator` | |

A `width` is `XS`, `S`, `M`, `L` or `XL`. A number of pixels becomes the nearest of them. A colour is one of the theme's, by name, or
`#rrggbb`. Any other gives the usual colour.
