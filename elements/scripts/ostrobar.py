"""For pills written in Python: pills/<name>/pill.py, drawn by the bar (elements/PythonPill.qml).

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
them), pill.lang the bar's language, and pill.t("Free space") a text in it: from the pill's own
languages/<lang>.json, else the bar's (the same "strings" as the bar's files; %1, %2 … filled in
from the arguments; what neither has stays as written). Print nothing else to stdout: that's the bar's line. To
stderr goes to the bar's log (and, while the pill is stopped by an error, onto its card).
"""
import inspect
import json
import os
import queue
import re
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


def _strings_in(path):
    """A language file's "strings" (JSON with // comments), or {}."""
    try:
        src = open(path, encoding="utf-8").read()
    except OSError:
        return {}
    try:
        return loads(src).get("strings", {})
    except ValueError as e:
        print(f"{path}: {e}", file=sys.stderr)
        return {}


class Pill:
    def __init__(self):
        self.settings = json.loads(os.environ.get("OSTROBAR_SETTINGS") or "{}")
        self.lang = os.environ.get("OSTROBAR_LANG", "en")
        self._strings = None
        self._handlers = {}
        self._timers = []                # [seconds, function, next time]
        self._events = queue.Queue()

    def t(self, s, *args):
        """s in the bar's language (the pill's own languages/<lang>.json first, then the bar's)."""
        if self._strings is None:
            self._strings = {}
            here = os.path.dirname(os.path.abspath(sys.argv[0]))
            bar = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "languages")
            for folder in (bar, os.path.join(here, "languages")):       # the pill's own win
                self._strings.update(_strings_in(os.path.join(folder, self.lang + ".json")))
        r = self._strings.get(s) or s
        if isinstance(r, dict):                 # a text with plural forms: see n()
            r = r.get("other") or s
        for i, a in enumerate(args, 1):
            r = r.replace(f"%{i}", str(a))
        return r

    def _decimal(self):
        """The language's decimal mark (its file's "decimal": "," for 2,4), "." without one."""
        try:
            path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "languages", self.lang + ".json")
            src = re.sub(r"//[^\n\"]*\n", "\n", open(path, encoding="utf-8").read())
            m = re.search(r'"decimal"\s*:\s*"([^"]*)"', src)
            return m.group(1) if m else "."
        except OSError:
            return "."

    def n(self, forms, count, *args):
        """A text with a number, in the form the bar's language uses for it, as the bar's L.n:
        pill.n({"one": "%1 disk", "other": "%1 disks"}, 3). %1 is the number (with decimals as the
        language writes them), %2 … the rest. A language file translates it under its "other" text
        as an object of forms ({"one": …, "few": …, "many": …, "other": …}: languages/README.md)."""
        self.t("")                              # (the strings, read once)
        e = self._strings.get(forms["other"])
        form = plural_of(self.lang, count)
        if isinstance(e, dict):
            r = e.get(form) or e.get("other") or forms["other"]
        else:
            r = e or forms.get(form) or forms["other"]
        shown = str(int(count)) if float(count).is_integer() else f"{count:.1f}".replace(".", self._decimal())
        for i, a in enumerate((shown,) + args, 1):
            r = r.replace(f"%{i}", str(a))
        return r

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


# ── the card's items ──
# which form a number takes in a language: the same rules as the bar's (elements/L.qml pluralOf;
# tests/plural_test.py keeps the two the same)
def plural_of(lang, count):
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
