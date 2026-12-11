# Make a pill

A pill lives in a folder named after it. Your own go in **`~/.config/ostrobar/pills/`**, next to
your config, so they stay yours: an update of the bar never touches them. `pills/example/` is a template to start from:

1. Copy `pills/example/` to `~/.config/ostrobar/pills/<name>/` and rename its two files:
   `<Name>Pill.qml` and `<Name>Config.json` (`lockKey` → `LockKeyPill.qml`). One word, or
   camelCase: no dashes. The name can't be one the bar's own pills have.
2. Put `"<name>"` in a row of your `config.json`. Within a few seconds the bar finds the folder
   and reloads with it there.

**A pill that comes with the bar** (one to commit to ostrobar itself) goes straight into `pills/<name>/`
instead (the bar finds it there by itself), and gets its entry in `pills/catalog.json`, the list of every
pill that installs holding only some read: `python3 devtools/catalog.py` (again whenever its README's first
paragraph, its settings or its packages change).

3. Fill in `<Name>Config.json`: its settings with their defaults (a comment above each explains
   it), the packages it needs in `"dependencies"`, and a `"setup"` script if it needs an account or
   a pairing. Every key, and what a setup script gets: [the framework](../reference/framework.md#nameconfigjson).
4. Give it a `README.md` like the bar's pills have (`pills/weather/README.md`), with the two
   generated blocks; `python3 devtools/docs.py` fills in its settings and requirements.

There are two kinds of pill:

- **`ButtonPill`**: a button. An icon and/or text, and something happens on click.
- **`CardPill`**: a pill that opens something: a **peek** on hover and a **full** view on click,
  each as a **card** growing out of the box or a **panel** under the bar.

## A button

A button that shows/hides a scratchpad special workspace:

```qml
// pills/scratch/ScratchPill.qml
import QtQuick
import Quickshell.Hyprland
import qs.elements

ButtonPill {
    property string workspace: "scratch"    // a setting: its default in ScratchConfig.json
    icon: Theme.icon("scratch", "")   // the theme's, else this one
    active: SpecialWorkspaces.activeSpecial[box?.window?.screen?.name ?? ""] === "special:" + workspace
    onClicked: Hyprland.dispatch(`hl.dsp.workspace.toggle_special(${JSON.stringify(workspace)})`)
}
```

`box?.window?.screen` is the monitor this bar is on. Use it for anything per monitor.

## A card

The ISO week number in the box, and this week's days in a card on hover:

```qml
// pills/week/WeekPill.qml
import QtQuick
import Quickshell
import qs.elements

CardPill {
    id: root
    SystemClock { id: clock; precision: SystemClock.Minutes }
    readonly property var monday: { const d = new Date(clock.date); d.setHours(0, 0, 0, 0); d.setDate(d.getDate() - (d.getDay() + 6) % 7); return d }
    function isoWeek(d) {
        const t = new Date(d); t.setHours(0, 0, 0, 0); t.setDate(t.getDate() + 3 - (t.getDay() + 6) % 7);
        const w1 = new Date(t.getFullYear(), 0, 4);
        return 1 + Math.round(((t - w1) / 86400000 - 3 + (w1.getDay() + 6) % 7) / 7);
    }

    tab: Glyph {     // text and icons, sized by what they draw: as much room on both sides
        y: Math.round((parent.height - implicitHeight) / 2)
        text: Language.t("week.tab", { week: root.isoWeek(clock.date) })
        color: root.tabHovered || root.open ? Theme.aqua : Theme.text
    }

    peekWidth: Theme.card("XS")                          // a standard width: XS S M L XL
    peekHeight: Theme.space(8) + 7 * Theme.control + Theme.space(2)
    peekView: Component { Item {     // built as it opens
        width: root.peekWidth; height: root.peekHeight
        Text {   // the heading, beside the box's tabs
            x: (root.box ? root.box.headerLeft : 0) + Theme.space(3); y: Theme.space(1.5)
            text: Language.cap(Language.locale.toString(root.monday, "MMMM yyyy"))
            color: Theme.textDim
            font.family: Theme.font; font.pixelSize: Theme.fs("small"); font.bold: true
        }
        Column {
            x: Theme.space(3); y: Theme.space(8)
            Repeater {
                model: 7
                delegate: Text {
                    required property int index
                    readonly property var day: new Date(root.monday.getFullYear(), root.monday.getMonth(), root.monday.getDate() + index)
                    height: Theme.control
                    text: Language.cap(Language.locale.toString(day, "dddd d MMMM"))
                    color: day.toDateString() === clock.date.toDateString() ? Theme.green : Theme.text
                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                }
            }
        }
    } }
}
```

Its words, by key (`week.tab`: the pill's folder, then the name), in English:

```jsonc
// pills/week/languages/en.json
{ "text": { "tab": "wk {week}" } }
```

and `"tab": "v. {week}"` in `languages/sv.json` beside it, for Swedish.

Then `{ "notes": ["scratch", "week"] }` in a row of `config.json` gives one box with both: hover
the week and the card grows out of the box with ✎ as a tab.

Variations:

- **A panel instead of a card**: `peekStyle: "panel"` (and `panelAlign`). That's only the pill's own
  way: the user can choose either for any card pill (`"opensAs"`, ⚙ → Pills), so make its views
  work both ways: `CardHeading` / `CardHeaderRow` for the top row (they follow `style`), and the
  content below the top row (`y` from `Theme.px(34)`); a view laid out for one style only can move
  by `styleFor(mode)` (the calendar, the launcher).
- **A bigger view on click**: add `full: Item { … }` with `fullWidth` / `fullHeight`
  (`fullStyle` decides card or panel).
- **Click only**: leave `peek` empty and set `full`. Hovering then does nothing (`clock`).
- **Keys**: `onKeyPressed: e => { if (e.key === Qt.Key_Space) { …; e.accepted = true } }`.
  A text field in the view takes the keyboard by itself; set `focusItem` to have it focused on open.
- **A keybind**: in its backend singleton, an `IpcHandler` that emits a signal. In the pill, a
  `Connections` on it that acts only if `here` (copy `here` from any pill) and calls `pin()`,
  `close()` or toggles `hoverOpen`.
- **Another pill's features** (an alarm, a calendar event, when to leave): through Share, see
  [Share](../reference/framework.md#share).

## Before you're done

- **Self-contained.** No references to other pills' folders, to `Bar.qml` or to `config.json`. Read
  data from a backend singleton in its own folder, reach other pills through Share, and `box` / `window`
  for the rest.
- **Names that are taken.** Some property names belong to the framework: [the list](../reference/framework.md#names-a-pill-cant-use).
- **Hiding.** Set `shown` (or `away`), never `visible`. The pill shrinks away and grows back by itself
  (`reveal`); `present` stays true until it has gone. Don't declare a `shown` of your own.
- **Text.** By key, `Language.t("<name>.card.title")` (`Language.t("<name>.card.free", { size: gb })` for
  values), with its English in the pill's `languages/en.json` and the translations beside it
  ([languages](../../languages/README.md)); `devtools/language-check.py` lists what's missing.
- **What it needs.** `python3 commands/check.py --all` checks every pill's `"dependencies"`, yours too.
- **Colours and sizes.** From `Theme`, so it matches everything else: a role (`accent`, `error` …)
  for a meaning, a hue for telling things apart; a look of its own in
  `themes/default.json` ([A pill's own colours](pill-colours.md)).
- **Keyboard and screen readers**: see the next section; `devtools/check-pill.py <name>` shows how
  yours does.
- **Its own backend** (a singleton in its folder) is used with `import qs.pills.<name>`, also from
  inside the folder: without it, a file gets a second copy of the singleton.
- **Its backend reads its own settings** (`Config.settingsOf("<name>")`), the pill doesn't hand them
  over: then it works the same as a [background service](../reference/framework.md#background-services).
  If it does something useful with no pill shown (takes things through Share, answers a question, an
  OSD, keys), say so in `<Name>Config.json`: `"service": { "backends": ["Mine"], "gives": "…" }`. A
  receiver that opens the pill gets `view: true`.
- Each `Share.accept` name is an **extra**, opt-in: list it in `<Name>Config.json`'s `"extras"` with one
  plain sentence of what someone gets with it on (`"extras": { "mine.show": "Places from other pills
  open in Mine." }`), and in [extras.md](../reference/extras.md). Until it's turned on, nothing is
  sent to it and it's asked nothing; a pill that uses another's extra does without it, quietly.
- The installer's line (the first sentence of `<Name>Config.json`'s comment), `"gives"` and each extra
  are in English there; the same words go in the pill's `languages/en.json` as `config.about`,
  `config.gives` and `config.extra.<name>`, translated in the other languages' files.
  `devtools/language-check.py` says when en.json and Config.json differ; the installer and ⚙ show them
  through `Language.pillConfig` / `language.pill_config_text`.
- Its name, description and each setting's name and explanation for ⚙ go in its languages too
  (`pill_name`, `description`, `setting.<key>`, `setting.<key>.note`, `setting.<key>.option.<value>`:
  [languages/README.md](../../languages/README.md#a-pills-name-description-and-settings)); then
  `python3 devtools/catalog.py`.

## Keyboard and screen readers

Nobody has to, but most of it comes for free: built from the bar's elements, a pill can be used
with the keyboard (Super+B) and heard with a screen reader without anything more.

**What you get from the elements**:

- `Chip`, `IconButton`, `ActionButton`, `Slider`, a field: reached by the keyboard and said by a
  screen reader, with their role and state ("Dark, on"; "Volume, 40 percent").
- `CardList`, `CardRow`, `CardFlow`, `CardColumns`, `CardGrid` ([Card layout](../reference/framework.md#card-layout)):
  the keyboard goes through the card the way it's laid out (↑/↓ in a list, ←/→ along a row), and
  a list of like things can say "3 of 8" (`announcePosition: true`).
- `CardHeading` / `CardHeaderRow`: the title and the buttons in the card's top row; `Glyph`: the
  pill's text and icons.

**What only you can say**:

- An icon or a sign has no words: an `IconButton`'s `hint: Language.t("<name>.refresh")`, a `Chip`'s
  `accessibleName` ("+" → "New event").
- Something clickable of your own (a `MouseArea` on a row): `cursorShape: Qt.PointingHandCursor`
  (that's how the keyboard finds it) and, on the row, `readonly property bool a11ySpeaks: true`
  with `Accessible.name` (what a screen reader says for it).
- Text worth stopping on (a forecast, an event): `readonly property bool navStop: true`.
- A slider of your own: `navAdjust(d)`; a grid of your own (days) is a group: `navGroup` /
  `navOwnKey`. Details: [The keyboard](../reference/framework.md#the-keyboard).

**Check it** with the bar running:

```sh
python3 devtools/check-pill.py <name>          # every stop in its card, what's said, what Tab reaches
python3 devtools/check-pill.py <name> --orca   # … and what Orca really says (Orca installed)
```

It goes to the pill, opens its card, goes through it with Tab and back with Esc, and marks what
says nothing or only a sign. It only reports; nothing it says is a rule.

## Use another pill's features

Pills don't import each other or name each other. To hand something over (a place, an event), send
it to whoever takes its type: a `SendTo` row in the card, the person chooses. To get an answer (when
to leave), ask a question any pill may answer (`Share.ask`). Give what you send a `from` and a `key`,
so sending it again moves what's there, and you can ask what became of it (`Share.state`). With no
such pill on the bar, nothing is offered and your pill still works: [Share](../reference/framework.md#share).
To see what the running bar offers, its receivers, formats and questions, and how to make each:
`ostrobar share catalog`.
