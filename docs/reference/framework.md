# The framework

What a pill is made of, with everything it can set: the QML building blocks in `elements/`, Share
between pills, background services, and the Python pill's API. Writing a pill step by step: [the how-to guides](../how-to/).

## A pill's folder

```
pills/<name>/
├─ <Name>Pill.qml      the pill: a ButtonPill or a CardPill (elements/)
├─ <Name>Config.json   what it needs ("dependencies": Arch packages, commands/check.py), its settings with their
│                      defaults, optionally "setup": a script commands/install.py runs (an account, a password),
│                      "shownWhen": settings that only apply with another's value (pills/example/README.md),
│                      and "placeable": settings whose records have a "where" on the screen, placed by hand
│                      in ⚙ → Pills (elements/PlaceOnScreen.qml; the notification streams)
├─ <Backend>.qml       optional: a singleton with its data, processes and IPC (Mail.qml, Departures.qml…):
│                      what it gives the bar and other pills; it reads its own settings (Config.settingsOf)
├─ scripts/            optional: its own helper scripts (Python, shell…)
└─ themes/             optional: its own look, default.json, light.json, <scheme>/<variant>.json (PillTheme)
```

A pill lives in a folder named after it, and its files are named after it with a capital first letter:
`lockKey` → `LockKeyPill.qml` and `LockKeyConfig.json`. It's also the name used in
`config.json`. A name with more than one word is written in camelCase (`windowTitle`): it has to
be a valid QML module name, so no dashes.

### `<Name>Config.json`

JSON with `//` comments; the comments above a setting explain it (they become the pill README's
settings table, `devtools/docs.py`).

| Key | |
|---|---|
| `settings` | each setting with its default; a setting is a property of the pill of the same name. The user sets it in `config.json`: `{ "<name>": { "setting": value } }` |
| `dependencies` | the Arch packages it needs; `commands/check.py` checks them (`pacman -T`: a package that provides one counts), `commands/install.py` installs them |
| `setup` | optional: a script in the folder (`"scripts/setup.py"`) for what packages don't do: an account, a password, a pairing. The install helper offers it when the pill is chosen |
| `byTheBar` | `true`: the bar places it itself (configCheck); not offered as a choice |
| `extras` | optional: its Share receivers, each with a sentence of what you get with it on: `{ "weather.now": "The automations can follow the weather …" }`. Opt-in: one not `true` in config.json's `"extras"` is neither sent to nor asked ([extras.md](extras.md)) |
| `service` | optional: what it gives as a [background service](#background-services), without the pill on the bar: `{ "backends": ["Weather"], "gives": "The weather for the automations …" }` (its singletons, and one line the install helper and ⚙ show) |
| `keys` | optional: its card's own keys, each action (named `<pill>.<what>`) with its keys as the [keys file](keys.md#your-keys-file) writes them: `{ "mail.reply": ["r"], "mail.replyAll": ["Shift+r"] }`. Your keys file takes them while the pill is on the bar; the pill asks `KeyMap.is(e, "mail.reply")` in its `onKeyPressed`. Moving in a list or grid (arrows, PgUp/PgDn, Tab) stays the card's own, not here |
| `hyprland` | optional: its Hyprland binds, anywhere on the desktop: `{ "music.next": { "keys": ["XF86AudioNext"], "call": "music next", "locked": true } }`: the keys to start from, the command it runs (`ipc call …`), Hyprland's flags (`locked`, `repeating`), and `fallback`: a script of the pill's with its arguments, run when the bar doesn't answer (`"scripts/capture.sh shot area"`). They go into keys.json `"hyprland"` while the pill is on the bar, and the bar binds them ([keys](keys.md#hyprland-the-bars-binds)) |
| `renamedFrom` | `["oldName"]`: the names it had before. A config that still names one gets "The pill … is called … now" in the ⚠, and a slim install fetches the new one at its next start. Run `devtools/catalog.py` after adding it |

**A setup script** talks to the user in the terminal; a secret goes straight to the keyring,
never to a file. Examples: `pills/mail/scripts/setup.py`, `pills/phone/scripts/setup.py`.

| It gets | |
|---|---|
| `--dry-run` | change nothing, only show |
| `--status` | say whether it's set up, without asking or changing anything: one line and exit 0, or exit 1 (then the helper offers to set it up again; a script without `--status` is always offered) |
| `OSTROBAR_DIR` | the bar's folder, in its environment |

To change the user's `config.json` it uses `elements/scripts/configtext.py` (`set_pill`, `remove_pills`,
`set_member`, then `write`, which shows the change, asks, and keeps a copy): only that entry
changes, comments and all.

### Names a pill can't use

| | Why |
|---|---|
| properties `tab`, `peek`, `full`, `fullOn`, `fullShown`, `view`, `style`, `mode`, `open`, `gone`, `pinned`, `shown`, `box`, `window`, `popup`; `besideOther`; functions `pin`, `pinBeside`, `openBeside`, `close`, `dismiss`, `whenGone`, `whenOffScreen`, `togglePin`, `topFor`, `styleFor` | CardPill's own (the launcher's `tab` became `category`). An `id` with one of these names is fine |
| a property `data`, on any Item (a delegate too) | where an Item's children go: they'd vanish |
| `on` + a capital (`onAccent`) | QML reads it as a signal handler: the property is undefined, with no warning (a colour draws black) |
| a pill's name the bar has already, or with a dash | the folder is a QML module (`qs.pills.<name>`) |

## The building blocks

The reference for `ButtonPill`, `CardPill` and the box around them, with everything a pill can set.

```
Bar.qml                   one per monitor: three rows of boxes from config.json
└─ PillBox                one box (made from config.json)
   ├─ ButtonPill          a button
   └─ CardPill            opens a peek / full view
      ├─ Popover          its hover / click state
      └─ PillTheme        its own colours, if it has any
```

They're in `elements/`, with the small shared parts, and a pill uses them with
`import qs.elements`. Text goes through `Language.t("<pill>.<key>")` (the
`elements/Language.qml` singleton), from the pill's own `languages/` ([languages](../../languages/README.md));
another pill's `<Name>Config.json` words (its installer line, `"gives"`, extras) through
`Language.pillConfig(pill, "gives", english)`;
colours, icons and sizes come from `Theme`.

## Boxes: `PillBox`

A PillBox lays its pills out in a row and draws them as one rounded box. At most one pill is
open at a time:

- **Hover** a card pill's tab → after a short delay its peek opens. Leaving everything it opened
  closes it again (after a slightly longer delay, so a short slip doesn't).
- **Click** a tab → that pill's full view, pinned: it stays while you hover the other pills, and
  closes on Esc, a click outside the bar, or another click on its tab. Clicking another pill
  switches to it.
- **Opened from another card**, a card in another box opens beside the one it came from, which
  stays open: one click outside closes both (`elements/CardGrab.qml`: Hyprland has one focus grab,
  one card holds it for both). `pinBeside()`: the new card takes the keyboard (departures from the
  map's "Plan a trip"); Esc closes it and you're back in the first. `openBeside()`: the first keeps
  the keyboard (the map showing a journey from departures: you go on picking journeys); closing the
  first leaves the other open, with the keyboard.
- A view shown as a **card** grows out of the *whole* box: every pill becomes a tab along the
  card's top, the open one merged into the card, the others with corners rounded towards it.
- A view shown as a **panel** opens under the bar, joined by a bridge to its own pill. The bridge
  never sticks out past the box: at the box's edge its neck is inset so the flare ends exactly at
  the (then square) corner.
- A box hides itself while none of its pills want to be shown (an empty tray, no window title).
- **An open view is always on top**: a card, peek or panel is drawn over every other pill and box,
  which matter less while it's what you look at. The box lifts itself over its row (`PillBox` `z`), and
  `Bar.qml` lifts that row (left / centre / right, `holdsOpen`) over the other rows, which otherwise
  stack in the order they're declared. A card wider than the gap beside its box covers its neighbours'
  pills while open; a view that must leave them visible can be a panel (`peekStyle: "panel"`).
- **The room beside a morphing card**: the tabs between the box's edge and a pill whose card grew out
  of it (`morph`) sit beside that card, not on it. The card's frame fades their colour down the
  column under them, and any pill there can use its own part: `box.sideRoomOf(pill)` gives
  `{ height, cardSide, adjacent, mode, open, flipped }` (the card's live height, which side it's on,
  whether it's right next to it, peek/full, false while it shrinks back, a bottom bar) or null. A
  pill never needs to know whose card it is (cava: taller bars beside a peek, a strip beside a full
  view). A pill on the side the card grows over gets none.
- **A plain card's top row is the box's tabs**: a view leaves it free (`topFor(mode)`: its height
  in a card, 0 in a panel or a morphing card) or puts a header beside them (`headerLeft/Right`).

### Using it

The bar makes its boxes from `config.json` (`ConfigBox`, a PillBox that makes its pills from
their names). By hand, in QML:

```qml
PillBox {
    window: win          // the bar window (required)
    grow: "left"         // a card grows leftwards: the right edge stays put
    SoundPill {}
    PowerPill {}
}
```

In a `Row` the box just takes its place. Placed by hand, keep the edge that must stay put fixed:
for `grow: "left"` that is the right edge, so `x: edge - width`. The box keeps its width while a
card is open: the card is drawn over its neighbours, so nothing else in the bar moves.

### Options

| Option | Default | |
|---|---|---|
| `window` | (required) | the bar window it lives in |
| `grow` | `"right"` | which way a card grows: `"right"` (left edge stays), `"left"` (right edge stays) or `"center"` (both ways: only for a box whose parent keeps it centred) |
| `color` | `Theme.bgSolid` | the closed box's background (shown as see-through as config.json's look `opacity`) |
| `blocked` | from the window | true: hovering opens nothing |
| `clicked(mouse)` | signal | a click on the card's or box's background (any button), before the open pill's `cardClicked` |

Read-only, for pills and the bar: `open`, `pinned`, `current` (the open pill), `cardPills`,
`pinnedPill`, `cardShown` / `panelShown`, `wantsKeyboard`, `wantsExclusive`, `windowX` /
`windowY` (its position in the window, worked out by itself), `tabsWidth`, `headerLeft` /
`headerRight` (the free part of an open card's top row, beside the tabs; see below),
`cardRadius`, `reach`, `card` / `bridge` / `panel` / `popups` (the areas for the input mask),
`popupsOut` (its popups are in the window's `popupWindow`, which it moves them into when there's one).
Functions: `closeAll()`, `addPill(component, props)` (makes a pill in the box; `ConfigBox` uses
it).

## Button pills: `ButtonPill`

A button: icon (a glyph or an image), label and/or count, and a click. It opens nothing. While
another pill's card is open over the box, it's drawn as a tab along the card's top.

```qml
ButtonPill {
    icon: Theme.icon("signal")
    count: unread
    active: shownHere                 // highlighted (its workspace is showing)
    onClicked: m => doSomething()
}
```

| Option | Default | |
|---|---|---|
| `icon` | `""` | its icon, normally from the theme: `Theme.icon("name")` |
| `image` | `""` | an image icon instead (tray icons); `imageSize` 14 |
| `text` | `""` | a label after the icon |
| `count` | `0` | shown after the label when > 0 |
| `iconColor` / `textColor` | `Theme.text` / `iconColor` | |
| `hoverColor` | `Theme.buttonText` | icon and label while hovered; set it to `textColor` for no hover effect |
| `active` | false | highlighted background (`Theme.focused`) |
| `urgent` | false | urgent background (`Theme.urgent`), wins over `active` |
| `padding` | 9 | either side of the content |
| `fixedWidth` | 0 | > 0: this wide with the content centred |
| `acceptedButtons` | left | add right / middle as needed |
| `clickable` | true | false: no hand cursor (it only shows something) |
| `wheelEnabled` | false | true: emits `scrolled(dir)` (+1 up, −1 down) |
| `shown` | `!away` | whether it wants to be in the box; **set this, not `visible`**: a hidden box hides its pills, and one that only set `visible` would never come back |
| `dateTime` | null | its own `"dateTime"` setting (`{ "clock": "12h" }`): pass it to `DateTime.time(ms, dateTime)` / `DateTime.date(d, dateTime)` |
| `units` | null | its own `"units"` setting (`{ "temperature": "fahrenheit" }`): pass it to `Units.temp(celsius, units)` |
| `away` | false | hidden for now, whatever else it shows (the window title while music is expanded) |
| `compact` | false | set by the bar on a narrow screen (config.json `giveWay`, `"shrink <pill>"`): show a short form if the pill has one; a pill without one ignores it |
| `optional` | false | a setting (cava's is true): first to give way on a narrow screen, before any `giveWay` step |
| `yielded` | false | set by the bar for an optional pill without room: it shrinks away whatever `shown` says, and comes back once its row has room for all of it (`naturalWidth`); leave it to the bar |

Signals: `clicked(mouse)`, `scrolled(dir)`. Read-only: `hovered`, `box` (its PillBox, set by the
box).

A whole set of buttons can come from a `Repeater` whose delegate is a `ButtonPill`. Put the
Repeater in a box and its buttons become pills (`WorkspacesPill`, `TrayPill`).

## Card pills: `CardPill`

A pill that opens something. It has three modes:

| `mode` | When | Shows |
|---|---|---|
| 0 | closed | the tab |
| 1 | hovered (after `openDelay`) | `peek` |
| 2 | clicked (pinned) | `full`, or the `peek` again (at the full size) if there's no `full` |

```qml
CardPill {
    tab: TabRow { spacing: Theme.space(1.5); Glyph { … } }   // what's in the box (TabRow: see below)
    peekView: Component { Item { width: root.peekWidth; height: root.peekHeight; … } }   // built as it opens
    peekWidth: Theme.card("S"); peekHeight: Theme.px(300)          // peekStyle: "card"
    fullView: Component { Item { width: parent ? parent.width : 0; height: parent ? parent.height : 0; … } }
    fullWidth: Theme.card("XL"); fullHeight: Theme.px(640); fullStyle: "panel"; panelAlign: "bar"   // the pill's own way;
    // the user may choose card or panel for any card pill (opensAs): build the views to work both ways;
    // a card is drawn over its box's neighbours: nothing else in the bar moves
    onKeyPressed: e => { … }       // while it has the keyboard; Esc closes unless you accept it
    onClicked: m => { … }          // on the tab; set m.accepted = true to skip pin/unpin
}
```

Its own logic (properties, functions, `Connections`, timers) goes inside it too, and its data in
a backend singleton in the same folder.

### Views and styles

Each view is shown in one of two **styles**:

- `"card"`: the box grows into a card of the view's size (`peekWidth`/`peekHeight` or
  `fullWidth`/`fullHeight`), the tabs along its top. Leave room for the tabs: put a header
  *beside* them at `x: box.headerLeft + …` (the free part of the top row is `headerLeft` to
  `headerRight`, whichever way the card grew), or start the content below them (`y: 34`).
- `"panel"`: a panel of the view's size under the bar, bridged to this pill, placed by
  `panelAlign`: `"center"` (under the pill), `"left"` / `"right"` (edges line up), `"box"`
  (centred under the whole box), `"bar"` (centred under the bar), `"screen"` (centred under the bar too, but on its own: no bridge, like ⚙'s All settings). Always kept on screen.

**Built as it opens.** `peekView` / `fullView` are Components: the view is made when the card
opens and dropped a moment after it closes, so a closed card holds no content
(memory, on every monitor's bar). `peek` / `full` are then the views while they exist (null
otherwise). So keep a card's state (a chosen tab, a form's fields, a scroll position you want kept)
in the pill, not in the view; what the pill needs of a view goes through `peek` (a property of the
view's root: `readonly property Item titleFieldItem: titleField`, then `peek.titleFieldItem`;
a size from its content: `peekHeight: peek ? peek.bodyBottom + 12 : 300`). `peek: Item { … }` and
`full: Item { … }` (built at start, kept) still work, for a view that must always exist.

`peek` and `full` are separate items, or one item for both (leave `full` empty: the launcher's
field grows into the full launcher, the calendar's month into calendar + agenda). The box
reparents the views into the card or the panel and makes the one on show visible. A view gets the
card's/panel's size as its parent: bind `width`/`height` to `parent`, or to
`peekWidth`/`fullWidth`.

### Options

**The tab**

| Option | Default | |
|---|---|---|
| `tab` | | the tab's content (an item, or a list of items) |
| `tabInset` | 9 | where the content starts |
| `tabWidth` | content + 18 | ≥ 0: a fixed width |
| `tabColor` | transparent | the tab while nothing is open (sound's and the bell's muted tint) |
| `acceptedButtons` | left | add middle / right; handle them in `onClicked` |
| `shown` | true | whether it's in the box at all |
| `compact` / `optional` / `yielded` | false | as for `ButtonPill`: the bar's `giveWay` on a narrow screen (a short form; an optional pill giving way) |

**The views**

| Option | Default | |
|---|---|---|
| `peekView` (or `peek`), `peekWidth`, `peekHeight` | | the hover view (a Component, built as it opens; or an item) and its size |
| `peekStyle` | `"card"` | `"card"` or `"panel"` |
| `fullView` (or `full`), `fullWidth`, `fullHeight` | `peek`'s size | the pinned view (optional) |
| `fullStyle` | `"card"` | `"card"` or `"panel"` |
| `fullOn` | `true` | `false`: pinned shows the peek, at its size and style (a `full` only some ways open, like ⚙'s "All settings"); change it while closed |
| `panelAlign` | `"center"` | where a panel goes (above) |
| `cardColor` | `Theme.bgSolid` | the card's background (SL's departure board); the box applies the look's `opacity`, so give it a solid colour |
| `morph` | false | the card grows out of this pill alone, the view on show over the pill while closed too (music; see below) |
| `popup` | null | an item shown under the tab, outside the card (notification popups); on a bottom bar it's above, turned upright as a whole, so put what belongs nearest the bar last when `flipped` |

**Behaviour**

| Option | Default | |
|---|---|---|
| `openDelay` / `closeDelay` | 180 / 400 ms | hover intent |
| `clickStop` | false | true: with no card to show (no peek, no full view) still a keyboard stop, Enter a left click (a tray app without a menu) |
| `folds` | true | false: on a side bar it doesn't fold out on hover (a tray icon: its tab says it all) |
| `canOpen` | true | false: hovering doesn't open (the play button in the music pill); without a `peek`, hovering never does |
| `peekKeyboard` | false | the peek takes the keyboard (exclusive, no grab: leaving it is still noticed) |
| `focusItem` | null | what gets the keyboard when it opens (else the card/panel itself) |
| `needsKeyboard` | false | wants the keyboard even while closed (the bell's reply box) |
| `keepGrab` | false | hold the click-outside grab while closed too (the reply box) |
| `grabPaused` | false | a window of its own is up (mail's file picker): no click-outside grab and no keyboard, so the window gets both, but it stays pinned. Set back to false, the box takes the keyboard back for a moment (Hyprland would give it to the last window) |
| `stepAside` | false | its panel out of the way for a moment, still open, what's in it kept: hidden, clicks go through (⚙'s theme editor while a colour is picked from the screen under it). Set `grabPaused` with it |

**Signals**: `clicked(mouse)` (tab), `cardClicked(mouse)` (the open card's background; left
pins/unpins unless accepted), `keyPressed(event)` (Esc closes unless accepted),
`grabCleared()` (a click outside closed it).

**Functions**: `pin()`, `close()`, `togglePin()` (in a box the bar moved to its second row, that row opens first), `takeFocus()`, `buildViews()` (the views now, e.g. before filling a form's fields),
`whenGone(fn)` (after `close()` or `dismiss()`: `fn` once the card has finished closing, however long the look's animation is),
`whenOffScreen(fn)` (… and the screen shows it gone: before a screenshot, a recording, a colour picked).

**State** (read-only): `mode`, `open`, `pinned` and `hoverOpen` (writable aliases of the
Popover's state, used by keybinds: `root.hoverOpen = !root.hoverOpen` peeks), `tabHovered`,
`here` (its window is on the focused monitor: an IPC call or a keybind acts only on that bar),
`window`, `box`, `popover`, `style` / `view` / `viewWidth` / `viewHeight` (what's on show), `roomHeight` (the most a view can be tall on its screen: a
longer body scrolls in a Flickable that tall at most, which the keyboard navigation keeps the focused part in),
`gone` (closed, or stepped aside, and its closing animation over),
`shownMode` (the last open mode, so a closing view fades out as it was), `hasPeek` / `hasFull` (a view, built or not); with `morph`: `morphing`,
`morphShown`, `tabRect`, `bodyRect`, `flipped` (below).

### The bridge's shape

A panel hangs from its box on a bridge: a neck as wide as the pill, flaring into the box
(`flareTop`) and into the panel (`flareBottom`). Where the neck meets the box at the box's own edge
(a pill at the end of its box), the box keeps its rounded corner and its side turns into the neck
in an S (`Bridge.smoothLeft` / `smoothRight`), so there's no point where the curves meet.

### Growing out of the pill (`morph`)

Normally the card grows out of the whole box, every pill a tab along its top. With `morph: true`
it grows out of this pill alone (the music pill): the framework draws the pill in its `tabColor`
(else the box's colour) and turns it into the card while the other tabs stay where they are. The
colour changes to the card's at once when it opens; when it closes it stays the card's until the
card has shrunk (190 ms), then turns back. The tab's content fades out as it opens and back in
after that.

The view (`peek` / `full`) is on show while the pill is closed too, over the pill and above the
tab's mouse area (a button of its own in the pill works: music's ▶, with `canOpen` false while
hovered). It fills the area from the pill to the card's far edge, which follows the animation,
and places itself with:

- `tabRect`: where the pill is in it now;
- `bodyRect`: the open card's room at its final size (`peekWidth`/`fullWidth` wide: the other
  tabs are added on top), against the edges that stay put. Items that animate between the pill
  and the card are best placed as distances from those edges (music's cover): then nothing jumps
  when the card grows the other way (`box.grow === "left"`) or up from a bottom bar (`flipped`).

Its own items fade by `mode`. The pill has to sit at the edge the card grows away from: last in
a box growing right, first in one growing left. Elsewhere (or in a centred box) it opens as a
normal card and the log says so; `morphing` is then false, `tabRect` is the body's top left and
`bodyRect` the whole view. `morphShown`: the framework's pill is up (closed, or its own card
open), not a plain tab while another pill's card is open.

## Card layout

A card is built from five elements, one inside another, so it's laid out the same way everywhere
(spacing from the theme) and the keyboard moves through it by its structure, as WAI-ARIA's keyboard
patterns do, not by guessing from where things are:

| Element | What it holds | The keyboard |
|---|---|---|
| `CardList` (a Column) | rows one under the other: a list of themes, updates, apps; a card's sections | ↑ / ↓ row to row |
| `CardRow` (a Row) | cells side by side: a row's chips, a toolbar | ← / → along it |
| `CardFlow` (a Flow) | cells side by side that wrap onto more lines: a stop's lines, places | ← / → along it; ↑ / ↓ line to line, the cell nearest sideways |
| `CardColumns` (a Row) | panes side by side: mail's folders, list and message | ↑ / ↓ stay in a pane; ← / → cross, landing level with where it was |
| `CardGrid` (a Grid, `columns: n`) | cells in rows and aligned columns: the calendar's days, emoji, label and control | the arrows both ways, ↑ / ↓ keeping the column, ← / → within the row |

```qml
peek: Item {
    width: root.peekWidth; height: root.peekHeight
    CardList {                              // the card: its sections
        x: Theme.space(4); y: Theme.space(10)
        CardRow { Chip { text: Language.t("bar.set_up") } Chip { text: Language.t("bar.leave_it_out") } }
        CardList {                          // the themes: a list of like things
            announcePosition: true          // "Everforest, 3 of 8"
            Repeater { model: themes; CardRow { ThemeName {} Chip { text: "Dark" } Chip { text: "Light" } } }
        }
        Chip { text: Language.t("settings.all_settings") }
    }
}
```

- **Cells** are a container's visible children in order (a `Repeater` isn't one); a cell with
  nothing to land on (a swatch, a label, an empty list) is passed over. A scrolling list (`ListView`) counts as a
  `CardList` with `readonly property string cardLayout: "list"` (and `announcePosition` if it
  should say it); its rows are its delegates, top to bottom; its "3 of 8" counts all its rows, not only the ones in view. A
  `GridView` with `cardLayout: "grid"` and `columns` is a `CardGrid` the same way.
- **Placed by hand**: any item can be a container for the keyboard with
  `readonly property string cardLayout: "list"` (or `"row"` …) without laying anything out: a card
  whose buttons sit in the box's top row (Updates), a row whose own mouse area fills it and holds
  its chips (a theme in ⚙).
- **Reading order** (Tab, and where the keyboard lands entering the card): the structure's, a row
  before the chips inside it.
- **Landing** in the next cell: one like the last (the next theme row: the same delegate, as many
  cells) at the same place (the second chip → the second); two rows that only happen to be rows (a
  card's tabs over its toolbar, a timer's presets over its buttons) aren't alike; from above or the side, its start; from
  below, its last row; into panes, the pane level with it.
- **Past the outermost container** (↑ from its first row, ↓ from its last), and for anything not in
  one, the keyboard goes by where things are on screen (below), so a card can move over a part at a
  time; ↑ from the top goes back to the bar.
- **Entered at one cell**: `readonly property Item cardEnter: <a cell>` on a container makes the
  keyboard coming from outside it (from any side) land in that cell, level with where it came from:
  the calendar's grid is a row of the week numbers and the days, entered at the days.
- **A container that's a stop itself** (a message's head, said in full, holding its buttons):
  coming to it, the keyboard lands on it first; onwards (↓ in a list, → in a row) goes into it,
  back out of its first part comes back to it.
- `announcePosition: true` on a `CardList` of like things: a screen reader hears a row's place
  ("3 of 8") on its first stop.
- The logic is `elements/CardNavigation.js`, tested by `tests/cardnav_test.js`.

## The keyboard

Super+B ([keys](keys.md#the-bar-superb)) works with every pill without extra code, as
long as it follows a few conventions:

- **Pills**: every `CardPill` with a `peek` or a `full`, and every clickable `ButtonPill` (a workspace, the
  music client, a tray icon; nested ones too), ordered along the bar (top to bottom on a side bar, where
  ↑/↓ move between them, the arrow away from the bar goes in and the one towards it back out; with a
  screen reader listening every bar takes a top bar's keys). F6 / Shift+F6: the next / previous bar on
  the screen. Enter / Space on a
  button pill clicks it after the navigation has ended, so a window it opens gets the keyboard.
- **Using an element** (Enter or Space): it's used and the keyboard stays on it. An action that closes
  its card (opening an app) ends the navigation, for the same reason.
- **In a card**: what's in its view and on show (not faded, not clipped; rows scrolled away in a
  list count, and are scrolled in when reached):
  - a **button** is a `MouseArea` with `cursorShape: Qt.PointingHandCursor`. The keyboard emits its
    `clicked(null)`: a handler that looks at the button should read `m?.button ?? Qt.LeftButton`.
  - a **slider** is anything with a `navAdjust(d)` function (d = -1 / +1 for ←/→): `Slider` has
    one, so do the sound card's volume lines and the music seek bar.
  - a **field** is a `TextInput` / `TextEdit` that isn't read-only.
  - a **group** (a calendar's days) is one stop: its members share a `navGroup` (any value) and the
    current one has `navGroupHere: true`. Tab and the arrows from outside land on that one; inside,
    a member's `navOwnKey(key)` moves it (returns whether it used the key: ←/→/↑/↓, Home/End,
    PgUp/PgDn). Any element's `navOwnKey` may instead return an item: on into it (its group's
    current member; the agenda's ← → the calendar's days) and the group's new current member is focused and said aloud.
  - a **stop** is anything with `navStop: true`: nothing to use, but the keyboard stops there and a
    screen reader says it (the calendar's events, "Nothing planned").
  - **Order** (Tab): a card built from the [card layout](#card-layout) elements in their order (panes
    side by side: `CardColumns`, one after the other); else top to bottom, left to right, rows of a
    scrolling list by where they are in it.
  - `navUseGoesTo: <item>` on a button: after Enter / Space, on to the first one inside that item
    (a calendar day → its agenda).
  - **Tab in a field** that the field doesn't use itself goes on in this order (not Qt's own).
  - These hooks may sit on the element (a `Chip`) rather than its inner mouse area.
- **After using something**: until the next key, the bar watches its card: closed → the navigation ends
  (an app opened); closed with `reopening: true` (the ⚙ card turning into All settings) → on into it when
  it's open again. A button pill is clicked once the bar's window has lost the keyboard.
  `navUseGoesTo` waits for its target's content (a list's `count`, an item's children) if it's empty,
  or until it says it's ready (`navReady: false` while a message loads).
- **Not in the card layout** (a Python pill's view, past a card's outermost container): ↑ / ↓ go to
  the nearest one that way. ↑ / ↓ measure from edge to edge (a tall message text is as
  near as its top); on a tie, the one holding the other first, then the one starting nearest.
- **The card's own steps back** (on the `CardPill`): `navBack()` is asked first on Esc: false (back to
  the bar), true, or an item to go into (the calendar's event view → its agenda row).
  `navFocusHint` (an item or a group) is where the keyboard lands entering the card (the full
  calendar: on the day) and when what it was on went away by the card's own doing (a key of its own
  closed a view). `navModal` (an item, while visible) holds the keyboard: the navigation walks only it, Tab going round in it and the arrows
  stopping at its edge (⚙'s open drop-down list; Esc then closes it through `navBack()`). `navRingHidden: true` hides the ring while the
  card covers itself (a key list). An element can put its ring round a part of itself: `navRingTarget`
  (an item) and `navRingRadius` (a Slider rings its handle, a circle, not the whole track). Keys the navigation doesn't use reach the card's `keyPressed`.
- **A card with no stops** (weather, system): ↓ reads it out, the pill's `accessibleSummary` or else
  the text it shows.
- **Screen readers**: each move is announced (`Accessible.announce`), as `Accessibility.spoken()` puts it:
  the element's `Accessible.name`, on/off for a checkable one, its description. The element is the
  nearest item up from the focused one with `a11ySpeaks: true` (the building blocks have it), or a
  text field; with none, the text the element (or its row) shows.
- **Outline**: the box being navigated is `lit`. A card gets a frame (`MorphCard`); a panel one
  path round box, bridge and panel (`PillBox`). A morphing pill's card is framed from the pill
  onwards.

## Lower-level building blocks

In `elements/`, used by `PillBox`; useful on their own for something that isn't a box.

- **`Popover`**: the hover/pin state machine. Options: `window` (for the click-outside grab),
  `openDelay` 180, `closeDelay` 400, `canOpen`, `keepGrab`, `grabPaused`. State: `hoverOpen`, `pinned`,
  `open`, `hovered`. Functions: `hover(bool)` (from a HoverHandler), `pin()`, `unpin()`,
  `togglePin()`, `requestOpen()`, `reset()`. Signal: `grabCleared()`.
  - Closing a pinned card goes straight back to the closed box, never through the hover view.
  - If it closed under the pointer, it stays closed until the pointer leaves and comes back.
- **`MorphCard`**: a box that grows into a card; draws only, the owner keeps the state. Options:
  `open`, `boxWidth`, `cardWidth`, `cardHeight`, `grow`, `color`, `acceptedButtons`,
  `flipped`, `lit` / `litLeft` / `litRight`. Slots: `strip:` (the pills,
  at the edge that stays put), default content (fades in). Signals: `clicked`, `keyPressed`, `toggleRequested`
  (left click on empty space), `dismissRequested` (Esc). Read-only: `hovered`, `card`. Its size is
  the open card's *final* size, so hover works ahead of the animation.
- **`BridgeCard`**: a panel under the bar with its bridge. Options: `open`, `window`, `windowX`,
  `neckX` / `neckWidth` (the pill it comes from), `minX` / `maxX` (the box's edges),
  `panelWidth` / `panelHeight`, `align`, `gap` 14, `margin` 12. Read-only: `hovered`, `reach`,
  `atLeftEdge` / `atRightEdge`. Signal: `keyPressed`.
- **`Bridge`**: just the shape: a neck with concave flares into the box above (`flareTop` 5)
  and the panel below (`flareBottom` 9), the panel's border carried up the lower flares.
- **`Ask`**: a question to a script where only the newest of its kind counts (a search as you type,
  a route, a thread): a newer one stops the older, whose answer is dropped. Made by path,
  `Qt.createComponent(Quickshell.shellPath("elements/Ask.qml")).createObject(owner, { owner, kind,
  command, apply, failed })`, with `property var asks: ({})` in the owner; `asks.<kind>?.drop()` stops
  one. `apply(text)` gets the output once it has ended, `failed(e)` when apply throws.
- **A pill's tab on every edge**: `TabRow` instead of a `Row` (tests/layout_test.py checks): its parts
  in a row on a top or bottom bar, stacked on a side bar, each centred. A `Glyph` on a side bar shows
  its glyphs alone (the icon font's characters and Unicode's symbols; `keep: true` or `icon: true`: all of it, as a sign),
  unless the pill keeps its text there (`sideText`, from its `<Name>Config.json` `"sideText": true`,
  the user's in config.json or ⚙ → Pills; `glyphOnly` tells a tab that draws text of its own). Kept
  text stands in rows of the bar's characters (`sideChars`: 2 compact, 4 wide; times, dates, numbers
  in pieces, words up to three rows); text that doesn't fit leaves its glyphs. A pill left with
  nothing shows its name's first letter. A screen reader hears its text as given. Hovered (or the
  keyboard on it), a side bar's pill folds out sideways over the screen, laid out as on a top bar
  (`folded`; `upright` for a tab that lays itself out: a side bar, not folded out), its length on the
  bar kept; moving onto the fold opens its peek, → (into the screen) too. The pill asks
  (`foldWanted`), its `PillBox` holds the fold (`foldPill`) and sees the pointer and clicks on it
  (`foldPointer`, the pill's `foldClicked(m)`). A count on a tab: `Badge { count: … }` inside the
  glyph it belongs to, its number on the glyph's corner where the count's own text goes (a side bar,
  the text off; "99+" past 99); `Badge { dot: … }` a state's dot wherever it is (the bell's), `Badge { glyph: … }` a small
  glyph (the lock key's lock). A side bar's card opens beside the bar, not round its box
  (`PillBox.beside`, `MorphCard.beside`): the box stays as it is, and the card grows out of its pill
  sideways. In the bar's first and middle sections its top is the pill's top and it grows down; in
  the last section (`Bar.sectionOf(item)`: "start", "middle", "end") its bottom is the pill's bottom
  and it grows up. A card that would reach past the screen's end rests against it at its own size.
  No tabs lie over its view there (`topFor` is 0).
  `CardPill` / `ButtonPill` turn the tab upright there (`PillBox.uprightMatrix(w)`: the one quarter
  turn, also for a card's body, the popups, and a pill's own square drawing like the lock key's
  keycap), its length the content's plus the pill's inset. `TabWheel { onStep: … }`: the mouse wheel
  over the whole pill on any edge, not counted in its size.
- **A pill's text and icons**: `Glyph`, a `Text` sized by what it draws (its ink), not its advance
  width: a Nerd Font icon often reaches past its advance on one side, a letter has side bearings,
  which made a pill's room uneven. Any text: words, other scripts, emoji, a fallback font's glyphs.
  In the bar's font and size already; `icon: true` for an icon (`Theme.iconSize`).
  `steadyDigits: true` for a number that changes by itself (a time, a date, a countdown, a level): it
  keeps the width of its widest digits and sits in the middle of it, so the pills beside it don't move
  as the digits change (ink widths differ by digit, in a monospaced font too). A change in how many
  digits there are still changes the width.
  `InkText` is the same without the bar's font (anywhere text must sit exactly). A pill fitting its
  content gets `tabInset` on both sides. `tests/layout_test.py` fails on a plain `Text` in a tab.
- **A card's top row**: `CardHeading { pill: root; text: … }`, the title, and
  `CardHeaderRow { pill: root; … }`, buttons at its other end (`atStart: true`: a card's own tabs
  where a title would be); in the same place on every card, whichever way it's shown (`style`): as
  a card, beside the box's tabs and centred on them; as a panel, 16 px in on its top row
  (`Theme.panelRowY`, `Theme.panelRow`).
- **⋯ and the second row (`MorePill`, Bar.qml)**: a box the bar's `giveWay` moved ("hide <name>":
  the whole box, `PillBox.moved`) goes to a second row under the bar, over the windows (no room
  reserved), in its own section (left, centre, right). ⋯ opens it: hover (it stays while the pointer
  is on ⋯ or in the row), a click keeps it open. Its pills are the real ones, cards and all; while the
  row is closed its boxes are `parked` (hidden, resting). A moved pill's `pin()` / `togglePin()` opens
  the row first. Only one ⋯ shows: at the inner end of the row the first moved box came from.
  The row opens while the keyboard drives the bar; a card in it covers its neighbours. Once the
  steps run out, more boxes move by themselves (inner ends first; a row's outermost box and one with
  popups stay); a row too full for its sections wraps (`moreFlow`). The very last resort: the bar
  scrolls sideways (`Bar.scrolling`, `scrollX`; `WheelArea` lets Shift+wheel go to it);
  config.json `"overflow": "scroll"` scrolls instead of moving boxes.
- **Small parts**: `IconButton`, `ActionButton`, `Chip`, `Heading` (a card's section title),
  `MarqueeText`, `WheelArea`, `PauseBars`, `Slider` (`from`, `to`, `stepSize`, `value` set from
  outside; `moved(v)`, `released()`; `step` for scroll and ←/→, `limit` how far past `to` those go,
  `scrolls: false`, `quiet`: a thin line whose handle shows under the pointer), `TextBox` (a one-line field: `label`, `placeholder`, `accepted`, `edited`,
  `key(event)` first (`ownEsc`: Esc too, with the keyboard navigation on), `next` / `prev` for Tab, `focused`), `TimeBox` (HH:MM, scrolled or ←/→: `minutes`,
  `nudged(delta)`, `spoken`, `dateTime`), `RowArea` (a row's click and hover area in a list with gaps
  between its rows: it reaches over them, so the pointer doesn't switch to the arrow between rows;
  `tests/rowarea_test.py` holds every spaced list to it).
- **Who ostrobar is to the outside**: `Identity { id: ident }` reads `elements/identity.json` (a fork
  puts its own name and page there): `ident.name`, `ident.page` (`OSTROBAR_CONTACT` first),
  `ident.projectPage`, `ident.userAgent("part")` (as the Python helpers' `identity.user_agent`).
- **Folders**: `Paths.state`, `Paths.cache`, `Paths.data` (`~/.local/state/ostrobar` and so on, as
  the XDG variables say), `Paths.config("aerc/accounts.conf")`, `Paths.runtime` ("" when unset: never
  /tmp), `Paths.shellState(name)` (Quickshell's state folder, StateFile's). No pill reads `XDG_*` or
  builds `~/.cache/…` itself (`tests/qmljs_test.py`). A Python script the same through
  `elements/scripts/paths.py`: `paths.state()`, `paths.cache("places")`, `paths.data()`,
  `paths.config("hypr", "hyprland.lua")`, `paths.home("data")` (an XDG folder itself),
  `paths.runtime()` (`/run/user/<uid>` when unset: never /tmp); no script reads `XDG_*_HOME` itself
  (`tests/structure_test.py`).
- **Saved state** (across restarts): `StateFile { name: "mine.json"; JsonAdapter { … } }`, a file in the
  bar's state dir, written shortly after a change and at a first start. Options: `writeMissing`
  (true), `saveWhen` (true: false holds changes back, e.g. until read), `saveDelay` (0 ms), `save()`.
- **Shared state**: `Units` (what config.json's `"units"` says, a pill's own over it: `temp(celsius, o, unit)` → "12°" / "54°F", `fahrenheit(o)`; values stay metric inside; and numbers as the bar's language writes them: `number(x, digits)` "2,4", `percent(x)` "50 %", `size(bytes)`, `mib(m)`: no pill adds "%", "MB" or toFixed's "." by hand), `DateTime` (times and dates as config.json's `"dateTime"` says, a pill's own over it: `time(ms, o)`, `hour(ms, o, ap)` (a row of hours: "18", "6PM"), `hourOnFace(h, o)` and `amPm(h, o)` (a time you set: "6" + "PM"), `date(d, o, short)`, `timeFormat(o)`, `dateFormat(o)`, `twelveHour(o)`, `weekStart(o)`, `weekStartOf(d, o)`, `weekNumber(d, o)`, `weekNumbers(o)`; `when(ms, o, long)` for when a mail or a message came, `clock(s, pad)` for a running time ("3:05"), `duration(s)` for a length in words ("1 h 5 min"): no pill writes these by hand), `Theme`, `L` (the bar's language: `t` for text by key, `lang`, `locale`, `cap`, `pad`, `hhmm`: 24 h for other programs), `Config` (config.json and the
  pills' settings), `Location` (the bar's place: `name`, `lat`, `lon`, `set()`; `ipc call location
  set <name> <lat> <lon>`; and your home, config `"home"`: `home` (null: none), `setHome()`, `clearHome()`,
  `isHome(lat, lon)`; `ipc call location setHome|home|clearHome`; `atHome`, `setAtHome(on)`, `ipc call
  location atHome true|false`: config `"location": "home"`, the bar's place is your home), `Catalog` (the themes and languages there are), `KeyMap` (your keys file, keys.json: `action("bar", event)` → the action a key press is, or ""; `keysOf(part, action)`; `is(e, "mail.reply")` for a pill's card key; `setKeys(part, action, keys)`
  writes them; `label(action)` its words (`<owner>.key_<what>` in the owner's languages: every action needs one, `devtools/language-check.py` says which lack it); `listen(fn)`: the next key pressed on the bar goes to `fn` as keys.json spells it, "" for Esc (⚙'s rebinding; `grab(e)` first in Bar.qml's and PillBox's key handlers); [keys](keys.md#your-keys-file)), `Rules`,
  `SpecialWorkspaces` (which special workspace each monitor shows), `Services` (the background
  services, below).
- **`Html.js`** (`import "../../elements/Html.js" as Html`): text that has markup in it: `text(s)` what it
  says (a line for each paragraph, tags gone, `&amp;` and the like read), `escape(s)` a text as it is
  inside markup, `unescape(s)`. No pill does this by hand (`tests/html_test.js`).

## Background services

A pill is two parts: its **backend**, the singleton that does the work (what it receives and answers
through [Share](#share), alarms, OSDs, keys), and its **view**, the pill on the bar. A pill in
config.json's `"services"` runs its backend without the view: `elements/Services.qml` makes the
singletons its `<Name>Config.json` names in `"service": { "backends" }`. The pill still stands alone:
its core never depends on another pill; what it gives others is an extra.

What a backend keeps to, so it works the same with or without its pill:

- **It reads its own settings**: `readonly property var settings: Config.settingsOf("weather")` (the
  defaults with the user's over them, from the pill's entry on the bar or in `"services"`). A pill
  never hands its settings to its backend, by `=` or a `Binding` (`tests/shareids_test.js` checks it).
  A setting only the backend reads still has its property in the pill, where config.json's values
  land, marked `// (Cava.qml reads it: Config.settingsOf)` so nobody looks for it in the pill.
- **Only what's asked, or what's about time.** Polling for a view only while a pill is seen
  (`Seen`: `SeenBy { key: "system"; on: root.seen }` in the pill, `Seen.any("system")` in its backend;
  what only an open card needs under its own key, `"system.card"` with `on: root.open`; never a count
  kept by hand); without one, it works when a question or a parcel comes (the weather fetches when the
  automations ask, if what it has is older than half an hour), or when it's time (an alarm).
- **A receiver that opens its pill** says `view: true` (or `shows: true`, the map): Share offers it
  only while that pill is on a bar. Its answers hold either way (`departures.trip` doesn't take
  places then, but departures still answers `leave-by`).

`Config.isService(type)`, `Config.setService(type, on)` (⚙'s switch), `Config.onBar(type)`,
`PillFiles.service(type)`. The bar's own parts use pills the same way, through Share: the automations ask
the `weather` question and send `do-not-disturb` to whoever takes it.

## Privacy

A pill that keeps something about you (a history, what it learned, a cache with your places in it)
says so, and forgets it when you choose ⚙ → Privacy → Forget everything (`elements/Privacy.qml`):

```qml
QtObject { Component.onCompleted: Privacy.keeps("launcher", () => Language.t("launcher.which_apps_you_start_how_often"),
                                                () => { cfg.launches = {}; cfg.recent = [] }) }
```

The text says what it keeps, in a few words; the function deletes it. Settings, alarms, accounts
and passwords aren't in it: they belong to the user, and the pill's setup removes them. A new kind of
file kept about the user also gets a row in [privacy.md](privacy.md#what-stays-on-your-computer).

A link in text someone else wrote (a notification, a mail) opens with `Share.openLink(url)`: only one
http, https or mailto link is opened, anything else is left (`Share.webLink(url)` says which: the
link, or ""). tests/share_test.js faults an `onLinkActivated` that opens a link unchecked.

## Share

**Share** is how pills hand things to each other and ask each other, without knowing each other: a
place, a link, an event, a trip. A pill that can take something, or answer something, says so once;
a pill that has something asks who takes it and shows them as a "Send to…" row (`SendTo`); the bar
routes it and never reads it. A pill never names another pill's receiver in its code: who gets what
is the person's choice (`tests/share_test.js` checks it). It's the same from outside: a script, or the
phone (through KDE Connect and the system's `geo:` handler), sends through `ostrobar share send …`,
and what comes in is shown, never acted on by itself (one receiver that only shows it, like the map,
takes it; otherwise a notification asks where it goes). An app with a receiver of its own on the bar
sends with `ostrobar share sendFrom <app> <type> <data> <label>`: its own receiver (the one whose
`app` is that name) isn't offered what it sent. Snaps' *Send To…* does that with its pictures.

A **parcel** is `{ type, data, label, from, key }`, its data in a standard format; `elements/Share.qml` lists the ones in use
and `tests/share_test.js` holds pills to that list:

| type | data |
|---|---|
| `geo` | a place: a geo: URI (RFC 5870), `geo:59.3293,18.0686?q=Riksdagen`; `Share.geo(lat, lon, name)` makes one, `Share.place(text)` reads one (and the links map sites and phones share) |
| `text/plain` | text |
| `text/uri-list` | links, one a line |
| `text/calendar` | an event: iCalendar (RFC 5545), one VEVENT. `Share.event({ uid, title, start, end, location, alarm })` makes one (times in ms, alarm in minutes before the start), `Share.readEvent(text)` reads one (UTC, local or TZID times, whole days, a VALARM's TRIGGER) |
| `notification` | something to tell you elsewhere (the phone pings): its text |
| `do-not-disturb` | `on` or `off`: the automations send it by the clock; the notification pill takes it |
| `brightness` | the screen's brightness, `1`–`100`: an automation's `set`; the brightness pill takes it |
| `map-scheme` | `auto`, `light` or `dark`: an automation's `set`; the map takes it |
| `picture` | one or more picture files: `file:` URIs (RFC 8089), one a line, `file:///home/me/Pictures/shot.png`; `Share.picture(path or [paths], label)` makes one (no label: the file's name, or "3 pictures"), `Share.pictureFiles(text)` reads one: the paths, each local, absolute and with a picture's ending, at most 100, else `[]` |

An automation's `set` sends the types `Share.settable` lists (`settable: true` in `Share.formats`) when its
time starts and withdraws them when it ends. A receiver of one keeps what was there before it in its
ledger and puts it back on the withdraw: an automation never names a pill, and a pill knows nothing of automations.
| `application/gpx+xml` | a trip or route: GPX 1.1, one track a leg (its name the line, "" walking; its type the mode, `walk`; its first and last point named and timed). `Share.gpx({ name, legs: [{ line, mode, walk, from, to, start, end, shape }] })` makes one (times in ms, `shape` `[[lat, lon], …]`), `Share.readGpx(text)` reads one (tracks, or another app's route points) |

**Ids.** `from` is the sending pill's name, `key` what the thing is to it, made of what doesn't change
about it: an event's uid, a departure's line and timetabled time (not its delay). Share makes the
parcel's id from them, `from:` and a hash of the key, so the receivers' files don't say what the
things were. The same key again is the same thing: the receiver moves what it made instead of making
another (an event sent twice to the alarm is one alarm). No key: a new id each time (`Share.newId`).
The sender can make the id again any time (`Share.idOf(from, key)`), so it needn't keep it; it may
take back only its own (the id starts with its name). Parcels from outside get `outside:` ids.

```qml
// take something (a backend's Component.onCompleted); receive gives back "" or a text the sender may
// show ("Alarm 07:40"), or null when it can't take this one (it says why itself)
Share.accept("clock.alarm", { types: ["text/calendar"], label: () => Language.t("clock.alarm"), icon: "alarmClock",
    receive: p => …,                 // p: { type, data, label, from, id }
    state: id => …,                  // "active", "done" (rung, used, past), "gone"; undefined: can't say
    withdraw: id => … })             // state and withdraw: optional
//   view: true                     a receiver that opens its pill: offered only while the pill is on a bar
//   claims: note => …              notifications the pill shows itself (note: { app, entry, summary, body });
//                                  true leaves them out of the bell's list (Share.claimedBy; types: [])
// a receiver keeps the ids it was sent beside what it made of them, in its own state file
readonly property var ledger: Share.ledger("clock-share.json")
ledger.remember(p.id, alarm.id); ledger.find(p.id); ledger.forget(p.id); ledger.idsOf(alarm.id)
// a parcel as text a person reads (for a mail or a message): { title, text }, or null (a trip, bad data);
// a place: its name and an OpenStreetMap link, an event: its title, when and where
Share.asText(p)

// offer something, in a card (onSent gives the receipt { to, id, ok, info })
SendTo { from: "calendar"; parcel: Object.assign(Share.geo(lat, lon, name), { key: ev.uid }); except: "map.show" }
//   (two rows in one card: label: Language.t("<pill>.place_to") says what each sends; default "Send to")
//   where the pill (the parcel's from) sent that type last comes first; only one taker: one button,
//   "Event to Alarm". Share.targets(type, except, from) gives the same order
// a pill's own "show it" button (departures' map button): the one pill that shows that type
Share.show(parcel); Share.showers(type)
// follow it up later, without knowing who took it
Share.state(receipt)                 // undefined is "can't say" (the pill isn't there, or hasn't started): never "gone"
Share.withdraw(receipt, "departures")
// a receiver whose state() answers may have changed (an alarm rang): bindings on Share.state follow
Share.changed()
```

**Ask.** A question any pill may answer; the asker shows the answers as they come, and nothing when
no pill answers it (on the bar, or as a [background service](#background-services)). Answers are kept 15 minutes by the question; one that comes after 30
seconds, or after the question was asked anew, is dropped.

```qml
// ask (from a binding's change, not inside a binding)
leaveQ = Share.ask("leave-by", { to: Share.geo(lat, lon).data, arrive: start, modes: ["transit"],
                                 from: Share.geo(home.lat, home.lon).data })
Share.answers(leaveQ)    // [{ by, label, icon, answer }]: grows as they come in
Share.waiting(leaveQ)    // someone's still answering
// answer (in accept): reply(answer), reply([]) for "none", reply(null) for "not mine to answer"
answers: { "leave-by": (q, reply) => … }
```

| Question | Asked with | Answer |
|---|---|---|
| `weather` | `{}` | `{ condition, temp, place, hours }`: the weather now at the bar's place, `hours` the forecast for the next hours (`[{ at (ms), condition }]`), `days` for the next days (`[{ date, condition, min, max }]`), `condition` one of `clear`, `partly`, `cloudy`, `fog`, `rain`, `sleet`, `snow`, `thunder` (the automations' words). The weather pill answers, fetching first if what it has is old |
| `leave-by` | `{ to, from }` (geo: URIs; `from` your home), `arrive` (ms), `modes` (`transit`, `walk`, `bike`, `car`) | `[{ mode, leave (ms), duration (s), label }]`: when to leave to be there in time. The map answers every mode from home; departures answers `transit` from your stop, your walk to it counted |
| `events` | `{ from, to }` (ms) | `[{ title, calendar, start, end, allDay }]` (ms): the events in that time; an all-day one runs from midnight to the midnight after its last day. The calendar answers, reading khal on its own |

A place sent out by an answer goes through `Location.outward` like any other ([privacy](privacy.md)).

What comes in is anyone's who runs as you, so it's treated as untrusted: a known shape of type name,
at most 64 KB, one question at a time, shown with its markup escaped (`Share.plain`), never acted on by
itself; commands get it as an argument, never through a shell (a `busctl` call ends its options with
`--`). A receiver checks what it's given before using it: a place is read with `Share.place` and made
anew from its numbers (`Share.geo`), a link opened only if it's one web link, an event read with
`Share.readEvent` (its UID only letters, digits and `.@+=-`).

The bar's own receivers: **Copy** (the clipboard; a place as an OpenStreetMap link; one picture as the
picture, several as files), **Open in the browser** (a place on openstreetmap.org, or a web link) and,
with Snaps installed, **Snaps album** (`bar.snaps`, `app: "snaps"`: pictures into an album Snaps asks
for, moved into its library) and, while the wallpaper follows the theme (`themeApps` `"wallpaper"`),
**Wallpaper** (`bar.wallpaper`: one picture as the wallpaper of the theme on now, config.json
`"wallpaper"` `"pictures"` for that theme only; taken back, what it replaced comes back). Pills' receivers so far: the map (`atlas.show`,
shows a place, answers `leave-by`; `atlas.route` shows a trip), the phone (`phone.send`: a place, link,
text, event or pictures, and a `notification` as a ping), departures (`departures.trip`: a trip to a place;
answers `leave-by`), the clock (`clock.alarm`: an event as an alarm), the calendar (`calendar.add`:
an event in its calendar), the mail (`mail.compose`: a place, link, text or event as a new mail), the
weather (`weather.now`: answers `weather`) and the notifications
(`notification.dnd`: `do-not-disturb`). Departures' reminders and the calendar's events go to whoever takes
`text/calendar`; a ringing alarm to whoever takes a `notification`.
`qs … ipc call share targets <type>` lists who takes a type. **What's there now**:
`ostrobar share catalog` (or `Share.catalog()` in QML) gives, as JSON, every receiver on the running
bar (what it takes, the questions it answers, whether it can say what became of something or take it
back), every format with what its data is and how to make and read it, every question with what it's
asked with and what it answers, and who takes or answers each. It's built from what the pills said when
they started, so it shows exactly what a new pill can use on this bar. A new format or question goes
into `Share.formats` / `Share.questionInfo` with its line in this page.


## A Python pill's API

A folder with a `pill.py` (and a `<Name>Config.json` for settings), using `elements/scripts/ostrobar.py`;
the bar draws it (`elements/PythonPill.qml`).

- **`pill.show(…)`**: `text` and `icon` in the bar (a Nerd Font glyph, or an icon name of the
  theme's: `"cpu"`, `"folder"`), `color` for the icon (a role or hue of the theme's: `"accent"`,
  `"warning"`, `"green"`, or `"#rrggbb"`), `hidden`, and the `card` shown on hover: a `title`, a
  `width` and its `items`. Nothing to show (no text, no icon) hides the pill.
- **The items**: `text(s, style)` (`"soft"`, `"dim"`, `"bold"`), `heading(s)`, `row(label, value,
  icon, color, action)` (with an action it's clickable), `bar(label, value 0–1, text, color)`,
  `buttons(button(label, action, icon, accent), …)`, `separator()`, and for changing things:
  - `toggle(label, on, action, icon)`: a switch; a click sends the action with `event["value"]`,
    the new state (it shows that state until the script shows it again)
  - `slider(label, value, action, min, max, step, text, color)`: sends the action with
    `event["value"]` when it's let go (or scrolled a step); `text` on the right, else the value
  - `listing(row(…), …, show=8)`: rows in a list that scrolls when there are more than `show`
  A toggle, a slider and a clickable row are reachable with the keyboard too (Super+B), and using
  one on a card that's only hovered pins it.
- **Events**: `pill.on("<action>")` for a button, a clickable row, a toggle or a slider (the last
  two with `event["value"]`), `"open"` when the card opens, `"click"` for a click that doesn't open
  it (middle, right, or left on a pill without a card; `event["button"]`).
- **Settings**: `pill.settings`, a dict: `"settings"` in its `<Name>Config.json`, with
  `config.json`'s values over them (`{ "<name>": { "every": 30 } }`). `pill.lang` is the bar's
  language.
- **Its text in the bar's language**: `pill.t("disks.card.free", size=n)`: a key from the pill's
  own `languages/<code>.json` `"text"`, else its `en.json`, as the bar's `Language.t` ([languages](../../languages/README.md));
  `{size}` filled in, a number's forms by `count`, the language's decimal mark. Switching the bar's
  language starts it again. `devtools/language-check.py` checks the files against the calls.
- **Keyboard and screen readers**: every item is a stop, read as it shows (a toggle with on / off, a
  slider with what it sets). `spoken="…"` on any item (and `button`) is what a screen reader says
  instead; `pill.show(name="…")` the pill's name (else the card's title, else the folder's).
- **Errors**: what it prints to stderr goes to the log. If it stops with an error, the pill shows
  ⚠, its card the last lines, and it's started again (after 2.5 s, then longer each time). It also
  starts again when `pill.py` changes, and when the bar's language does. Print nothing else to stdout: that's where the bar reads.

Without the helper, the same by hand: each line on stdout is the whole state as JSON
(`{"text", "icon", "color", "hidden", "card": {"title", "width", "items": [{"type": "row", …}]}}`),
and stdin brings `{"event": "open"}`, `{"event": "click", "button": "middle"}` and
`{"event": "action", "action": "refresh"}` (a toggle and a slider add `"value"`); the settings
are JSON in `OSTROBAR_SETTINGS`. A new state with the same kinds of items in the same order redraws
them in place (a slider in use, the keyboard's place and a list's scroll stay); another order makes
them again. The
helper is `elements/scripts/ostrobar.py`, the drawing `elements/PythonPill.qml`.
