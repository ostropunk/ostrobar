"""For pills written in Python, in the simple form: pills/<name>/pill.py, drawn by the bar.

    from ostrobar import Pill, row, meter, buttons, button, toggle, slider, listing

    pill = Pill()

    def update():
        pill.show(text="42%", icon="", card={"title": "Disk", "items": [meter("/", 0.42)]})

    @pill.on("refresh")          # the action of a button, or "open" or "click"
    def refresh(event):
        update()

    @pill.on("volume")           # a slider or a toggle has its new value in event["value"]
    def volume(event):
        set_volume(event["value"])

    pill.every(60, update)       # now, then every 60 seconds
    pill.run()

pill.settings has the pill's settings: the usual values from "settings" in <Name>Config.json, and
the user's own from config.json. pill.lang is the bar's language.

pill.t("<name>.free_space", size="2 GB") finds a text by its key, in the pill's own
languages/<lang>.json under "text". If it isn't translated, the text in en.json is used. {size} in
the text is replaced by the value, and count= picks the right form of a text with a number.

pill.time(), pill.date(), pill.percent(0.42) and pill.temperature(21) write values the way the user
has chosen. pill.start(["kitty"]) starts a program that should continue to run without the pill.

Don't print anything else to stdout, because the bar reads it. What you print to stderr ends up in
the bar's log. If an error stops the pill, it is also shown on the pill's card.
"""
import datetime
import inspect
import json
import os
import queue
import re
import subprocess
import sys
import threading
import time
import traceback

__all__ = ["Pill", "text", "heading", "row", "meter", "buttons", "button", "separator", "toggle", "slider", "listing", "plural_of"]


def strip_comments(src):
    """Removes // comments from JSON, but not from inside its strings."""
    out, i, in_str = [], 0, False
    while i < len(src):
        c = src[i]
        if in_str:
            out.append(c)
            if c == "\\":
                out.append(src[i + 1:i + 2])
                i += 1
            elif c == '"':
                in_str = False
        elif src.startswith("//", i):
            while i < len(src) and src[i] != "\n":
                i += 1
            continue
        else:
            in_str = c == '"'
            out.append(c)
        i += 1
    return "".join(out)


def loads(src):
    """Reads JSON as the bar does, with // comments and trailing commas."""
    return json.loads(re.sub(r",(\s*[}\]])", r"\1", strip_comments(src)))


class Pill:
    def __init__(self):
        self.settings = json.loads(os.environ.get("OSTROBAR_SETTINGS") or "{}")
        self.lang = os.environ.get("OSTROBAR_LANG", "en")
        self._formats = json.loads(os.environ.get("OSTROBAR_FORMATS") or "{}")
        self._handlers = {}
        self._timers = []                # [seconds, function, next time]
        self._events = queue.Queue()

    def t(self, s, **values):
        """Returns the text with the key s in the bar's language, such as "disks.card.title".

        It is read from "text" in the pill's languages/<lang>.json, or from the bar's own if the key
        starts with "bar.". A text that isn't translated is in English. Values such as count=3 and
        name="sda" replace {count} and {name} in the text."""
        return _tr(s, self.lang, values)

    def time(self, at=None):
        """Writes a time as the user wants it, such as "14:05" or "2:05 PM". Without a datetime, it is now."""
        at = at or datetime.datetime.now()
        if self._format("dateTime", "clock", "24h") == "24h":
            return f"{at.hour:02}:{at.minute:02}"
        return f"{(at.hour + 11) % 12 + 1}:{at.minute:02} {'AM' if at.hour < 12 else 'PM'}"

    def date(self, day=None):
        """Writes a date or datetime as the user wants it. Without one, it is today."""
        day = day or datetime.date.today()
        names, weekday = self._formats.get("names") or {}, day.isoweekday() % 7

        def part(found):
            sign = found.group(0)
            if sign[0] == "'":
                return found.group(1) or "'"
            sign = "LLLL" if sign[0] == "L" else sign
            if sign in names:
                return names[sign][weekday if sign[0] == "d" else day.month - 1]
            number = {"d": day.day, "M": day.month, "y": day.year % 100 if sign == "yy" else day.year}[sign[0]]
            return f"{number:02}" if len(sign) == 2 else str(number)
        return re.sub(r"'([^']*)(?:'|$)|d{1,4}|M{1,4}|L{1,4}|y{2,4}", part, self._format("dateTime", "date", "yyyy-MM-dd"))

    def percent(self, share):
        """Writes 0.42 as "42%" or "42 %", depending on the language."""
        return self.t("bar.percent", n=round(share * 100))

    def temperature(self, celsius):
        """Writes degrees Celsius in the unit that the user wants, such as "12°" or "54°"."""
        fahrenheit = self._format("units", "temperature", "celsius") == "fahrenheit"
        return f"{round(celsius * 9 / 5 + 32 if fahrenheit else celsius)}°"

    def _format(self, of, key, otherwise):
        return (self._formats.get(of) or {}).get(key) or otherwise

    @staticmethod
    def start(command):
        """Starts a program that should continue to run without the pill, such as an app or xdg-open.

        The pill's limits don't apply to it, and it isn't stopped together with the pill. For a program
        that belongs to the pill, use subprocess instead."""
        own = ["systemd-run", "--user", "--scope", "--quiet", "--collect", "--slice=app.slice", "--"]
        quiet = dict(stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, start_new_session=True)
        try:
            return subprocess.Popen(own + list(command), **quiet)
        except FileNotFoundError:
            return subprocess.Popen(list(command), **quiet)

    def show(self, text="", icon="", color="", hidden=False, card=None, name=""):
        """Shows the pill. Each call replaces everything that was shown before.

        text    the text on the bar
        icon    a character from the icon font, or the name of one of the theme's icons
        color   the icon's colour, by its name in the theme, such as "accent", "warning" or "green"
        hidden  hides the pill. It is also hidden if there is nothing to show
        card    the card: {"title": …, "width": …, "items": [text(…), row(…), …]}
        name    what a screen reader calls the pill, such as "Disks". Without it, the card's title is
                used, or else the name of the pill's folder

        The card's width is "XS" (300 pixels), "S" (400), "M" (600), "L" (800), "XL" (1000) or a number
        of pixels. It grows with the size of the bar."""
        state = {"text": str(text), "icon": icon, "color": color, "hidden": hidden}
        if name:
            state["name"] = str(name)
        if card:
            state["card"] = card
        sys.stdout.write(json.dumps(state, ensure_ascii=False) + "\n")
        sys.stdout.flush()

    def on(self, name):
        """Registers a function to run when something happens.

        name is the action of a button, row, toggle or slider, or one of these:
        "open"   the card has opened
        "click"  a click that doesn't open the card: with the middle or right button, or with the left
                 one if the pill has no card

        The function can take the event as an argument: {"event": …, "action": …, "button": …,
        "value": …}. "value" is True or False for a toggle, and a number for a slider."""
        def register(fn):
            self._handlers[name] = fn
            return fn
        return register

    def every(self, seconds, fn):
        """Runs fn when the pill starts, and then once every `seconds`."""
        self._timers.append([seconds, fn, 0.0])

    def run(self):
        """Waits for events and timers until the bar closes. Call it last."""
        threading.Thread(target=self._read, daemon=True).start()
        while True:
            now = time.monotonic()
            for t in self._timers:
                if now >= t[2]:
                    t[2] = now + t[0]
                    self._call(t[1])
            wait = min((t[2] for t in self._timers), default=now + 3600) - time.monotonic()
            try:
                event = self._events.get(timeout=max(0.0, wait))
            except queue.Empty:
                continue
            if event is None:
                return
            fn = self._handlers.get(event.get("action") if event.get("event") == "action" else event.get("event"))
            if fn:
                self._call(fn, event)

    def _read(self):
        for line in sys.stdin:
            try:
                self._events.put(json.loads(line))
            except ValueError:
                pass
        self._events.put(None)

    @staticmethod
    def _call(fn, event=None):
        try:
            takes = len(inspect.signature(fn).parameters)
            fn(event) if takes else fn()
        except Exception:
            traceback.print_exc()        # It ends up in the log, and the pill continues.


# ── the texts ──
_KEY = re.compile(r"^([a-z][A-Za-z0-9]*)\.([A-Za-z0-9_]+(?:\.[A-Za-z0-9_]+)*)$")
_files = {}


def _file(of, lang):
    """Reads languages/<lang>.json. `of` is "bar" for the bar's file and "pill" for the pill's own.

    The pill's path is relative, since the bar starts each pill in its own folder."""
    if (of, lang) not in _files:
        folder = os.environ.get("OSTROBAR_SHIPPED", ".") if of == "bar" else "."
        try:
            with open(os.path.join(folder, "languages", lang + ".json"), encoding="utf-8") as f:
                _files[of, lang] = loads(f.read())
        except (OSError, ValueError):
            _files[of, lang] = {}
    return _files[of, lang]


def _tr(s, lang, values):
    key = _KEY.match(s)
    if not key:
        return s                            # It isn't a key, but a name or a finished text.
    of = "bar" if key.group(1) == "bar" else "pill"
    for code in (lang, "en"):
        found = (_file(of, code).get("text") or {}).get(key.group(2))
        if isinstance(found, dict):
            found = found.get(plural_of(code, values.get("count", 0))) or found.get("other")
        if found:
            break
    else:
        print(f'text: "{s}" isn\'t in languages/en.json', file=sys.stderr)
        return s

    def fill(m):
        v = values.get(m.group(1), m.group(0))
        if isinstance(v, float):
            return str(int(v)) if v.is_integer() else f"{v:.1f}".replace(".", _file("bar", lang).get("decimal") or ".")
        return str(v)
    return re.sub(r"\{(\w+)\}", fill, str(found))


def plural_of(lang, count):
    """Returns which form of a text a number needs in a language, by the rules in Unicode's CLDR.

    The bar has the same rules, so change them in both places."""
    i, lang = int(abs(count)), (lang or "en").split("_")[0].split("-")[0]
    if lang == "ja":
        return "other"
    if lang == "fr":
        return "one" if i <= 1 else "other"
    if count != int(count):
        return "few" if lang == "ro" else "other"
    if lang == "is":
        return "one" if i % 10 == 1 and i % 100 != 11 else "other"
    if lang == "pl":
        return "one" if i == 1 else "few" if 2 <= i % 10 <= 4 and not 12 <= i % 100 <= 14 else "many"
    if lang == "ro":
        return "one" if i == 1 else "few" if i == 0 or 2 <= i % 100 <= 19 else "other"
    return "one" if i == 1 else "other"


# ── the card's items ──
def _spoken(d, spoken):
    """Adds what a screen reader says instead of the text, such as "2,4 millimetres" for "2.4 mm"."""
    if spoken is not None:
        d["spoken"] = str(spoken)
    return d


def text(s, style="", color="", spoken=None):
    """Text that can take several lines. style is "", "soft", "dim" or "bold"."""
    return _spoken({"type": "text", "text": str(s), "style": style, "color": color}, spoken)


def heading(s, spoken=None):
    return _spoken({"type": "heading", "text": str(s)}, spoken)


def row(label, value="", icon="", color="", action=None, spoken=None):
    """A label on the left and its value on the right.

    With an action, it can be pressed with the mouse and the keyboard. That runs the function that is
    registered with pill.on(action)."""
    d = {"type": "row", "label": str(label), "value": str(value), "icon": icon, "color": color}
    if action:
        d["action"] = action
    return _spoken(d, spoken)


def meter(label, value, text=None, color="", spoken=None):
    """A bar that is filled from 0 to 1. The text is on the right. Without one, it is the percentage."""
    d = {"type": "meter", "label": str(label), "value": value, "color": color}
    if text is not None:
        d["text"] = str(text)
    return _spoken(d, spoken)


def buttons(*items):
    return {"type": "buttons", "buttons": list(items)}


def button(label, action=None, icon="", accent=False, spoken=None):
    """A button, to put in buttons(…).

    Pressing it runs the function that is registered with pill.on(action). Without an action, the label
    is used. A button with only an icon has the label "", and needs spoken, so that a screen reader can
    say what it does."""
    return _spoken({"label": str(label), "action": action or str(label), "icon": icon, "accent": accent}, spoken)


def separator():
    return {"type": "separator"}


def toggle(label, on, action, icon="", spoken=None):
    """A switch. on is True or False.

    When the user presses it, the function for its action gets the new state in event["value"]. The
    switch changes at once, and the pill should then show itself again with the new state."""
    return _spoken({"type": "toggle", "label": str(label), "on": bool(on), "action": action, "icon": icon}, spoken)


def slider(label, value, action, min=0, max=100, step=1, text=None, color="", spoken=None):
    """A slider from min to max.

    When the user lets go of it or turns the mouse wheel, the function for its action gets the new
    number in event["value"]. The text is on the right. Without one, it is the value."""
    d = {"type": "slider", "label": str(label), "value": value, "action": action,
         "min": min, "max": max, "step": step, "color": color}
    if text is not None:
        d["text"] = str(text)
    return _spoken(d, spoken)


def listing(*items, rows=8):
    """A list of row(…), which scrolls if there are more than `rows` of them."""
    return {"type": "list", "items": list(items), "rows": rows}
