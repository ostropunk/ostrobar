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
import datetime as dt
import difflib
import json
import os
from pathlib import Path

from needs import DEFAULT_CONFIG, loads, merge, user_config_path
from lang import tr

STATE = Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state") / "ostrobar"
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
        return "{ " + ", ".join(f"{json.dumps(k)}: {inline(x)}" for k, x in v.items()) + " }"
    if isinstance(v, list):
        return "[" + ", ".join(inline(x) for x in v) + "]"
    return json.dumps(v, ensure_ascii=False)


# ───────────────────────── a pill's settings ─────────────────────────
def pill_settings(config, pill):
    """The settings config.json gives the pill (the first place it's on the bar): {} if none, None
    if it isn't on the bar."""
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
    return next((r for r in map(look, [x for x in rows if isinstance(x, dict)]) if r is not None), None)


def set_pill(text, pill, settings):
    """The text with the pill's settings changed wherever it is on the bar ("bar" and "monitors"):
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
    for key in ("bar", "monitors"):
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


ROWS = ("left", "center", "right")


def add_pill(text, pill, row):
    """The text with this pill put at the end of one of the bar's rows ("left", "center", "right"):
    the main bar's ("bar"; with rows per edge, the top's, else the first edge's). Your config without
    rows of its own gets the defaults' first (comments and all). One on its own line in a row written
    a line per entry, else after the last one on its line; a row that isn't there is added."""
    if row not in ROWS:
        raise ValueError(f"row: one of {', '.join(ROWS)}")
    if find_key(text, "bar") is None:               # the bar's rows are the defaults': yours now
        default = DEFAULT_CONFIG.read_text()
        span = find_key(default, "bar")
        text = set_key(text, "bar", default[span[0]:span[1]])
    start = find_key(text, "bar")[0]
    if text[start] != "{":
        raise ValueError('"bar" isn\'t an object of rows')
    rows = {m["key"]: m for m in entries(text, start)}
    if not any(k in rows for k in ROWS):            # rows per edge: { "top": { "left": … }, … }
        edge = rows.get("top") or next((m for m in rows.values() if text[m["value"]] == "{"), None)
        if edge is None:
            raise ValueError('"bar" has no rows')
        start = edge["value"]
        rows = {m["key"]: m for m in entries(text, start)}
    entry = json.dumps(pill)
    if row not in rows:                             # a new row, after the others
        items = entries(text, start)
        if not items:
            return text[:start + 1] + f" {json.dumps(row)}: [{entry}] " + text[skip_value(text, start) - 1:]
        last = items[-1]
        line_start = text.rfind("\n", 0, last["start"]) + 1
        indent = text[line_start:last["start"]]
        sep = ",\n" + indent if not indent.strip() and "\n" in text[start:last["start"]] else ", "
        return text[:last["end"]] + sep + f"{json.dumps(row)}: [{entry}]" + text[last["end"]:]
    arr = rows[row]["value"]
    items = entries(text, arr)
    if not items:
        return text[:arr + 1] + entry + text[skip_value(text, arr) - 1:]
    last = items[-1]
    line_start = text.rfind("\n", 0, last["start"]) + 1
    indent = text[line_start:last["start"]]
    own_lines = not indent.strip() and "\n" in text[arr:items[0]["start"]]
    return text[:last["end"]] + ("," + "\n" + indent if own_lines else ", ") + entry + text[last["end"]:]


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
    now = tr("%1 (now)", config_path()) if config_path().exists() else tr("%1 (not there yet)", config_path())
    return list(difflib.unified_diff(old.splitlines(), new.splitlines(), now, tr("(new)"),
                                     lineterm="", n=1))


def write(old, new, dry, ask, show=print):
    """Shows what changes in your config and saves it when ask("Update your config?") says yes; a copy of
    the old file goes to ~/.local/state/ostrobar/. Returns the text your config has afterwards."""
    if new == old:
        show(tr("Your config: nothing to change."))
        return old
    loads(new)                      # still valid, or stop here
    for line in diff(old, new):
        show("  " + line)
    path = config_path()
    if dry:
        show(tr("(dry run: not saved)"))
        return new
    if not ask(tr("Update your config?") if path.exists() else tr("Make your config (%1)?", path)):
        show(tr("Left as it was."))
        return old
    backup = None
    if path.exists():
        STATE.mkdir(parents=True, exist_ok=True)
        backup = STATE / f"config-{dt.datetime.now():%Y%m%d-%H%M%S}.json"
        backup.write_text(path.read_text())
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "w") as f:      # in place: the bar's file watcher keeps seeing it (and a link stays one)
        f.write(new)
    show(tr("Updated %1; a copy from before is in %2.", path, backup) if backup else tr("Made %1.", path))
    return new
