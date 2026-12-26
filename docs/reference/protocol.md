# The protocol

This page is for those who make a pill, or change the bar. It describes the messages between them, version 1.

If you are new to this, begin with [developing ostrobar](../developing.md#how-it-fits-together), which explains the words. For something small, use
[the simple form](#the-simple-form) instead.

- [The basics](#the-basics)
- [How the user wants things written](#how-the-user-wants-things-written)
- [From the bar to the pill](#from-the-bar-to-the-pill)
- [From the pill to the bar](#from-the-pill-to-the-bar)
- [A view](#a-view)
- [Elements](#elements)
- [Containers](#containers)
- [Drawings and your own pixels](#drawings-and-your-own-pixels)
- [Colours, spaces and text sizes](#colours-spaces-and-text-sizes)
- [What's refused, what's reported](#whats-refused-whats-reported)
- [Popups](#popups)
- [Limits for a pill](#limits-for-a-pill)
- [Without being on the bar](#without-being-on-the-bar)
- [Shown, hidden and away](#shown-hidden-and-away)
- [Misspelled settings](#misspelled-settings)
- [Private things](#private-things)
- [How the settings are shown](#how-the-settings-are-shown)
- [For the set-up](#for-the-set-up)
- [Managing the bar](#managing-the-bar)
- [The simple form](#the-simple-form)

Sending things to other pills has [a page of its own](sharing.md).

## The basics

The bar starts the pill. The pill reads messages from stdin and writes its own to stdout. Each message is one line of JSON in UTF-8, at most 1 MiB. What the pill writes to stderr ends up in
the bar's log.

The program is a file called `pill` in the pill's folder. Write `"api": 1` in its `<Name>Config.json`. Without that, the bar expects [the simple form](#the-simple-form).

The bar says hello, with the pill's settings in `instances`. This pill has one entry, called `disks`:

```json bar
{"msg": "hello", "api": 1, "pill": "disks", "instances": {"disks": {"warnAt": 0.85}}, "surroundings": {"language": "en", "locale": "en_GB", "dateTime": {"clock": "24h"}, "units": {"temperature": "celsius"}, "theme": "nord/dark", "light": false, "reduceMotion": false, "colors": {"text": "#ECEFF4"}}, "stateDir": "/home/ada/.local/state/ostrobar/pills/disks"}
```

The pill answers, and shows its tab and its peek. In `place`, it uses the name from `instances`:

```json pill
{"msg": "hello", "api": 1, "commands": ["refresh"]}
{"msg": "show", "place": {"instance": "disks"}, "part": "tab", "view": {"title": "Disks", "root": {"type": "text", "id": "used", "text": "42%"}}}
{"msg": "show", "place": {"instance": "disks"}, "part": "peek", "view": {"title": "Disks", "root": {"type": "column", "children": [{"type": "meter", "label": "/", "value": 0.42}, {"type": "button", "label": "Check again", "action": "refresh"}]}}}
```

Someone presses the button:

```json bar
{"msg": "action", "place": {"instance": "disks", "screen": "DP-1"}, "action": "refresh"}
```

The pill sends only what has changed:

```json pill
{"msg": "update", "place": {"instance": "disks"}, "part": "tab", "nodes": [{"type": "text", "id": "used", "text": "43%"}]}
```

The bar takes care of the cursor, the keyboard, Esc, and opening and closing cards. It doesn't wait for the pill.

**Some fields are the same everywhere:**

| Field | What it is |
|---|---|
| `place` | Where something is: `instance` (which of the pill's entries in the settings), `screen`, and `tab` for a pill with several tabs. From a pill, no `screen` means all of them |
| `part` | `tab` (on the bar), `peek` (the small card) or `full` (the full card). A card that stays open after a click is **pinned** |
| `request` | A number chosen by the one that asks. The answer has the same number |

A `?` after a field means that it can be left out.

**Old and new versions work together.** A message, element or field that isn't known is ignored. The version, `api`, only changes when that isn't enough.

## How the user wants things written

The bar tells each pill how the user wants dates, times and temperatures, in `surroundings`. The bar has already worked out what follows from the language, so these are never empty:

| Field | Values |
|---|---|
| `dateTime.clock` | `12h` or `24h` |
| `dateTime.date` | A pattern, such as `yyyy-MM-dd` or `d MMM yyyy`. [What the letters mean](../how-to/dates-and-units.md) |
| `dateTime.weekStart` | A day, such as `monday` |
| `dateTime.weekNumbers` | `true` or `false` |
| `units.temperature` | `celsius` or `fahrenheit` |

- An entry can have its own `dateTime` and `units` among its settings. Use those first. An empty value there means that the user hasn't chosen.
- Calculate and send with milliseconds since 1970 and °C. Only change them when you show them.
- In Rust, the kit does all of this: `DateTimeFormat` and `Units`. In Python, use `pill.time()`, `pill.date()`, `pill.percent()` and `pill.temperature()`.
- The bar writes the times in a `timeField` and the percentages of a `meter` by itself.

## From the bar to the pill

**Starting and stopping:**

| `msg` | Fields | What it means |
|---|---|---|
| `hello` | `api`, `pill`, `instances`, `surroundings`, `stateDir` | The first message. `instances` has the settings of each entry, with the usual values filled in. `stateDir` is a folder where the pill can save things |
| `settings` | `instances` | The settings have changed |
| `surroundings` | `surroundings` | [Something around the pill](#surroundings) has changed |
| `ping` | `request` | Answer with `pong`, to show that the pill hasn't stopped responding |
| `showSettings` | `pill`, `instance` | Only to a pill that manages the bar: the user wants to change this pill's settings |
| `forgetUser` | | The user wants to delete what is saved about them. Delete what is listed under `"storedData"` in `<Name>Config.json` |
| `bye` | | Time to stop. The pill has a moment to do so |

**What the user does:**

| `msg` | Fields | What it means |
|---|---|---|
| `visible` | `visible`, `userAway` | [Whether the pill is shown, and whether the user is away](#shown-hidden-and-away) |
| `prepare` | `place` | The cursor or the keyboard has come to the tab, so a card may open soon |
| `opened` | `place`, `part`, `rows` | A card has opened. `rows` is how many rows of text there is room for. A pill with only a peek gets `peek` when it is pinned too |
| `closed` | `place`, `byTab`? | The card has closed. `byTab` is true if it was by a click on the tab |
| `action` | `place`, `action`, `value`? | Something in the view was used. [What `value` is](#elements) depends on the element |
| `click` | `place`, `button` | A click on the tab that doesn't open or close a card: `left`, `middle` or `right` |
| `key` | `place`, `action`, `at`? | One of the pill's own shortcuts was pressed in its pinned card. `at` is the `id` of what the keyboard is on. Letters typed in a field aren't sent |
| `call` | `request`, `command`, `args` | A [command](commands.md) from outside. Answer with `reply` within 10 seconds |
| `popupGone` | `place`, `group`?, `id` | A [popup](#popups)'s time is up |

A pill's shortcuts are in `"keys"` in its `<Name>Config.json`, such as `{"mail.reply": ["r"]}`. The user can change them.

**Where the user is, and saving settings:**

| `msg` | Fields | What it means |
|---|---|---|
| `location` | `location` | Where the bar is: `name`, `lat` and `lon`. Only sent to pills that ask for it with `needs`. It is null if it can't be read |
| `saved` | `request`, `outcome` | How a `setBarLocation` or `keep` went |

- If the location is the user's home, it has `"home": true` and its name is only the word for home. Don't show more than that. If the user has chosen to hide exactly where home is, the position is rounded.
- `outcome` is `keyring` or `config` when it was saved, depending on where. Otherwise it is `locked` (the keyring wasn't unlocked), `keyringNotRunning`, `refused` or `failed`. The new `location`
  or `settings` come first.

**For pills that use [Share](sharing.md) or [manage the bar](#managing-the-bar):**

| `msg` | Fields | What it means |
|---|---|---|
| `receivers` | `request`, `receivers` | Who can receive something |
| `sent` | `request`, `id`, `info` | How sending went. `id` is null if it wasn't taken |
| `state` | `request`, `state` | How it is going with something you sent |
| `answer` | `request`, `by`, `answer`, `last` | An answer to your question |
| `parcel` | `request`, `receiver`, `id`, `from`, `parcel` | Something for you. Answer with `receipt` |
| `withdraw` | `receiver`, `id` | The sender takes it back |
| `parcelState` | `request`, `receiver`, `id` | How is it going with this? Answer with `parcelState` |
| `question` | `request`, `receiver`, `question`, `data` | A question for you. Answer with `answer` |
| `managed` | `request`, `result` | The answer to `manage`: `{"Ok": …}` or `{"Err": "why"}` |
| `barChanged` | | Something that `manage` gives may have changed. Ask again |

### Surroundings

| Field | What it is |
|---|---|
| `language`, `locale` | Such as `sv` and `sv_SE` |
| `dateTime`, `units` | [How the user wants things written](#how-the-user-wants-things-written) |
| `theme`, `light` | The theme's name, and whether it is a light one |
| `colors` | The theme's colours as `#rrggbb`, for a pill that draws its own pixels |
| `reduceMotion` | `true` if nothing should move by itself |
| `screenReader`? | `true` if a screen reader is running. Things that move by themselves can wait until the user asks for them |
| `keys` | The pill's shortcuts, as they are now |
| `mode`? | The bar's [mode](../how-to/bar-modes.md): its `name`, and its `settings` |
| `runsInBackground`? | `true` if the pill runs [without being on the bar](#without-being-on-the-bar) |

## From the pill to the bar

**Starting:**

| `msg` | Fields | What it does |
|---|---|---|
| `hello` | `api`, `commands`?, `receivers`?, `manages`?, `needs`? | Answers the bar's `hello`. `commands` are the pill's [commands](commands.md), `receivers` what it [takes from other pills](sharing.md#receive-something). `"needs": ["location"]` asks for the user's location. Send it again if something in it changes |
| `pong` | `request` | Answers `ping` |
| `reply` | `request`, `ok`, `text` | Answers `call` |

**Showing things:**

| `msg` | Fields | What it does |
|---|---|---|
| `show` | `place`, `part`, `view` | Shows a [view](#a-view) |
| `update` | `place`, `part`, `nodes` | Replaces the elements that have the same `id`. If one of them is wrong, none are replaced |
| `hide` | `place` | Removes the pill from the bar, and forgets its cards. To bring it back, `show` the tab and the cards again |
| `settingsProblems` | `instance`, `problems` | Something is wrong with an entry's settings, such as two that don't fit together. `problems` is a list of texts in the user's language, at most 8 of 300 characters each. An empty list means that all is well again. ⚠ on the bar shows them, with a button that opens the settings |
| `tabs` | `place`, `tabs` | Gives an entry several tabs, each with its own cards. `tabs` is a list of names, in order. Then `show` each of them with its name as `tab` in `place`. At most 64, each with a name of its own of at most 64 bytes |
| `open` | `place`, `part` | Opens its card. Without a `screen`, on the one the user is on |
| `close` | `place`, `away`? | Closes its card. Use `away` when a window is about to take over, so that the bar lets go of the keyboard |
| `popups` | `place`, `popups` and [more](#popups) | Shows popups |
| `indicate` | `icon`, `level`, `text`, `off`? | Shows a level, such as the volume, on the screen for a moment. It is only shown where the bar can't be seen. `level` is 0 to 1, and `off` makes it faint |
| `large` | `text`, `spoken`? | Shows up to 4 characters in the middle of the screen, as large as possible, such as a countdown. It stays until the next one, and an empty `text` removes it |
| `announce` | `place`, `text` | Has a screen reader say that something has changed in the open card. Only use it for what the user would want to be told |

**Saving things:**

| `msg` | Fields | What it does |
|---|---|---|
| `set` | `instance`, `setting`, `value` | Changes one of the pill's own settings, in the user's `config.json`. Null goes back to the usual value |
| `keep` | `request`, `instance`, `setting`, `value` | The same for a secret setting, which is saved in the keyring. `value` is `{"secret": "…"}`, and an empty one removes it. The setting must be listed under `"secrets"` in `<Name>Config.json` |
| `setBarLocation` | `request`, `location` | Changes the bar's location, to one that the user has chosen in the pill's card. It must come within 5 seconds of an `action`, and only once for each. The pill must have asked for the location with `needs` in its `hello` |

`keep` and `setBarLocation` are answered with `saved`. The user may have to unlock the keyring first.

**For [Share](sharing.md) and [managing the bar](#managing-the-bar):**

| `msg` | Fields | What it does |
|---|---|---|
| `receivers` | `request`, `type` | Asks who can receive this type |
| `send` | `request`, `to`, `parcel` | Sends something |
| `withdraw` | `to`, `id` | Takes it back. If the receiver isn't there right now, it is told when it has started |
| `state` | `request`, `to`, `id` | Asks how it is going |
| `ask` | `request`, `question`, `data` | Asks all pills that can answer |
| `receipt` | `request`, `info`, `reason`? | Answers `parcel` |
| `parcelState` | `request`, `state` | Answers `parcelState` |
| `answer` | `request`, `answer` | Answers `question` |
| `manage` | `request`, `command`, `data` | Reads or changes the bar's settings |

## A view

A view describes what to show.

| Field | What it is |
|---|---|
| `root` | The element that contains all the others |
| `title` | The card's heading, and what a screen reader calls it |
| `width`? | `XS`, `S` (the usual), `M`, `L`, `XL` or `Full` |
| `style`? | How it opens. The user can choose something else |
| `focus`? | The `id` of what gets the keyboard when it opens |

A tab only uses `root` and `title`.

| `style` | How it opens |
|---|---|
| `card` | It grows out of the box. This is the usual |
| `panel` | It opens below the bar |
| `grown` | The pill itself becomes the card. This only works for a pill at the end of its box. Otherwise it is a `card` |

**All elements can have these fields:**

| Field | What it is |
|---|---|
| `id`? | Its name. It is needed for `update`, and lets the bar remember where the keyboard is, what is typed and how far it is scrolled |
| `spoken`? | [What a screen reader says](../how-to/write-for-a-screen-reader.md) instead of the text. `""` skips a decoration. On a container where nothing can be used, the whole container is read as one thing |
| `spokenDetails`? | What a screen reader says after the name, for what its user doesn't always want to hear |
| `announce`? | In a card: `true` for a result or an error. A screen reader says it when it appears or changes while the card is open |
| `grow`? | Takes the space that is left |
| `onEscape`? | In a card: an action that Esc sends instead of closing the card, for going back a step |
| `wheel`? | An action for the mouse wheel. `value` is the number of steps, where up is positive. There must be another way to do the same thing. On a `slider`, ← and → send it too |
| `extra`? | On a tab: left out when there is too little room. Keep the most important |
| `only`? | On a tab, in a `line` or `column`: only shown in one place. `across` is a bar at the top or bottom, and `side` is a side bar. `folded` is a pill that is folded out from a side bar |

## Elements

`action` is a name that you choose. When the element is used, it comes back in an `action` message, sometimes with a `value`.

`icon` is the name of one of the theme's icons, or a character from the icon font. Some icons have levels, given in %: `battery.45`. That works for `battery`, `batteryCharging` and `brightness`. For a name such as
`workspace.steam` that the theme doesn't have, `workspace` is used.

### Text

| `type` | Fields | What it is |
|---|---|---|
| `text` | `text`, `size`?, `color`?, `bold`?, `wrap`? | Text. `wrap` allows several lines |
| `heading` | `text` | A heading |
| `rich` | `runs`, `size`?, `color`?, `lines`? | Text with several styles, on at most `lines` lines. Each run has `text`, and can have `bold`, `italic`, `underlined`, `action` (makes it a link) and `hint` (shown under the cursor). A link must have another way to do the same thing |
| `marquee` | `text`, `size`?, `color`?, `bold`? | A line that scrolls when it is too long |

### Icons and pictures

| `type` | Fields | What it is |
|---|---|---|
| `glyph` | `icon`, `size`?, `color`?, `breathes`? | An icon. `breathes` makes it fade in and out while something is going on. On a tab, the icon turns to `buttonHover` under the cursor and while the card is open. That is so if it has no `color`, or one of `text`, `textSoft`, `textDim` and `buttonText` |
| `appIcon` | `app`, `size`?, `faint`? | An app's icon. `app` is its id (`firefox`), an icon's name or a path |
| `avatar` | `picture`?, `app`?, `icon`, `faint`? | A round picture with the app's icon in the corner. Without a picture, the app's icon is used, and then `icon` |
| `picture` | `path`, `ratio`? | A picture. `ratio` is its width divided by its height, from 0.1 to 10. With it, the space is kept free even before there is a picture |
| `cover` | `path`?, `icon`, `rows`? | A square picture, as high as `rows` rows of text (1 to 20). `icon` is shown when there is none |
| `badge` | `count` | A number on the corner of something, in a `stack` |

### Things to press and choose

| `type` | Fields | `value` in the action |
|---|---|---|
| `button` | `label`?, `icon`?, `action`, `accent`?, `keyPrompt`? | None. With `keyPrompt`, it waits for the next key and sends it, such as `Super+Shift+r`. `keyPrompt` is the text to show meanwhile |
| `row` | `label`, `value`?, `icon`?, `app`?, `color`?, `action`? | None. It can only be pressed if it has an `action`. `app` shows an app's icon |
| `chip` | `label`, `icon`?, `on`, `plain`?, `action` | `true` or `false`. One of several choices. `plain` makes it small, without a box |
| `toggle` | `label`, `icon`?, `on`, `action` | `true` or `false` |
| `slider` | `label`, `value`, `min`? (0), `max`? (100), `step`? (1), `text`?, `color`?, `live`?, `action` | The number, when the user lets go. With `live`, all the time. If `text` starts with the value, as in "8 px", it changes as the slider moves |
| `dropDown` | `label`, `options`, `value`, `action` | The chosen one's `value`. Each option has a `value` and a `label` |
| `choices` | [See below](#choices) | The chosen one's `id` |

A `chip`, `toggle`, `slider`, `dropDown`, `timeField` or `pad` shows what the user chose at once. If the view doesn't say the same after three seconds, it goes back to what the view says. So send the view again when you have changed something, and do nothing if you couldn't.

### Fields to type in

| `type` | Fields | `value` in the action |
|---|---|---|
| `textField` | `label`, `placeholder`?, `text`?, `action`, `edited`?, `icon`?, `picks`?, `focusInPeek`? | The text, on Enter. `edited` is another action, sent while the user types |
| `textArea` | `label`, `text`?, `rows`, `action`, `edited`? | The text, on Ctrl+Enter. It has many lines. `edited` is sent when the user pauses or leaves the field |
| `secretField` | `label`, `placeholder`?, `action` | `{"secret": "…"}`. It is never shown, spoken or logged |
| `timeField` | `label`, `minutes`, `action` | Minutes after midnight, on Enter or when the user leaves the field |

- `picks` is the `id` of some `choices`. The arrow keys and Enter then choose there while the user types.
- With `focusInPeek`, a field in the peek gets the keyboard at once. When the user types, the full card opens, and the field with the same `id` there continues.

### Things that show a value

| `type` | Fields | What it is |
|---|---|---|
| `meter` | `label`, `value`, `text`?, `color`? | A bar that is filled from 0 to 1. Without `text`, it shows the percentage. With an empty `label` and no `text`, it is only the line |
| `bars` | `values`, `direction`?, `colors` | 1 to 128 bars next to each other, each from 0 to 1. `direction` is `up`, `down` or `center`. `colors` go from the bottom to the tip |
| `playhead` | `at`, `length`, `runs`?, `step`? (5), `action` | How far something has played, in seconds. It counts by itself while it `runs`. The action's `value` is where the user moved it. ← and → move it by `step` |
| `separator` | | A line between things |

`bars` are shown once and then updated:

```json pill
{"msg": "show", "place": {"instance": "cava"}, "part": "tab", "view": {"title": "Audio bars", "root": {"id": "bars", "type": "bars", "spoken": "", "values": [0, 0.5, 1], "direction": "up", "colors": ["accent", "highlight", "warning"]}}}
{"msg": "update", "place": {"instance": "cava"}, "part": "tab", "nodes": [{"id": "bars", "type": "bars", "spoken": "", "values": [0.1, 0.4, 0.9], "direction": "up", "colors": ["accent", "highlight", "warning"]}]}
```

### Choices

`choices` is a list, or tiles, with many things to choose from.

| Field | What it is |
|---|---|
| `items` | The things to choose from |
| `rows` | How high it is, in rows of text. It is always that high |
| `action` | Sent with the chosen one's `id` |
| `tiles`? | Shows them as tiles, with only a large `label` |
| `marked`? | The `id` to start at |
| `empty`? | The text when there are none |
| `markMoved`? | An action that is sent when the user moves to another one |
| `takesFocus`? | It has the keyboard itself. Otherwise a `textField` with `picks` controls it |

Each item has an `id` and a `label`, and can have:

| Field | What it is |
|---|---|
| `lead` | Faint text before the label |
| `detail` | Text under the label |
| `value` | Text on the right |
| `icon`, `color`, `app` | An icon and its colour, or an app's icon |
| `picture` | A file. Empty while the picture is being made |
| `on` | `true` for the one that is in use now |
| `faint` | `true` to make it less visible |
| `spoken` | For a screen reader |

## Containers

| `type` | Fields | What it does |
|---|---|---|
| `column` | `gap`?, `align`?, `children` | Puts things below each other |
| `line` | `gap`?, `align`?, `wrap`?, `children` | Puts things next to each other. `wrap` allows several lines |
| `grid` | `columns`, `gap`?, `children` | Columns that are equally wide. If the last child has `grow`, it takes the columns that are left |
| `table` | `gap`?, `children` | Rows, each a `line`, where the columns line up |
| `stack` | `children` | Puts things on top of each other. The last is on top |
| `scroll` | `rows`, `end`?, `child` | Scrolls when it is higher than `rows` rows of text. With `end`, it starts at the bottom and stays there, as in a chat |
| `frame` | `color`?, `padding`?, `child` | Adds a background. As a tab's root, or directly inside a `press` that is, it covers the whole tab, and `padding` is not used |
| `tinted` | `color`, `at`?, `length`?, `runs`?, `child` | Colours the whole tab. With `length`, a line shows how far something has come, as in `playhead`. It has to be the tab's root, or directly inside a `press` that is |
| `press` | `action`, `aside`?, `child` | Makes anything clickable. `aside` is an action for the middle and right buttons. As a tab's root, a click sends the action instead of opening the card |
| `group` | `current`, `arrowAction`?, `children` | One stop for the Tab key. The arrow keys move inside it. `current` is the `id` to start at. With `arrowAction`, the pill decides where they go: `value` is `left`, `right`, `up` or `down` |

`gap` and `padding` are 2 if you leave them out. `align` is `start` (the usual), `center`, `end` or `fill`.

## Drawings and your own pixels

### `drawing`

A drawing is made of shapes. You choose its `width` and `height`, and the bar scales it to fit.

| `shape` | Fields |
|---|---|
| `rect` | `x`, `y`, `width`, `height`, `radius`? |
| `circle` | `x`, `y` (the centre), `radius` |
| `path` | `d`, as in SVG |
| `text` | `x`, `y`, `text`, `size`?, `color`?, `anchor`? (`start`, `middle` or `end`) |

All but `text` can have `fill`, `stroke`, `strokeWidth` and `opacity` (0 to 1). A fill is a colour, or several that blend into each other:

```json pill
{"msg": "show", "place": {"instance": "weather"}, "part": "peek", "view": {"title": "Weather", "root": {"type": "drawing", "spoken": "Warmer until three", "width": 100, "height": 40, "shapes": [{"shape": "path", "d": "M0 30 L60 5 L100 20 L100 40 L0 40 Z", "fill": {"colors": ["accent", "clear"], "from": [0, 0], "to": [0, 40]}}]}}}
```

To make parts of it clickable, add `areas`. Each has `x`, `y`, `width`, `height`, `action` and `spoken`.

### `pad`

A drawing to point in, such as for picking a colour.

| Field | What it is |
|---|---|
| `width`, `height`, `shapes` | As in a drawing |
| `x`?, `y`? | Where the mark is, from 0 to 1. With only one of them, it only moves that way. At least one is needed |
| `step`? | How far an arrow key moves it. Usually 0.02 |
| `action` | Sent all the time while it moves, with a text such as `0.25 0.8` |

Say where it is in `spoken`, and send it again when that changes.

### `surface`

Pixels that the pill draws itself, such as a map.

| Field | What it is |
|---|---|
| `rows` | How high it is, in rows of text. It is as wide as there is room for |
| `path`? | A file with the pixels |
| `width`?, `height`? | The size of the picture, in pixels |
| `frame`? | A number. Change it when there is a new picture |
| `viewOnly`? | The user can't do anything with it. Only `size` is sent |
| `action` | Sent with a text, as below |

The file has only pixels, row by row, with four bytes for each: blue, green, red and alpha. The colours are multiplied by alpha. Keep it in `$XDG_RUNTIME_DIR`. For each new picture, write a file with another name, rename it, and send an `update` with a
new `frame`.

| Text in the action | What it means |
|---|---|
| `size 800 600 1` | Its size: width, height and scale. Draw the picture in this size |
| `drag -4 10` | It was dragged this far since the last time |
| `zoom 1 300 200` | The wheel was turned, and where. Up is positive |
| `press 300 200` | The right button was pressed there |
| `key left` | A key: `left`, `right`, `up`, `down`, `pageup`, `pagedown`, `home`, `end`, `plus`, `minus` or `equal` |

A popup can't have a surface.

## Colours, spaces and text sizes

**Colours** are names, so that they follow the theme. Use one from the first row where it means something, and one from the second row to tell things apart.

| | |
|---|---|
| With a meaning | `bg`, `bgRaised`, `bgHigh`, `bgSelect`, `border`, `text`, `textSoft`, `textDim`, `textFaint`, `textOnAccent`, `accent`, `highlight`, `success`, `warning`, `error`, `buttonText`, `buttonHover`, `focused`, `urgent`, `muted` |
| Only colours | `red`, `orange`, `yellow`, `green`, `aqua`, `blue`, `purple` |
| No colour | `clear` |

[What each is used for](theme-files.md#colours). If a colour belongs to the data, such as a bus line's, write `{"data": "#1c6bba"}`.

**Spaces**, for `gap` and `padding`, are one of 0, 0.5, 1, 1.5, 2, 3, 4, 6, 8. One is 4 pixels at 100 %.

**Text sizes** are `tiny`, `small`, `body` (the usual), `medium`, `title` and `display`.

## What's refused, what's reported

If there is a serious fault in a view, it is **refused**: the last good one stays, and the log says why. If the fault is small, the view is shown and the fault is **reported** in the log.

| Refused | |
|---|---|
| Too large | More than 2000 elements (each of the `choices` counts), more than 32 inside each other, or more than 5000 shapes and areas. Also more than 8 popups |
| A wrong `id` | The same `id` twice, also among the `choices` or the popups, or an `update` of one that doesn't exist. Fields, `scroll` and `choices` must have an `id` |
| A wrong colour or space | A bare `#rrggbb`, a data colour that isn't a colour, or a space that isn't one of the steps |
| A wrong number | Outside its limits, such as a `meter` above 1, `minutes` from 1440 and up, or a slider whose `min` isn't below its `max`. Also no columns or rows, or a drawing without a size |
| Something empty | A button with neither text nor icon, a blend of fewer than two colours, or a `pad` with neither `x` nor `y` |

| Reported | |
|---|---|
| No `spoken` | On something that can be used: a button with only an icon, a `surface`, `press`, `playhead`, `pad` or area. It always needs words |
| No `spoken`, not even `""` | On a `picture`, `cover`, `bars`, `drawing`, or a `meter` with an empty `label`. Use `""` if it is only decoration |
| An empty `label` | On a field without `spoken`, or on one of the `choices` |
| An empty `title` | On the view |
| A name that doesn't exist | A colour that the theme doesn't have, or an unknown `id` in `focus`, `marked`, `picks` or a group's `current` |

## Popups

Popups are small views that open by themselves, such as a notification. They are shown next to the pill, and wait while a card is open on that screen. If the pill isn't there, they are
shown in the top right corner.

```json pill
{"msg": "popups", "place": {"instance": "mail"}, "popups": [{"id": "7", "seconds": 6, "view": {"root": {"type": "text", "text": "Lunch?"}, "title": "Mail from Anna: Lunch?"}}]}
```

The message always has all the popups that should be there, at most 8. Those that aren't in it disappear.

| Field | What it is |
|---|---|
| `popups` | The popups |
| `more`? | An element after the last one, such as a button with "+3" |
| `group`? | A name, to keep some popups apart from others in a place of their own |
| `spot`? | Where the group is: `corner` (`top-right`, `top-left`, `bottom-right` or `bottom-left`), `x`? and `y`? in pixels from it, and `screen`? |
| `over`? | Also shows them over a fullscreen window |
| `captured`? | Whether they are in screenshots and recordings. Without it, the user's setting decides. If the user has hidden your pill, they are never shown |

**Each popup has:**

| Field | What it is |
|---|---|
| `id` | Its name. Use the same one to change it |
| `view` | What it shows. If it has `focus`, it gets the keyboard, for typing in. If the user goes elsewhere, the `onEscape` action is sent |
| `seconds`? | How long it stays. Then `popupGone` is sent, and you remove it from the list. The time stops while the cursor is on it, and then starts from the beginning. It also stops while an open card hides it, and then goes on. Without it, the popup stays |
| `urgent`? | Gives it a red border, and a screen reader says it at once |
| `unspoken`? | A screen reader doesn't say it |

When something in a popup is used, you only get its `action`. Let the name say which popup it was.

## Limits for a pill

A pill that misbehaves shouldn't disturb anything else, so the bar limits it:

| | Limit | What happens |
|---|---|---|
| Memory | 512 MB | The pill is stopped |
| Processor | One core | The pill is slowed down |
| Messages | 200 at once, then 100 per second. Each 8 KB counts as one more | The bar reads more slowly |
| Lines in the log | 50 at once, then 2 per second | The rest are left out |
| Answering `ping` | 5 seconds. It is sent once a minute, and when the pill is clicked | The pill is shown as not responding, and restarted after 10 more |

If your pill needs more memory or processor, say so in `<Name>Config.json`: `"limits": {"memory": 1024, "cpu": 200}`. Memory is in MB, and the processor in % of a core.

**If the pill stops by itself**, it is restarted after 1, 2, 4 and 8 seconds. After the fifth time in a row it stays stopped, with ⚠ and a button to start it. If its program is replaced, it is restarted at once.

**Programs that the pill starts** are stopped with it. To start one that should stay, such as an app, use `systemd-run --user --scope`, or `pill.start([…])` in Python.

Without systemd, memory and processor aren't limited.

## Without being on the bar

Some pills are useful without being shown, such as a clock that rings. Describe what it does in `<Name>Config.json`: `"serviceText": "Alarms, which ring with a notification."`. The user can then run it as a
[background service](../how-to/pills-together.md).

It works as usual, but `visible` is always `false`, and what it shows isn't shown.

## Shown, hidden and away

`visible` tells the pill two things, and is sent again when one of them changes:

| Field | What it means |
|---|---|
| `visible` | The pill is shown on a screen that is on: a tab or an open card. It is `false` if there is no room for the pill, or if it only runs as a [background service](#without-being-on-the-bar). It is also `false` if the screens that show it are off to save power and nobody uses the bar there |
| `userAway` | The mouse and the keyboard haven't been used for a while (`awayAfterMinutes`). The screen is usually still on |

| | What to do |
|---|---|
| Shown, and the user is there | Everything |
| Shown, and the user is away | Keep what is shown right: the time, a countdown, the minutes that are left, a level that changes. Someone may be reading, cooking or on the phone. But don't fetch anything from the network, and don't run commands of the user's that may do so. If what is shown gets too old, say so |
| Hidden | Rest. Do only what must happen anyway, such as an alarm that rings. When the pill is shown again, send what is right now at once: the screen may just be coming on |

## Misspelled settings

⚠ points out a setting in the user's config that isn't among the `"settings"` in `<Name>Config.json`. For a setting that is an object, or a list of objects,
list the names that it can have inside: `"innerNames": {"groups": ["name", "where"], "groups.where": ["x", "y"]}`. Without a list, any names are accepted.

## Private things

If your pill shows something private, such as messages, write `"private": true` in `<Name>Config.json`. ⚙ then suggests hiding it in screenshots and recordings. Nothing is
hidden until the user chooses it.

## How the settings are shown

⚙ shows the `"settings"` in `<Name>Config.json`. These fields beside them are optional:

| Field | What it is |
|---|---|
| `shownWhen` | Settings that only matter when another one has a certain value: `{"model": {"provider": "openmeteo"}}`. Give a list if there are several such values. ⚙ hides the setting otherwise, and removes it from `config.json` when the other one is changed |
| `idSetting` | The setting that tells the pill's entries apart, if the user can have many of them. ⚙ then shows them all on one page |
| `sideText` | `true` if the pill shows its text on a side bar too, and not only its icon. The user can change it |

The [names and explanations](../../languages/README.md#for-developers-add-a-text) of the settings are in the pill's languages. If one is missing, ⚙ shows the comment above the setting instead.

To give a setting a list of choices, write each one in that comment, with at least two spaces after the value:

```jsonc
// Which disks to show:
// "all"   every disk
// "full"  only those that are almost full
"show": "all",
```

## For the set-up

`ostrobar setup` reads these from `<Name>Config.json`:

| Field | What it is |
|---|---|
| `dependencies` | The packages that the pill needs |
| `takes` | Names on the session's D-Bus that only one program can have. The set-up warns if another program has one of them. A pill that takes `org.freedesktop.Notifications` shows what others send, so screenshots leave it out when another pill is hidden |
| `hyprland` | The pill's [shortcuts](keys.md#shortcuts-anywhere-on-the-desktop). `"opensAppMenu": true` marks the one that replaces the menu in Hyprland's example |
| `system` | Changes to the system. The pill's folder has an `install.sh`, which runs with sudo if the user agrees, and takes it back with `--remove`. `makes` is a file that shows that it is done. The texts are `system.name`, `system.about`, `system.ask`, `system.done` and `system.there` in the pill's languages |
| `setup` | `true` if the pill has its own set-up in the terminal |

**A pill's own set-up** is the pill's program, started in its folder with one of these:

| Command | What it does |
|---|---|
| `setup` | Asks the user what is needed. With `--dry-run`, it changes nothing |
| `setup --status` | Writes one line about what is set up. It fails if nothing is |
| `setup --undo` | Takes it back |

| It gets | What it is |
|---|---|
| `OSTROBAR_LANG` | The user's language |
| `OSTROBAR_SETTINGS` | The pill's settings, as JSON |
| `OSTROBAR_CHANGES` | The name of a file to write new settings to, as JSON. The user is asked before they are saved |

In Rust, the kit's `setup` does this.

## Managing the bar

A pill with `"manages": true` in its `hello` can read and change the bar's settings. ⚙ is such a pill, and yours can do everything that ⚙ can.

```json pill
{"msg": "manage", "request": 1, "command": "get", "data": ["theme", "sizes"]}
{"msg": "manage", "request": 2, "command": "set", "data": {"key": "look", "member": "radius", "value": 8}}
```

The answer is `managed`. A command that changes something gives null, if nothing else is said. The user's location is never given, only where it is saved.

| `command` | `data` | What it does |
|---|---|---|
| `get` | A list of names | Reads [what the bar knows](#what-get-gives) |
| `set` | `key`, `member`?, `value` | Changes a setting. `member` is for a setting inside another. Null goes back to the usual value |
| `setPill` | `pill`, `instance`, `key`, `value` | Changes a pill's setting, or `opensAs` or `sideText` |
| `changeEntry` | `pill`, `instance`?, `from`?, `row`?, `identifyingSettings`? | Moves one of a pill's entries from the row `from` to `row`, such as `bar/right`. Without `row`, it is removed, and without `from`, from every row. If `identifyingSettings` has any settings, the entry must have them. Without `instance`, a new one with those settings is added |
| `setService` | `pill`, `on` | Runs a pill without it being on the bar, or stops that. Its `extras` are turned on too |
| `setKeys` | `part`, `action`, `keys` | Changes a shortcut. The bar's own (`part` is `bar`) need at least one key |
| `location` | `{"atHome": true}` or `{"atHome": false}`, or `"intoKeyring"` | Uses the user's home as the bar's location, or stops that. Or moves the locations in `config.json` to the keyring |
| `preview` | `light`?, `colors`, or null | Tries colours without saving them. Null ends it |
| `saveTheme` | `name`, `light`, `colors`, `recipe`? | Saves a theme and starts using it. Gives its name as `theme`. The errors are `name` (it has no letters or digits) and `builtin` (it is one of the bar's own) |
| `apps` | | Lists the installed apps that can follow the theme: `app`, `title`, and in `needs` what is missing (`file` and `line`, or only a command to run once) |
| `setUp` | | Says what the set-up can add. `accessibility` has the accessibility aids, and whether each is set up. `capture` and `lens` say whether each plugin for Hyprland is loaded. `command` is what to run in a terminal, with `--accessibility`, `--capture` or `--lens` after it |
| `lens` | `"on"`, `"off"`, `"toggle"`, `"zoomIn"` or `"zoomOut"` | Turns the magnifying glass on or off, or changes how much it enlarges |
| `forgetUser` | | Deletes the locations and what the bar remembers, and tells all pills to do the same |
| `open` | `"config"` or `"privacy"` | Opens the settings file, or shows what is saved and sent |

### What `get` gives

| Name | What it is |
|---|---|
| `settings`, `userSettings` | All settings as they are now, and those that the user has changed. `location` and `home` are left out |
| `locationStorage` | Where `bar` and `home` are saved: `keyring`, `config` or empty. `atHome` says whether the bar uses the home |
| `language`, `languages` | The language, and all there are, with `code` and `name` |
| `theme` | `name`, `light`, and `recipe`: how ⚙ made it, or null |
| `themes` | All themes, with `name`, `scheme`, `title`, `variant`, `light`, `order` and `colors` |
| `sizes` | The sizes in `look`: `key`, `min`, `max`, `value` and `isSetByUser` |
| `wallpaper` | `picturePath`, `isFromTheme`, its `credit` and `licence`, `pictureKey` (which of the user's pictures is used) and `fromAutomation` (one set by an automation) |
| `automations` | `hasAny`, `on`, and `activeEffects` (what they are doing, in words) |
| `pills` | [The pills in use](#a-pill-in-get) |
| `others` | The other pills: `pill`, `title`, `description`, `serviceText`, `needs` (packages) and `installed` |
| `bars` | Where pills can be: `path` (such as `bar`, `bar/side/left` or `monitors/DP-1`), `screen`, `mode`, `edge` and `rows` |
| `keys` | [The shortcuts](#shortcuts-in-get) |
| `captures` | What captures show: `bar`, `popups`, `pills` and `apps`. Each pill and app has `name`, `title`, `visibility` (`shown`, `leftOut` or `blackBox`), `isSuggested`, `isOpen` and `isNotFound`. The last means that it is hidden, but there is nothing with that name. `bar` and `popups` say what is shown in the end, with all that is hidden. `isBarShownByChoice` and `arePopupsShownByChoice` if the user has chosen to show them anyway, and `leavesSomethingOut` if anything isn't shown. `hasOnlyChosenApps` if captures show only chosen apps, with `isChosen` for each of them, and `canHaveOnlyChosenApps` if that can be turned on now. `canShowRestOfBar` if captures can show the rest of the bar when a pill is hidden. `sharedScreen` is the screen that the virtual screen for sharing shows, or empty. `screens` are those to choose from. `canShareScreen` says whether there can be a virtual screen now |
| `lens` | The magnifying glass: `on`, `zoom`, `size`, `color` and `inCaptures`. Null if it isn't installed |

### A pill in `get`

| Field | What it is |
|---|---|
| `pill`, `instance`, `title` | Which one it is |
| `idSetting` | The setting that tells its entries apart, or null |
| `rows` | The rows it is in, such as `bar/right` |
| `opens`, `opensAs` | How its card opens, and what the user has chosen |
| `sideText` | Whether it shows text on a side bar. Null if it isn't on one |
| `settings` | Its settings: `key`, `name`, `note`, `kind`, `value`, `default`, `isSetByUser` and `options` |
| `extras` | What it can [share](sharing.md): `id`, `description` and `on` |
| `knowsLocation` | Whether it is told where the bar is |
| `storedData` | What it saves about the user, in words |
| `serviceText` | What it does without being on the bar |
| `runsInBackground`, `onTheBar` | Whether it runs as a background service, and whether it is on the bar |

### Shortcuts in `get`

| Field | What it is |
|---|---|
| `parts` | The bar and each pill: `part`, `title`, and `actions` with `action`, `label`, `keys` and `problems` (what is wrong, in words) |
| `others` | Hyprland's own shortcuts: `keys`, `does`, `label`, `note` and `digits` (the first and last, when there are several) |
| `needs` | The `file` and `line` that are missing in Hyprland's settings, or null |

## The simple form

A shorter way to make a small pill. It has a text, an icon and one card. It can't send things to other pills, show popups, answer commands or save its settings. For those, use the messages above. In Python, [`ostrobar.py`](../../python/ostrobar.py) does it for you. See [the example](../../pills/pythonExample/pill.py).

A pill uses the simple form unless its `<Name>Config.json` has `"api": 1`. Each line that it writes is everything it shows:

```json simple
{"text": "42%", "icon": "folder", "color": "warning", "card": {"title": "Disks", "width": "S", "items": [{"type": "meter", "label": "/", "value": 0.42}]}}
```

- With `"hidden": true`, or neither `text` nor `icon`, the pill isn't on the bar.
- `name` is what a screen reader calls the pill. Without it, the card's title is used, or else the name of the pill's folder.
- `width` is `XS` (the usual), `S`, `M`, `L` or `XL`. A number of pixels becomes the nearest of them.
- `color` is one of [the theme's](#colours-spaces-and-text-sizes), or `#rrggbb`. If it isn't known, the usual colour is used.

**What it reads:**

| Line | When |
|---|---|
| `{"event": "open"}` | The card opened |
| `{"event": "click", "button": "middle"}` | A click on the pill that doesn't open a card. Without a `card`, left clicks come here too |
| `{"event": "action", "action": "refresh", "value": …}` | Something in the card was used |

**What it gets when it starts**, in its environment. If any of this changes, the pill is restarted:

| Variable | What it is |
|---|---|
| `OSTROBAR_SETTINGS` | Its settings, as JSON |
| `OSTROBAR_LANG` | The user's language |
| `OSTROBAR_FORMATS` | [How the user wants things written](#how-the-user-wants-things-written), as JSON: `dateTime` and `units`, where the pill's own settings are already included. `names` has the names of the days (from Sunday) and months, under the letters in the pattern: `ddd`, `dddd`, `MMM`, `MMMM` and `LLLL` (the month by itself) |

**What a card can have.** Each item can also have `spoken`, for a screen reader.

| `type` | Fields |
|---|---|
| `text` | `text`, `style` (`bold`, `dim` or `soft`), `color` |
| `heading` | `text` |
| `row` | `label`, `value`, `icon`, `color`, `action` (makes it clickable) |
| `meter` | `label`, `value` (0 to 1), `text`, `color` |
| `buttons` | `buttons`: a list, each with `label`, `icon`, `action` and `accent` |
| `toggle` | `label`, `icon`, `on`, `action` |
| `slider` | `label`, `value`, `min` (0), `max` (100), `step` (1), `text`, `color`, `action` |
| `list` | `items`: a list of rows. `rows` (8) is how many are visible before it scrolls |
| `separator` | |
