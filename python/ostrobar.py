"""For pills written in Python, in the simple form: pills/<name>/pill.py, drawn by the bar.

    from ostrobar import Pill, row, bar, buttons, button, toggle, slider, listing

    pill = Pill()

    def update():
        pill.show(text="42%", icon="", card={"title": "Disk", "items": [bar("/", 0.42)]})

    @pill.on("refresh")          # a button's action, or "open" (the card opened) or "click"
    def refresh(event):
        update()

    @pill.on("volume")           # a slider's or a toggle's action: the new value in event["value"]
    def volume(event):
        set_volume(event["value"])

    pill.every(60, update)       # now, then every 60 seconds
    pill.run()

pill.settings are the pill's settings (<Name>Config.json's "settings", with config.json's over
them), pill.lang the bar's language, and pill.t("<name>.free_space", size="2 GB") a text in it, by
key: from the pill's own languages/<lang>.json "text", else its en.json ({size} filled in; a plural
entry takes the form for count=). pill.time(), pill.date(), pill.percent(0.42) and
pill.temperature(21) are written the way the
user has chosen. pill.start(["kitty"]) starts a program that isn't the pill's own.
Print nothing else to stdout: that's the bar's line. To
stderr goes to the bar's log (and, while the pill is stopped by an error, onto its card).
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

__all__ = ["Pill", "text", "heading", "row", "bar", "buttons", "button", "separator", "toggle", "slider", "listing", "plural_of"]


def strip_comments(src):
    """JSON with // comments (the bar's files) → plain JSON; strings are left alone"""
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
    """the bar's JSON: // comments and trailing commas allowed"""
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
        """s in the bar's language: a key of the pill's ("disks.card.title"; count=3, name="sda" fill
        {count}, {name}) from its languages/<lang>.json "text", "bar.…" from the bar's. English for
        what's missing."""
        return _tr(s, self.lang, values)

    def time(self, at=None):
        """a time of day as the user has it, "14:05" or "2:05 PM": now, or of a datetime"""
        at = at or datetime.datetime.now()
        if self._format("dateTime", "clock", "24h") == "24h":
            return f"{at.hour:02}:{at.minute:02}"
        return f"{(at.hour + 11) % 12 + 1}:{at.minute:02} {'AM' if at.hour < 12 else 'PM'}"

    def date(self, day=None):
        """a date as the user has it: today, or a date or datetime"""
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
        """0.42 as the language has it, "42%" or "42 %" (as the bar's own)"""
        return self.t("bar.percent", n=round(share * 100))

    def temperature(self, celsius):
        """degrees Celsius as the user has them: "12°" or "54°" (as in the bar)"""
        fahrenheit = self._format("units", "temperature", "celsius") == "fahrenheit"
        return f"{round(celsius * 9 / 5 + 32 if fahrenheit else celsius)}°"

    def _format(self, of, key, otherwise):
        return (self._formats.get(of) or {}).get(key) or otherwise

    @staticmethod
    def start(command):
        """Starts a program that's to live on by itself (an app, xdg-open): outside the pill's limits,
        and not stopped with it. subprocess is for what belongs to the pill."""
        own = ["systemd-run", "--user", "--scope", "--quiet", "--collect", "--slice=app.slice", "--"]
        quiet = dict(stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, start_new_session=True)
        try:
            return subprocess.Popen(own + list(command), **quiet)
        except FileNotFoundError:
            return subprocess.Popen(list(command), **quiet)

    def show(self, text="", icon="", color="", hidden=False, card=None, name=""):
        """What the bar shows: text and an icon (a Nerd Font glyph, or an icon name of the theme's),
        a colour for the icon (a theme role or hue: "accent", "warning", "green"…), and the card on
        hover: {"title", "width", "items": [text(…), row(…), …]} ("width": a standard card width,
        "XS" 300, "S" 400, "M" 600, "L" 800, "XL" 1000, or px; both grow with the bar's Size).
        Nothing to show hides the pill. name: what the pill is, for screen readers ("Disks"; else the
        card's title, else the folder's name)."""
        state = {"text": str(text), "icon": icon, "color": color, "hidden": hidden}
        if name:
            state["name"] = str(name)
        if card:
            state["card"] = card
        sys.stdout.write(json.dumps(state, ensure_ascii=False) + "\n")
        sys.stdout.flush()

    def on(self, name):
        """A function for an event: a button's action, "open" (the card opened) or "click" (a
        click that doesn't open the card: middle, right, or left on a pill without a card). It
        gets the event: {"event": …, "action": …, "button": …, "value": …}; "value" is a toggle's
        new state (True/False) or a slider's new value."""
        def register(fn):
            self._handlers[name] = fn
            return fn
        return register

    def every(self, seconds, fn):
        """fn() now, then every `seconds`."""
        self._timers.append([seconds, fn, 0.0])

    def run(self):
        """Wait for events and timers, until the bar goes away."""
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
            traceback.print_exc()        # to the log; the pill keeps running


# ── the texts ──
_KEY = re.compile(r"^([a-z][A-Za-z0-9]*)\.([A-Za-z0-9_]+(?:\.[A-Za-z0-9_]+)*)$")
_files = {}


def _file(of, lang):
    """a languages/<lang>.json, of the bar ("bar") or of the pill (the bar starts it in its own folder)"""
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
        return s                            # (a name, or a text already)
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
    """which form a whole number takes in a language (CLDR's rules), as the bar's own"""
    i, lang = int(abs(count)), (lang or "en").split("_")[0].split("-")[0]
    if lang == "ja":
        return "other"
    if lang == "fr":
        return "one" if i <= 1 else "other"
    if lang == "is":
        return "one" if i % 10 == 1 and i % 100 != 11 else "other"
    if lang == "pl":
        return "one" if i == 1 else "few" if 2 <= i % 10 <= 4 and not 12 <= i % 100 <= 14 else "many"
    if lang == "ro":
        return "one" if i == 1 else "few" if i == 0 or 2 <= i % 100 <= 19 else "other"
    return "one" if i == 1 else "other"


# ── the card's items ──
def _spoken(d, spoken):
    """spoken: what a screen reader says for the item instead of what it shows ("2,4 millimetres"
    for "2.4 mm"), when the two differ."""
    if spoken is not None:
        d["spoken"] = str(spoken)
    return d


def text(s, style="", color="", spoken=None):
    """A paragraph. style: "", "soft", "dim" or "bold"."""
    return _spoken({"type": "text", "text": str(s), "style": style, "color": color}, spoken)


def heading(s, spoken=None):
    return _spoken({"type": "heading", "text": str(s)}, spoken)


def row(label, value="", icon="", color="", action=None, spoken=None):
    """A label on the left, its value on the right. With an action it's clickable (and reachable
    with the keyboard): the action comes to the function given with pill.on(action)."""
    d = {"type": "row", "label": str(label), "value": str(value), "icon": icon, "color": color}
    if action:
        d["action"] = action
    return _spoken(d, spoken)


def bar(label, value, text=None, color="", spoken=None):
    """A meter: value from 0 to 1, with text (else the percentage) on the right."""
    d = {"type": "bar", "label": str(label), "value": value, "color": color}
    if text is not None:
        d["text"] = str(text)
    return _spoken(d, spoken)


def buttons(*items):
    return {"type": "buttons", "buttons": list(items)}


def button(label, action=None, icon="", accent=False, spoken=None):
    """A button; its action (the label if none) comes to the function given with pill.on(action).
    An icon alone (label "") needs spoken: what it does, for screen readers."""
    return _spoken({"label": str(label), "action": action or str(label), "icon": icon, "accent": accent}, spoken)


def separator():
    return {"type": "separator"}


def toggle(label, on, action, icon="", spoken=None):
    """A switch: on (True/False) is how it is now. A click sends the action with "value": the new
    state; show it again with that state (until then it shows the new one, as asked)."""
    return _spoken({"type": "toggle", "label": str(label), "on": bool(on), "action": action, "icon": icon}, spoken)


def slider(label, value, action, min=0, max=100, step=1, text=None, color="", spoken=None):
    """A slider from min to max, at value now. When it's let go (or scrolled a step) the action comes
    with "value": where it is. text: shown on the right (else the value)."""
    d = {"type": "slider", "label": str(label), "value": value, "action": action,
         "min": min, "max": max, "step": step, "color": color}
    if text is not None:
        d["text"] = str(text)
    return _spoken(d, spoken)


def listing(*rows, show=8):
    """Rows (row(…), each with an action to be clickable) in a list that scrolls when there are more
    than `show`."""
    return {"type": "list", "items": list(rows), "show": show}
