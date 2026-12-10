# Make a pill in Python

A pill can be a Python script instead of QML: a folder with a **`pill.py`** (and, for settings,
a `<Name>Config.json`). The bar draws it in the theme; the script only says what to show. It can't
draw anything of its own, only from the building blocks below, so it's for status, counts, lists
and buttons; anything more is a QML pill. `pills/pythonExample/` is a template (the disks, how
full they are, with each kind of item): copy it to `~/.config/ostrobar/pills/<name>/`, rename its config file, and put
`"<name>"` in a row of `config.json`.

```python
from ostrobar import Pill, row, bar, text, buttons, button, separator

pill = Pill()

def update():
    pill.show(text="42%", icon="cpu", color="warning", card={
        "title": "Load", "width": "XS",     # a standard width: XS, S, M, L, XL (or px)
        "items": [bar("CPU", 0.42), row("Uptime", "3 days", icon="clock"),
                  separator(), buttons(button("Check again", "refresh", icon="refresh"))]})

@pill.on("refresh")         # a button's action; also "open" (the card opened) and "click"
def refresh(event):
    update()

pill.every(10, update)      # now, then every 10 seconds
pill.run()
```

In the bar's language: write the text as a key, `pill.t("disks.card.check_again")`, with its
English in the pill's own `languages/en.json` (`{ "text": { "card.check_again": "Check again" } }`)
and a file per language beside it (`sv.json`: `"card.check_again": "Kolla igen"`). Values by name:
`pill.t("disks.card.free", size=12)` for `"{size} GB free"`; a number's forms by `count`
([languages](../../languages/README.md)).

With the keyboard (Super+B) and a screen reader (check it: `python3 devtools/check-pill.py <name>`): every item is a stop and is read as it shows; a
toggle says on or off, a slider what it sets and where it is. Where what's shown doesn't read well
aloud, give the words: `spoken=` on any item ("2,4 millimetres" for "2.4 mm"), and on a button that's
only an icon (`button("", "refresh", icon="refresh", spoken=pill.t("disks.card.check_again"))`). `pill.show(name=…)`
names the pill (else its card's title).

Everything `pill.py` can show and receive: [the framework](../reference/framework.md#a-python-pills-api).
