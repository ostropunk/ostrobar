# Your first pill in Python

In this tutorial you make the same pill as in [your first pill](first-pill.md), the days left to
a date, but in Python: a script that says what to show, which the bar draws in the theme. It
takes about 10 minutes. You need the bar running and Python, nothing else; no QML.

## 1. A folder and a script

A pill lives in a folder named after it. Your own go in `~/.config/ostrobar/pills/`:

```sh
mkdir -p ~/.config/ostrobar/pills/daysTo
```

In it, make `pill.py`:

```python
from datetime import date

from ostrobar import Pill

pill = Pill()


def next_christmas():
    today = date.today()
    this_year = date(today.year, 12, 24)
    return this_year if this_year >= today else date(today.year + 1, 12, 24)


def update():
    days = (next_christmas() - date.today()).days
    pill.show(text=str(days), icon="calendar", color="warning" if days <= 7 else "")


pill.every(3600, update)    # now, then every hour
pill.run()
```

It counts to the next Christmas Eve. `pill.show()` is all the bar knows of it: the text and the icon in the bar (`"calendar"` is one
of the theme's icons), and a colour for the icon by its role in the theme. `pill.every()` runs
`update` now and then every hour; `pill.run()` waits for the bar.

## 2. Put it on the bar

Add `"daysTo"` to a row of `"bar"` in your `~/.config/ostrobar/config.json`, at the end of the
right row for example (no `"bar"` there yet? copy it from the bar's `config.default.json` first):

```jsonc
"right": [ …, "power", "daysTo" ]
```

Save. Within a few seconds the bar finds the folder, starts `pill.py`, and shows the days left.
(A ⚠ may show for a moment first, until it has found the folder.)

## 3. A card on hover

A Python pill's card is built from ready-made items: text, rows, meters, buttons, toggles,
sliders. Replace `pill.py` with:

```python
from datetime import date

from ostrobar import Pill, button, buttons, row, separator

pill = Pill()


def next_christmas():
    today = date.today()
    this_year = date(today.year, 12, 24)
    return this_year if this_year >= today else date(today.year + 1, 12, 24)


def update():
    when = next_christmas()
    days = (when - date.today()).days
    pill.show(text=str(days), icon="calendar", color="warning" if days <= 7 else "", card={
        "title": "Christmas",
        "width": 300,
        "items": [
            row("Date", when.isoformat(), icon="calendar"),
            row("Weeks", f"{days // 7} w {days % 7} d", icon="clock"),
            separator(),
            buttons(button("Count again", "refresh", icon="refresh")),
        ],
    })


@pill.on("refresh")         # the button's action
def refresh(event):
    update()


pill.every(3600, update)
pill.run()
```

Save: the bar starts the script again by itself. Hover the pill, and the card opens with your rows
and the button. Click **Count again**: the bar sends the button's action, `"refresh"`, to the
script, and `refresh` runs.

## 4. Settings

The date and the name can be settings. Make `DaysToConfig.json` in the folder (the pill's name
with a capital first letter):

```jsonc
{
    "dependencies": [],
    "settings": {
        "date": "",             // the day to count to, YYYY-MM-DD; "": the next Christmas
        "label": "Christmas"    // the card's title
    }
}
```

In `pill.py`, read them from `pill.settings`; change the two lines that name the date and the
title:

```python
    when = date.fromisoformat(pill.settings["date"]) if pill.settings["date"] else next_christmas()
```

```python
        "title": pill.settings["label"],
```

Now count to a day of your own: in your `config.json`, put the pill with its settings in place of
`"daysTo"` in the row, with a date a few months ahead and its name:

```jsonc
"right": [ …, "power", { "daysTo": { "date": "YYYY-MM-DD", "label": "My birthday" } } ]
```

Save, and it counts to your day.

## What you've made

A pill in Python: a folder with a `pill.py` and its settings, drawn by the bar in every theme.
Compared with [the QML pill](first-pill.md):

- **It only says what to show.** The bar draws it from its own items, so it always matches the
  bar, but a layout of your own (a graph, a picture) needs a QML pill.
- **It's a program of its own**, started by the bar and started again when `pill.py` changes or
  stops with an error (the pill then shows ⚠ and the error in its card). What it prints to
  stderr goes to the bar's log.
- **Anything Python can reach** it can show: files, the network, other programs.

From here: [make a pill in Python](../how-to/python-pill.md), and every item and event in
[the Python pill's API](../reference/framework.md#a-python-pills-api). `pills/pythonExample/` uses
each kind of item.

To take it off the bar, remove it from the row; delete the folder to remove it altogether.
