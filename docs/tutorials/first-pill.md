# Your first pill

In this tutorial you make a pill that counts the days left to a date: a calendar icon and the number of days in the bar, and on
hover a card with the date and how many weeks that is. On the way you'll see how a pill is put on
the bar, what it shows in the bar and in its card, and how it gets settings. It takes about 15
minutes, and you need nothing but the bar running.

## 1. Copy the example

The bar's `pills/example/` is a template. Your own pills go in `~/.config/ostrobar/pills/`, next to
your config, where an update of the bar never touches them:

```sh
mkdir -p ~/.config/ostrobar/pills
cp -r ~/.config/quickshell/ostrobar/pills/example ~/.config/ostrobar/pills/daysLeft
cd ~/.config/ostrobar/pills/daysLeft
mv ExamplePill.qml DaysLeftPill.qml
mv ExampleConfig.json DaysLeftConfig.json
rm -r themes README.md
```

The pill lives in a folder named after it, `daysLeft`, and its two files are named after it too, with a
capital first letter.

## 2. Put it on the bar

Open your `~/.config/ostrobar/config.json` and add `"daysLeft"` to a row of `"bar"`, at the end
of the right row for example. (If your config has no `"bar"` yet, copy it from the bar's
`config.default.json` first.)

```jsonc
"right": [ …, "power", "daysLeft" ]
```

Save. Within a few seconds the bar finds the folder and shows the pill: "Example" with an ⓘ.
It's the example's code, still. (A ⚠ may show for a moment first, until the bar has found the
folder.)

## 3. Count the days

Replace everything in `DaysLeftPill.qml` with:

```qml
import QtQuick
import Quickshell
import qs.elements

CardPill {
    id: root

    property string date: ""            // "": the next Christmas Eve
    property string label: "Christmas"

    SystemClock { id: clock; precision: SystemClock.Hours }
    readonly property var today: { const d = new Date(clock.date); d.setHours(0, 0, 0, 0); return d }
    readonly property var target: {
        if (date) return new Date(date + "T00:00");
        const christmas = new Date(today.getFullYear(), 11, 24);
        return christmas >= today ? christmas : new Date(today.getFullYear() + 1, 11, 24);
    }
    readonly property int days: Math.round((target - today) / 86400000)

    tab: Glyph {     // text and icons, sized by what they draw: as much room on both sides
        y: Math.round((parent.height - implicitHeight) / 2)
        text: Theme.icon("calendar") + "  " + root.days
        color: root.days <= 7 ? Theme.warning : Theme.text
    }
}
```

Save, and the bar reloads by itself: the pill shows the days left to the next Christmas Eve, or to
`date` once it's set. `tab` is what the pill shows in the bar. Its icon and colours come from the theme (`Theme.icon("calendar")`, `Theme.text`, and
`Theme.warning` for the last week), so switch the theme in ⚙ and watch it follow.

## 4. A card on hover

Add a `peekView` inside `CardPill { … }`, after the `tab` (a Component: the card's content is made as it opens):

```qml
    peekWidth: 320; peekHeight: 90
    peekView: Component { Item {     // built as it opens
        Text {
            x: 16; y: 40
            text: root.label
            color: Theme.text
            font.family: Theme.font; font.pixelSize: 15; font.bold: true
        }
        Text {
            x: 16; y: 62
            text: Language.locale.toString(root.target, "dddd d MMMM yyyy")
                  + " · " + Math.floor(root.days / 7) + " w " + root.days % 7 + " d"
            color: Theme.textSoft
            font.family: Theme.font; font.pixelSize: 12
        }
    } }
```

Hover the pill: the box grows into a card of that size. The text starts 40 px down, leaving the
card's top row to the box's tabs. Click the pill and the card stays open; Esc closes it.

## 5. Settings

`date` and `label` are properties of the pill, so they can be settings. Replace what's in
`DaysLeftConfig.json` with their defaults:

```jsonc
{
    "dependencies": [],
    "settings": {
        "date": "",             // the day to count to, YYYY-MM-DD; "": the next Christmas
        "label": "Christmas"    // what it's called in the card
    }
}
```

Now count to a day of your own: in your `config.json`, put the pill with its settings in place of
`"daysLeft"` in the row, with a date a few months ahead and its name:

```jsonc
"right": [ …, "power", { "daysLeft": { "date": "YYYY-MM-DD", "label": "My birthday" } } ]
```

Save, and the pill counts to your day.

## What you've made

A pill of your own: a folder in `~/.config/ostrobar/pills/` with its code and its settings, on the
bar like any other, in every theme. From here:

- [The same pill in Python](first-python-pill.md): no QML, the bar draws it.
- [Make a pill](../how-to/make-a-pill.md): buttons, panels, keys, a bigger view on click, the
  checklist before sharing one.
- [The framework](../reference/framework.md): everything a `CardPill` can set.
- Text the user reads goes through `Language.t("…")`, so it can be translated: [add a language](../how-to/add-a-language.md).

To take it off the bar, remove it from the row; delete the folder to remove it altogether.
