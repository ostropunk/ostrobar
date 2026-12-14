"""Your config.json changed as text: it has comments, so only the values that change are rewritten
and everything else (comments, order, spacing) stays. Your file holds only what you change; the
bar's defaults (config.default.json) are never written. Used by commands/install.py and the pills'
setup scripts (pills/<name>/scripts/setup.py), which import it as:

    sys.path.insert(0, str(Path(os.environ.get("OSTROBAR_DIR") or <the bar's folder>) / "elements" / "scripts"))
    import configtext

    text = configtext.read()                                              # yours ("" → a new one)
    current = configtext.pill_settings(configtext.merged(text), "phone")  # what the bar uses
    new = configtext.set_pill(text, "phone", {"device": "…"})             # None as a value: unset it
    new = configtext.remove_pills(text, ["calendar"])                     # off the bar, settings and all
    new = configtext.set_member(text, "themeApps", "kitty", False)        # one entry; None takes it out
    configtext.write(text, new, dry, ask)                                 # shows the diff, asks, backs up
"""
import sys
import datetime as dt
import difflib
import json
import os
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from needs import DEFAULT_CONFIG, loads, merge, user_config_path
from language import tr
import paths  # (the bar's folders: elements/scripts/paths.py)

STATE = paths.state()
NEW_FILE = """// Your ostrobar settings: only what you change; everything else comes from the bar's defaults
// (config.default.json in the bar's folder, where every setting is explained). Edit and save: the
// bar follows straight away. docs/reference/config.md.
{
}
"""


def config_path():
    return user_config_path()


def read():
    """Your config's text; a new, empty one when you have none yet."""
    path = config_path()
    return path.read_text() if path.exists() else NEW_FILE


def merged(text):
    """The config the bar uses with this text as yours."""
    return merge(loads(DEFAULT_CONFIG.read_text()), loads(text))


def skip_string(text, i):
    """text[i] is '"': the index after the closing quote."""
    i += 1
    while text[i] != '"':
        i += 2 if text[i] == "\\" else 1
    return i + 1


def skip_space(text, i):
    while i < len(text) and text[i] in " \t\n":
        i += 1
    return i


def skip_value(text, i):
    """The index after the value that starts at i (an object, array, string or scalar)."""
    if text[i] == '"':
        return skip_string(text, i)
    if text[i] in "{[":
        depth = 0
        while True:
            c = text[i]
            if c == '"':
                i = skip_string(text, i)
                continue
            if text.startswith("//", i):
                i = text.index("\n", i)
                continue
            if c in "{[":
                depth += 1
            elif c in "}]":
                depth -= 1
                if depth == 0:
                    return i + 1
            i += 1
    while i < len(text) and text[i] not in ",}\n":
        i += 1
    return i


def find_key(text, key):
    """(start, end) of the value of a top-level key, or None."""
    i, depth = 0, 0
    while i < len(text):
        c = text[i]
        if text.startswith("//", i):
            i = text.index("\n", i)
        elif c == '"':
            end = skip_string(text, i)
            j = skip_space(text, end)
            if depth == 1 and text[j] == ":" and json.loads(text[i:end]) == key:
                j = skip_space(text, j + 1)
                return j, skip_value(text, j)
            i = end
        else:
            if c in "{[":
                depth += 1
            elif c in "}]":
                depth -= 1
            i += 1
    return None


def set_key(text, key, value_text):
    if not text.strip():            # an empty config.json is the defaults (Config.qml): a key goes into a new object
        text = "{\n}\n"
    span = find_key(text, key)
    if span:
        return text[:span[0]] + value_text + text[span[1]:]
    first = text.index("{")         # a key that isn't there: first in the object
    rest = text[first + 1:]
    more = loads(text) != {}        # a comma after it only when more keys follow
    return text[:first + 1] + f"\n    {json.dumps(key)}: {value_text}{',' if more else ''}" + rest


def inline(v):
    """A value on one line, as config.json writes them: { "a": ["b", "c"] }."""
    if isinstance(v, dict):
        return "{ " + ", ".join(f"{json.dumps(k)}: {inline(x)}" for k, x in v.items()) + " }" if v else "{}"
    if isinstance(v, list):
        return "[" + ", ".join(inline(x) for x in v) + "]"
    return json.dumps(v, ensure_ascii=False)


# ───────────────────────── a pill's settings ─────────────────────────
def pill_settings(config, pill):
    """The settings config.json gives the pill (the first place it's on the bar, else its entry in
    "services": a background service): {} if none, None if it's in neither."""
    def look(node):
        if isinstance(node, str):
            return {} if node == pill else None
        if isinstance(node, list):
            return next((r for r in map(look, node) if r is not None), None)
        if isinstance(node, dict):
            for k, v in node.items():
                if k == pill and isinstance(v, dict):
                    return v
                r = look(v) if isinstance(v, (list, dict)) else None
                if r is not None:
                    return r
        return None
    rows = [config.get("bar")] + list((config.get("monitors") or {}).values())
    found = next((r for r in map(look, [x for x in rows if isinstance(x, dict)]) if r is not None), None)
    services = config.get("services")
    return found if found is not None or not isinstance(services, list) else look(services)


def set_pill(text, pill, settings):
    """The text with the pill's settings changed wherever it is on the bar ("bar" and "monitors") or
    kept for its services ("services"):
    "phone" becomes { "phone": { "device": "…" } }, and an entry with settings has them merged in.
    A setting set to None is taken out; a pill left with none is written as its name again."""
    edits = []                                  # (start, end, new text), in order

    def merged(old):
        return {k: v for k, v in {**old, **settings}.items() if v is not None}

    def scan(i, end):
        while i < end:
            if text.startswith("//", i):
                i = text.index("\n", i)
                continue
            if text[i] != '"':
                i += 1
                continue
            s_end = skip_string(text, i)
            j = skip_space(text, s_end)
            name = json.loads(text[i:s_end])
            if text[j] != ":":                  # a pill's name in a row or a box
                if name == pill and merged({}):
                    edits.append((i, s_end, "{ " + text[i:s_end] + ": " + inline(merged({})) + " }"))
                i = s_end
                continue
            v = skip_space(text, j + 1)         # a key: a box's name, a pill with settings, an option
            v_end = skip_value(text, v)
            if name == pill and text[v] == "{":
                values = merged(loads(text[v:v_end]))
                if values:
                    edits.append((v, v_end, inline(values)))
                else:                           # { "phone": {} } → "phone"
                    before = text[:i].rstrip()
                    after = skip_space(text, v_end)
                    if before.endswith("{") and text[after:after + 1] == "}":
                        edits.append((len(before) - 1, after + 1, json.dumps(pill)))
                    else:
                        edits.append((v, v_end, "{}"))
                i = v_end
            elif text[v] in "{[":
                i = v                           # look inside (a box's pills)
            else:
                i = v_end

    if find_key(text, "bar") is None:              # the bar's rows are the defaults': yours now
        default = DEFAULT_CONFIG.read_text()
        span = find_key(default, "bar")
        if span:
            text = set_key(text, "bar", default[span[0]:span[1]])
    for key in ("bar", "monitors", "services"):
        span = find_key(text, key)
        if span:
            scan(*span)
    out, last = [], 0
    for start, end, new in edits:
        out += [text[last:start], new]
        last = end
    return "".join(out) + text[last:]


# ───────────────── taking one thing out, leaving the rest as it is ─────────────────
def skip_gap(text, i):
    """Past spaces, newlines and // comments."""
    while i < len(text):
        i = skip_space(text, i)
        if text.startswith("//", i):
            i = text.index("\n", i)
        else:
            return i
    return i


def entries(text, start):
    """The entries of the array or object that starts at text[start]: [{start, end, comma, key}],
    end after the value, comma the index of the comma after it (or None), key the object key."""
    out, i = [], skip_gap(text, start + 1)
    while text[i] not in "]}":
        key = None
        e_start = i
        if text[start] == "{":
            k_end = skip_string(text, i)
            key = json.loads(text[i:k_end])
            i = skip_gap(text, skip_space(text, k_end) + 1)      # past the colon
        end = skip_value(text, i)
        j = skip_gap(text, end)
        comma = j if text[j] == "," else None
        out.append({"start": e_start, "value": i, "end": end, "comma": comma, "key": key})
        i = skip_gap(text, j + 1) if comma is not None else j
    return out


def cut(text, items, n):
    """The edit that takes items[n] out with the comma after it (one with another after it): its
    whole lines when it stands alone on them (and the comment lines right above it, which are about
    it), else just it, the comma and the space after."""
    it = items[n]
    after = it["comma"] + 1
    line_start = text.rfind("\n", 0, it["start"]) + 1
    rest = text.index("\n", after) if "\n" in text[after:] else len(text)
    if text[line_start:it["start"]].strip() == "" and text[after:rest].strip() == "":
        while line_start > 0:
            prev = text.rfind("\n", 0, line_start - 1) + 1
            if not text[prev:line_start].strip().startswith("//"):
                break
            line_start = prev
        return [(line_start, rest + 1, "")]
    if text[after:rest].strip() == "":         # the last on its line: the space before it goes
        start = it["start"]
        while text[start - 1] in " \t":
            start -= 1
        return [(start, after, "")]
    while after < len(text) and text[after] in " \t":
        after += 1
    return [(it["start"], after, "")]


def cut_many(text, items, gone):
    """The edits that take these items out (indexes; not all of them): each with its own comma, and
    the ones at the end from the comma of the last one left on."""
    gone = sorted(gone)
    kept = [n for n in range(len(items)) if n not in gone]
    tail = [n for n in gone if n > kept[-1]]
    edits = [e for n in gone if n not in tail for e in cut(text, items, n)]
    if tail:
        last = items[-1]
        end = last["comma"] + 1 if last["comma"] is not None else last["end"]
        rest = text.index("\n", end) if "\n" in text[end:] else len(text)
        if text[end:rest].strip() == "":        # on lines of their own: up to the end of the line
            end = rest
        edits.append((items[kept[-1]]["comma"], end, ""))
    return edits


def apply_edits(text, edits):
    out, last = [], 0
    for start, end, new in sorted(edits):
        if start < last:                        # inside one already cut
            continue
        out += [text[last:start], new]
        last = end
    return "".join(out) + text[last:]


def remove_pills(text, pills):
    """The text with these pills taken off the bar ("bar" and "monitors"), settings and all: only
    their entries go (a box left empty goes too, a row left empty is []), everything else stays as
    it is, comments too."""
    pills = set(pills)

    def row(start):
        """(the edits for one row or box, an array; whether nothing would be left in it)."""
        items = entries(text, start)
        edits, gone = [], []
        for n, it in enumerate(items):
            v = text[it["value"]]
            if v == '"':
                if json.loads(text[it["value"]:it["end"]]) in pills:
                    gone.append(n)
                continue
            if v != "{":
                continue
            inner, whole = [], False
            for m in entries(text, it["value"]):
                if text[m["value"]] == "[":                     # a box: its pills
                    sub, empty = row(m["value"])
                    whole |= empty
                    inner += sub
                elif m["key"] in pills:                         # a pill with its settings
                    whole = True
            if whole:
                gone.append(n)
            else:
                edits += inner
        if items and len(gone) == len(items):
            return [], True
        return edits + cut_many(text, items, gone), False

    def rows(start):                            # { "left": [...], … }
        edits = []
        for m in entries(text, start):
            if text[m["value"]] == "[":
                sub, empty = row(m["value"])
                edits += [(m["value"] + 1, skip_value(text, m["value"]) - 1, "")] if empty else sub
        return edits

    edits = []
    for key in ("bar", "monitors"):
        span = find_key(text, key)
        if not span or text[span[0]] != "{":
            continue
        if key == "bar":
            edits += rows(span[0])
        else:
            for m in entries(text, span[0]):
                if text[m["value"]] == "{":
                    edits += rows(m["value"])
    return apply_edits(text, edits)


ROWS = ("left", "center", "right")              # a top or bottom bar's rows
SIDE_ROWS = ("top", "middle", "bottom")         # a side bar's
BARS = ("main", "top", "bottom", "side-left", "side-right")


def value_at(text, path):
    """Where the value at this path of keys starts (top-level key first), or None."""
    span = find_key(text, path[0])
    if span is None:
        return None
    start = span[0]
    for key in path[1:]:
        if text[start] != "{":
            return None
        m = next((m for m in entries(text, start) if m["key"] == key), None)
        if m is None:
            return None
        start = m["value"]
    return start


def add_member(text, start, key, value_text):
    """The text with "key": value added last to the object at text[start]: on a line of its own when
    the object's entries are, else after the last on its line."""
    items = entries(text, start)
    entry = f"{json.dumps(key)}: {value_text}"
    if not items:
        end = skip_value(text, start)
        return text[:start] + "{ " + entry + " }" + text[end:]
    last = items[-1]
    line_start = text.rfind("\n", 0, last["start"]) + 1
    indent = text[line_start:last["start"]]
    own_line = not indent.strip() and "\n" in text[start:last["start"]]
    return text[:last["end"]] + (",\n" + indent if own_line else ", ") + entry + text[last["end"]:]


def ensure_object(text, path):
    """The text with an object at this path (top-level key first), made where it isn't there yet."""
    if find_key(text, path[0]) is None:
        text = set_key(text, path[0], "{}")
    for n in range(1, len(path)):
        start = value_at(text, path[:n])
        if text[start] != "{":
            raise ValueError(tr("bar.isn_t_an_object", name=".".join(path[:n])))
        if value_at(text, path[:n + 1]) is None:
            text = add_member(text, start, path[n], "{}")
    return text


def add_to_list(text, start, entry):
    """The text with entry (JSON text) added last to the list at text[start]."""
    items = entries(text, start)
    if not items:
        return text[:start + 1] + entry + text[skip_value(text, start) - 1:]
    last = items[-1]
    line_start = text.rfind("\n", 0, last["start"]) + 1
    indent = text[line_start:last["start"]]
    own_lines = not indent.strip() and "\n" in text[start:items[0]["start"]]
    return text[:last["end"]] + ("," + "\n" + indent if own_lines else ", ") + entry + text[last["end"]:]


def reindent(value_text, was, now):
    """A value's text copied from a key indented `was` to one indented `now`: its lines after the
    first shifted by the difference."""
    lines = value_text.split("\n")
    shift = now - was
    return "\n".join([lines[0]] + [(" " * shift + l) if shift >= 0 else l[min(-shift, len(l) - len(l.lstrip())):] for l in lines[1:]])


def add_pill(text, pill, row, bar="main", monitor=None, mode=None):
    """The text with this pill put at the end of a row of one of your bars:
    bar      "main" (the rows given straight: barEdge's; with only rows per edge, the top's), "top" or
             "bottom" (an edge's own rows), "side-left" or "side-right" (a side bar)
    row      "left", "center", "right"; on a side bar "top", "middle", "bottom"
    monitor  that monitor's own rows ("monitors"; it must have some: they replace "bar" there)
    mode     that mode's bar ("modes"; its rows are made if it had none)
    Your config gets the defaults' rows first where it has none of its own (the bar's, or the
    mode's: comments and all for the bar). Raises ValueError for a place that can't take it."""
    if bar not in BARS:
        raise ValueError(tr("bar.the_bar_one_of", choices=", ".join(BARS)))
    side = bar.startswith("side-")
    if row not in (SIDE_ROWS if side else ROWS):
        raise ValueError(tr("bar.the_row_on_a_side_bar", choices=", ".join(SIDE_ROWS)) if side else tr("bar.the_row_one_of", choices=", ".join(ROWS)))
    if monitor and mode:
        raise ValueError(tr("bar.a_monitor_or_a_mode_not"))
    config = merged(text)
    default = DEFAULT_CONFIG.read_text()
    if mode:
        modes = config.get("modes") or {}
        if not isinstance(modes.get(mode), dict):
            raise ValueError(tr("bar.there_s_no_mode_modes", mode=mode, modes=", ".join(modes) or "-"))
        if modes[mode].get("bar") is False:
            raise ValueError(tr("bar.the_mode_has_no_bar_bar", mode=mode))
        if value_at(text, ["modes", mode]) is None:          # the defaults' mode: yours now, then more
            at = value_at(default, ["modes", mode])
            mode_text = default[at:skip_value(default, at)]
            own_at = value_at(text, ["modes"])
            items = entries(text, own_at) if own_at is not None and text[own_at] == "{" else []
            indent = (len(text[text.rfind("\n", 0, items[-1]["start"]) + 1:items[-1]["start"]])
                      if items else 8)                 # where its key goes: its lines follow it
            mode_text = reindent(mode_text, len(default[default.rfind("\n", 0, at) + 1:at]) - len(default[default.rfind("\n", 0, at) + 1:at].lstrip()), indent)
            if own_at is None:
                text = set_key(text, "modes", "{\n" + " " * indent + json.dumps(mode) + ": " + mode_text + "\n" + " " * max(indent - 4, 0) + "}")
            else:
                text = add_member(text, own_at, mode, mode_text)
        root = ["modes", mode, "bar"]
    elif monitor:
        own = (config.get("monitors") or {}).get(monitor)
        if not isinstance(own, dict) or not any(k in own for k in ROWS + ("top", "bottom", "side")):
            raise ValueError(tr("bar.the_monitor_has_no_rows_of", monitor=monitor))
        root = ["monitors", monitor]
    else:
        if find_key(text, "bar") is None:                   # the bar's rows are the defaults': yours now
            span = find_key(default, "bar")
            text = set_key(text, "bar", default[span[0]:span[1]])
        root = ["bar"]
    text = ensure_object(text, root)
    start = value_at(text, root)
    if side:
        path = root + ["side", bar[5:]]
    elif bar in ("top", "bottom"):
        path = root + [bar]
    else:
        keys = {m["key"] for m in entries(text, start)}
        edges = [k for k in ("top", "bottom") if k in keys and text[value_at(text, root + [k])] == "{"]
        path = root + [edges[0]] if edges and not any(k in keys for k in ROWS) else root
    text = ensure_object(text, path)
    at = value_at(text, path + [row])
    if at is None:
        return add_member(text, value_at(text, path), row, f"[{json.dumps(pill)}]")
    if text[at] != "[":
        raise ValueError(tr("bar.isn_t_a_list", name=".".join(path + [row])))
    return add_to_list(text, at, json.dumps(pill))


def places(config):
    """Every bar a pill can go on, for a choice: [{"bar", "monitor", "mode", "rows"}]: the main rows,
    the edges and side bars the config has, monitors with rows of their own, modes with a bar."""
    out = []

    def bars_of(node, **where):
        node = node if isinstance(node, dict) else {}
        found = []
        if any(k in node for k in ROWS) or not any(k in node for k in ("top", "bottom", "side")):
            found.append({"bar": "main", **where, "rows": list(ROWS)})
        for e in ("top", "bottom"):
            if isinstance(node.get(e), dict):
                found.append({"bar": e, **where, "rows": list(ROWS)})
        for s in ("left", "right"):
            if isinstance((node.get("side") or {}).get(s), dict):
                found.append({"bar": "side-" + s, **where, "rows": list(SIDE_ROWS)})
        return found

    out += bars_of(config.get("bar"), monitor=None, mode=None)
    for name, own in (config.get("monitors") or {}).items():
        if isinstance(own, dict) and any(k in own for k in ROWS + ("top", "bottom", "side")):
            out += bars_of(own, monitor=name, mode=None)
    for name, m in (config.get("modes") or {}).items():
        if isinstance(m, dict) and m.get("bar") is not False:
            out += bars_of(m.get("bar"), monitor=None, mode=name)
    return out


def without_key(text, key):
    """The text without a top-level key (its own lines and the comments right above it, when it
    stands on lines of its own)."""
    root = skip_gap(text, 0)
    items = entries(text, root)
    n = next((n for n, it in enumerate(items) if it["key"] == key), None)
    if n is None:
        return text
    if len(items) == 1:
        return text[:root] + "{\n}" + text[skip_value(text, root):]
    return apply_edits(text, cut_many(text, items, [n]))


def set_member(text, key, name, value):
    """The text with one entry of a top-level object changed or added ("themeApps": "brave": true);
    value None takes it out, and the object too once it's empty (the file holds only what's
    changed). Only that entry changes."""
    span = find_key(text, key)
    if span is None:
        return text if value is None else set_key(text, key, "{ " + json.dumps(name) + ": " + json.dumps(value) + " }")
    items = entries(text, span[0])
    for n, it in enumerate(items):
        if it["key"] == name:
            if value is None:
                if len(items) == 1:
                    return without_key(text, key)
                return apply_edits(text, cut_many(text, items, [n]))
            return text[:it["value"]] + json.dumps(value) + text[it["end"]:]
    if value is None:
        return text
    entry = json.dumps(name) + ": " + json.dumps(value)
    if not items:
        return text[:span[0] + 1] + " " + entry + " " + text[span[0] + 1:].lstrip()
    last = len(text[:items[-1]["end"]].rstrip())     # after the last value, not its trailing space
    return text[:last] + ", " + entry + text[last:]


# ───────────────────────── writing ─────────────────────────
def diff(old, new):
    now = tr("bar.now", config_path=config_path()) if config_path().exists() else tr("bar.not_there_yet", config_path=config_path())
    return list(difflib.unified_diff(old.splitlines(), new.splitlines(), now, tr("bar.new"),
                                     lineterm="", n=1))



KEEP_BACKUPS = 10


def trim_backups(folder=None):
    """The copies of config.json from before a change (config-<time>.json): the newest KEEP_BACKUPS
    kept, the older ones deleted (they hold your places, if they were in it then)."""
    folder = folder or STATE
    olds = sorted(folder.glob("config-[0-9]*-[0-9]*.json"), key=lambda p: p.name, reverse=True)
    for p in olds[KEEP_BACKUPS:]:
        try:
            p.unlink()
        except OSError:
            pass

def write(old, new, dry, ask, show=print):
    """Shows what changes in your config and saves it when ask("Update your config?") says yes; a copy of
    the old file goes to ~/.local/state/ostrobar/. Returns the text your config has afterwards."""
    if new == old:
        show(tr("bar.your_config_nothing_to_change"))
        return old
    loads(new)                      # still valid, or stop here
    for line in diff(old, new):
        show("  " + line)
    path = config_path()
    if dry:
        show(tr("bar.dry_run_not_saved"))
        return new
    if not ask(tr("bar.update_your_config") if path.exists() else tr("bar.make_your_config", path=path)):
        show(tr("bar.left_as_it_was"))
        return old
    backup = None
    if path.exists():
        STATE.mkdir(parents=True, exist_ok=True)
        backup = STATE / f"config-{dt.datetime.now():%Y%m%d-%H%M%S}.json"
        backup.write_text(path.read_text())
        trim_backups()
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "w") as f:      # in place: the bar's file watcher keeps seeing it (and a link stays one)
        f.write(new)
    show(tr("bar.updated_a_copy_from_before_is", path=path, backup=backup) if backup else tr("bar.made", path=path))
    return new
