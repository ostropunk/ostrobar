#!/usr/bin/env python3
"""keys.py: your keys file (~/.config/ostrobar/keys.json), made, kept up to date and checked. The bar
runs it (sync) at start, whenever the file changes, a pill comes or goes and Hyprland reloads;
`ostrobar keys …` is this too.

    python3 keys.py sync [--json]       no file yet: made from the preset (keys/vim.json with config.json's
                                        "keyboardVim", else keys/arrows.json); one there: the actions it
                                        lacks added (new ones, after an update), nothing else touched
    python3 keys.py check [--json]      what's wrong in it: a key in two actions of one part, a key name
                                        or an action the bar doesn't know, a Hyprland bind taking the key
                                        first (it gets the key before the bar does). Exit 1 if anything is
    python3 keys.py vim on|off          vim's h / j / k / l as the arrows, added or taken out
    python3 keys.py hyprland            the bar's binds file for Hyprland (keys.json "hyprland"), its path
    python3 keys.py set PART ACTION KEYS  an action's keys (KEYS: a JSON list, ["Super+b"]), written into
                                        the file (⚙ → Keyboard shortcuts); exit 2 if the bar doesn't know it
    python3 keys.py path                where the file is

The part "hyprland" holds the bar's Hyprland binds (Super+B …): keys/hyprland.json's and those of the
pills on the bar (<Name>Config.json "hyprland"); a bind of the bar's already in hyprland.lua gives its
key when the action is added. sync writes them into the bar's own file (binds_path()), which
hyprland.lua loads with one line; a key hyprland.lua binds itself is left out of it (never twice).

--json: the problems as JSON, [{ "text": a bar.problem.* key, "vars": {…}, "line": n }], for the bar
(Config.problems). The file is changed as text (configtext.py): your comments and order stay."""
import json
import os
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import configtext  # noqa: E402
import keybinds  # noqa: E402
from language import tr  # noqa: E402
from needs import layouts, loads, names_in, pill_config, pill_names  # noqa: E402

PRESETS = HERE.parents[1] / "keys"
MODS = ["Super", "Ctrl", "Alt", "Shift"]
NAMED = {"Left", "Right", "Up", "Down", "Tab", "Return", "Enter", "Space", "Escape", "Backspace", "Delete",
         "Home", "End", "PageUp", "PageDown", "Insert", "Print"} | {f"F{n}" for n in range(1, 25)}
# a key's name in Hyprland's (xkb's) spelling, where it isn't the same
XKB = {"Space": "space", "Enter": "KP_Enter", "PageUp": "Prior", "PageDown": "Next"}
STATE = Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state") / "ostrobar"
BAR = HERE.parents[1]
VIM = {"bar.left": "h", "bar.down": "j", "bar.up": "k", "bar.right": "l"}
HYPR_MODS = [(64, "Super"), (4, "Ctrl"), (8, "Alt"), (1, "Shift")]


def path():
    return Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "ostrobar" / "keys.json"


def preset_name():
    try:
        conf = configtext.merged(configtext.read())
    except Exception:
        conf = {}
    return "vim" if conf.get("keyboardVim") is True else "arrows"


def preset(name):
    return (PRESETS / f"{name}.json").read_text()


def pill_keys():
    """Each pill's own keys, from its <Name>Config.json "keys": { pill: { action: [keys] } }."""
    out = {}
    for name in pill_names():
        k = pill_config(name).get("keys")
        if isinstance(k, dict) and k:
            out[name] = k
    return out


def modes(config=None):
    """The modes in config.json ("modes": { "game": … })."""
    if config is None:
        try:
            config = configtext.merged(configtext.read())
        except Exception:
            return []
    m = config.get("modes")
    return [n for n in m if isinstance(n, str)] if isinstance(m, dict) else []


def hypr_defs(pills=None, mode_names=None):
    """The bar's Hyprland binds: { action: { keys, call, fallback, locked, repeating } }, the bar's own,
    those of the pills (pills: their names; None: every pill) and one for each mode of config.json
    (mode_names; None: those there now: "mode.game" → mode toggle game, no key to start with).
    fallback: what runs when the bar doesn't answer, a script of the pill's and its arguments
    ("scripts/capture.sh shot area"), made a path from the bar's folder here."""
    out = dict(loads((PRESETS / "hyprland.json").read_text()))
    for name in modes() if mode_names is None else mode_names:
        out[f"mode.{name}"] = {"keys": [], "call": f"mode toggle {name}"}
    for name in pill_names():
        d = pill_config(name).get("hyprland")
        if isinstance(d, dict) and (pills is None or name in pills):
            for action, v in d.items():
                if isinstance(v, dict) and v.get("fallback"):
                    v = {**v, "fallback": f"pills/{name}/{v['fallback']}"}
                out[action] = v
    return out


def known():
    """Every part and its actions: the bar's (the presets'), each pill's, the Hyprland binds."""
    return {"bar": loads(preset("arrows"))["bar"], **pill_keys(), "hyprland": hypr_defs()}


def on_bar(config=None):
    """The pills on the bar now (a card of their own: "bar", "monitors", the modes' bars)."""
    if config is None:
        try:
            config = configtext.merged(configtext.read())
        except Exception:
            return set()
    return names_in(layouts(config), set(pill_names()))


def parse_key(k):
    """'Shift+Tab' → (frozenset of modifiers, 'Tab'), or None when the bar can't read it."""
    if not isinstance(k, str) or not k:
        return None
    parts = k.split("+") if k != "+" else ["+"]
    if parts[-1] == "" and len(parts) > 1:       # "Ctrl++"
        parts = parts[:-2] + ["+"]
    *mods, key = parts
    if any(m not in MODS for m in mods) or len(set(mods)) != len(mods):
        return None
    if key in NAMED or re.fullmatch(r"XF86\w+", key) or (len(key) == 1 and key.isprintable() and not key.isspace() and not key.isupper()):
        return frozenset(mods), key
    return None


def canon(mods, key):
    """One spelling for comparing: modifiers in order, the key lower-case."""
    return "+".join([m for m in MODS if m in mods] + [key.lower()])


def hyprland_binds():
    """The global binds Hyprland has now (not a submap's), as canon() strings → their keys as said."""
    out = {}
    for b in keybinds.from_hyprland():
        if b.get("submap"):
            continue
        mods = {n for bit, n in HYPR_MODS if int(b.get("modmask", 0)) & bit}
        key = str(b.get("key", ""))
        if not key:
            continue
        name = {"kp_enter": "Enter"}.get(key.lower(), key)
        out[canon(mods, name if len(name) > 1 else name.lower())] = "+".join(keybinds.combo(int(b.get("modmask", 0)), key))
    return out


def binds_path():
    """The bar's binds file, which hyprland.lua loads (one line: pcall(dofile, …))."""
    return STATE / "keys" / "hyprland.lua"


def hypr_conf():
    return Path(keybinds.lua_file())


def loaded(conf_text=None):
    """hyprland.lua loads the bar's binds file."""
    if conf_text is None:
        try:
            conf_text = hypr_conf().read_text(errors="replace")
        except OSError:
            return False
    return any("ostrobar/keys/hyprland.lua" in ln and not ln.lstrip().startswith("--") for ln in conf_text.splitlines())


def from_lua_key(b):
    """A bind of hyprland.lua (keybinds.from_lua's) as keys.json writes it: 'Super+Ctrl+m'."""
    k = b["key"]
    name = next((n for n in NAMED if n.lower() == k.lower()), None) or {v.lower(): n for n, v in XKB.items()}.get(k.lower())
    if not name:
        name = k.lower() if len(k) == 1 else k
    return "+".join([n for bit, n in HYPR_MODS if b["mods"] & bit] + [name])


def call_of(does):
    """The bar's command a bind runs ("bar nav" of "qs -p … ipc call bar nav"), or None."""
    m = re.search(r"\bqs\b.*\bipc call\s+(.+?)\s*$", does or "")
    return " ".join(m.group(1).split()) if m else None


def lua_binds():
    """hyprland.lua's binds: canon → { key (keys.json's spelling), line, does, call (the bar's, or None),
    bar (through a helper of yours that calls the bar) }."""
    out = {}
    for b in keybinds.from_lua().values():
        if "mods" not in b:
            continue
        k = from_lua_key(b)
        p = parse_key(k)
        if p:
            out[canon(*p)] = {"key": k, "line": b["line"], "does": b["does"], "call": b.get("call") or call_of(b["does"]), "bar": b["bar"]}
    return out


def hypr_key(k):
    """keys.json's 'Super+b' → Hyprland's 'SUPER + B'."""
    mods, key = parse_key(k)
    key = XKB.get(key, key.upper() if len(key) == 1 else key)
    return " + ".join([m.upper() for m in MODS if m in mods] + [key])


def binds_text(data, defs, theirs):
    """The bar's binds file: one hl.bind for each key of keys.json "hyprland", but a key hyprland.lua
    binds itself (theirs: lua_binds())."""
    usual = Path.home() / ".config/quickshell/ostrobar"     # (the installer's link to a clone elsewhere: the bar runs as that)
    bar = usual if usual.exists() and usual.resolve() == BAR else BAR
    target = "~/" + str(bar.relative_to(Path.home())) if bar.is_relative_to(Path.home()) else str(bar)
    out = ["-- The bar's Hyprland binds, written by ostrobar from ~/.config/ostrobar/keys.json \"hyprland\":",
           "-- change them there (ostrobar keys), not here. hyprland.lua loads this file; a key it binds",
           "-- itself is left out (Hyprland would run both). A fallback: what runs when the bar doesn't answer.",
           f'local dir = "{target}"',
           'local bar = "qs -p " .. dir .. " ipc call "']
    for action, keys in (data.get("hyprland") or {}).items():
        d = defs.get(action)
        if not isinstance(d, dict) or not isinstance(keys, list):
            continue
        flags = ", ".join(f"{f} = true" for f in ("locked", "repeating") if d.get(f))
        for k in keys:
            p = parse_key(k)
            if p is None or canon(*p) in theirs:
                continue
            cmd = f'bar .. {json.dumps(d["call"])}'
            if d.get("fallback"):
                cmd += f' .. " || sh " .. dir .. {json.dumps("/" + d["fallback"])}'
            out.append(f'hl.bind("{hypr_key(k)}", hl.dsp.exec_cmd({cmd})'
                       + (f", {{ {flags} }}" if flags else "") + f")   -- {action}")
    return "\n".join(out) + "\n"


def write_binds(text):
    """The binds file from the keys file's text; Hyprland reloaded when it changed and is loaded."""
    try:
        data = loads(text)
    except Exception:
        return False
    new = binds_text(data, hypr_defs(), lua_binds())
    f = binds_path()
    if f.exists() and f.read_text() == new:
        return False
    f.parent.mkdir(parents=True, exist_ok=True)
    f.write_text(new)
    if loaded() and os.environ.get("HYPRLAND_INSTANCE_SIGNATURE"):
        import subprocess
        try:
            subprocess.run(["hyprctl", "reload"], capture_output=True, timeout=5)
        except Exception:
            pass
    return True


def line_of(text, needle, start=0):
    i = text.find(needle, start)
    return text.count("\n", 0, i) + 1 if i >= 0 else 0


# where a free key is looked for, after the action's own defaults: a Hyprland bind takes Super+ a letter;
# a card a letter (then Shift+); the bar's navigation a function key (a letter there would stop typing
# into a card's search field)
LETTERS = "abcdefghijklmnopqrstuvwxyz"
FREE = {"hyprland": [f"Super+{c}" for c in LETTERS] + [f"Super+Shift+{c}" for c in LETTERS],
        "bar": [f"F{n}" for n in range(1, 13)] + [f"Shift+F{n}" for n in range(1, 13)]}
FREE_CARD = list(LETTERS) + [f"Shift+{c}" for c in LETTERS]


def free_key(part, taken, defaults):
    """A key for the action that nothing else holds (taken: canon spellings): its own defaults first,
    then the part's list; None when there's none."""
    for k in list(defaults) + FREE.get(part, FREE_CARD):
        p = parse_key(k)
        if p and canon(*p) not in taken:
            return k
    return None


def problems(text, binds=None, theirs=None, is_loaded=None):
    """What's wrong in the file's text: [{text, vars, line}]. binds: Hyprland's (hyprland_binds());
    theirs: hyprland.lua's (lua_binds()); is_loaded: hyprland.lua loads the bar's binds file."""
    try:
        data = loads(text) if text.strip() else {}
    except Exception as e:
        m = re.search(r"line (\d+)", str(e))
        return [{"text": "bar.problem.keys_unreadable", "vars": {}, "line": int(m.group(1)) if m else 0}]
    known_ = known()
    out = []
    binds = hyprland_binds() if binds is None else binds
    theirs = lua_binds() if theirs is None else theirs
    hypr_on = hypr_conf().exists() if is_loaded is None else True
    is_loaded = (loaded() if hypr_on else True) if is_loaded is None else is_loaded
    # the bar's keys: in a card they're the navigation's first (a card key that's one of them never gets there)
    nav = {}
    for action, ks in (data.get("bar") if isinstance(data.get("bar"), dict) else known_["bar"]).items():
        for k in ks if isinstance(ks, list) else [ks]:
            p = parse_key(k)
            if p:
                nav.setdefault(canon(*p), action)
    for part, actions in data.items():
        if part not in known_ or not isinstance(actions, dict):
            out.append({"text": "bar.problem.keys_unknown_part", "vars": {"part": part}, "line": line_of(text, json.dumps(part))})
            continue
        at = text.find(json.dumps(part))
        seen = {}
        for action, keys in actions.items():
            line = line_of(text, json.dumps(action), at)
            if action not in known_[part]:
                out.append({"text": "bar.problem.keys_unknown_action", "vars": {"action": action}, "line": line})
                continue
            for k in keys if isinstance(keys, list) else [keys]:
                p = parse_key(k)
                if p is None:
                    out.append({"text": "bar.problem.keys_bad_key", "vars": {"key": str(k), "action": action}, "line": line})
                    continue
                c = canon(*p)
                if c in seen and seen[c] != action:
                    out.append({"text": "bar.problem.keys_twice", "vars": {"key": k, "action": action, "other": seen[c]}, "line": line})
                seen.setdefault(c, action)
                if part == "hyprland":
                    t = theirs.get(c) if is_loaded else None    # (not loaded: said once, below)
                    if t and t["call"] == known_["hyprland"][action].get("call"):
                        out.append({"text": "bar.problem.keys_in_hyprland", "vars": {"key": k, "action": action, "line": t["line"]}, "line": line})
                    elif t and not t["bar"]:
                        out.append({"text": "bar.problem.keys_taken", "vars": {"key": k, "action": action, "line": t["line"], "does": t["does"]}, "line": line})
                    continue                    # (Hyprland's own list has the bar's binds too)
                if part != "bar" and c in nav:
                    out.append({"text": "bar.problem.keys_hidden", "vars": {"key": k, "action": action, "other": nav[c]}, "line": line})
                if c in binds:
                    out.append({"text": "bar.problem.keys_hyprland", "vars": {"key": k, "action": action, "bind": binds[c]}, "line": line})
    # a key that clashes: a free one suggested for its action (once each)
    clashing = ("bar.problem.keys_twice", "bar.problem.keys_hidden", "bar.problem.keys_hyprland", "bar.problem.keys_taken")
    told = set()
    for pr in [pr for pr in out if pr["text"] in clashing]:
        action = pr["vars"]["action"]
        part = next((p for p, acts in data.items() if isinstance(acts, dict) and action in acts and p in known_), None)
        if part is None or (part, action) in told:
            continue
        told.add((part, action))
        taken = set(binds) | {c for c, t in theirs.items() if not t.get("bar")}
        for a, ks in data[part].items():
            for k in ks if isinstance(ks, list) else [ks]:
                q = parse_key(k) if isinstance(k, str) else None
                if q:
                    taken.add(canon(*q))
        if part not in ("bar", "hyprland"):
            taken |= set(nav)
        d = known_[part][action]
        free = free_key(part, taken, d["keys"] if isinstance(d, dict) else d)
        if free:
            out.append({"text": "bar.problem.keys_free", "vars": {"key": free, "action": action}, "line": pr["line"]})
    if any((data.get("hyprland") or {}).values()) and hypr_on and not is_loaded:
        out.append({"text": "bar.problem.keys_not_loaded", "vars": {}, "line": line_of(text, '"hyprland"')})
    return out


def appended(text, part, actions, heading=None):
    """The text with a part added last, under a line saying whose it is (a pill's card, else heading)."""
    body = ",\n".join(f"        {json.dumps(a)}: {json.dumps(k)}" for a, k in actions.items())
    head = "\n".join(f"    // {h}" for h in (heading or [f"── {part}'s card ──"]))
    block = f"{head}\n    {json.dumps(part)}: {{\n{body}\n    }}"
    root = configtext.skip_gap(text, 0)
    items = configtext.entries(text, root)
    if not items:
        return text[:root + 1] + "\n" + block + "\n" + text[root + 1:].lstrip("\n")
    last = len(text[:items[-1]["end"]].rstrip())
    return text[:last] + ",\n" + block + text[last:]


def added(text, part, action, keys):
    """The text with an action added to its part: on a line of its own, as the others are, when they're
    one to a line (after the last one's comment, if it has one); else as configtext adds it."""
    span = configtext.find_key(text, part)
    items = configtext.entries(text, span[0]) if span else []
    if not items or "\n" not in text[span[0]:items[0]["start"]]:
        return configtext.set_member(text, part, action, keys)
    last = items[-1]
    indent = text[text.rfind("\n", 0, last["start"]) + 1:last["start"]]
    eol = text.find("\n", last["end"])
    eol = len(text) if eol < 0 else eol
    if text[last["end"]:eol].strip() and not text[last["end"]:eol].strip().startswith("//"):
        return configtext.set_member(text, part, action, keys)       # (something else on its line: the plain way)
    return (text[:last["end"]] + "," + text[last["end"]:eol] + "\n" + indent
            + json.dumps(action) + ": " + json.dumps(keys) + text[eol:])


HYPR_HEADING = ["── Hyprland: the bar's binds (Super+B …), anywhere on the desktop. The bar writes them into",
                "a file of its own that hyprland.lua loads (ostrobar keys hyprland); [] for none ──"]


def hypr_keys(defs, theirs):
    """Each Hyprland action's keys as it's added: hyprland.lua's when it binds the bar's same command
    there (yours, kept), else its default."""
    out = {}
    for action, d in defs.items():
        mine = [t["key"] for t in theirs.values() if t["call"] and t["call"] == d.get("call")]
        out[action] = mine or list(d.get("keys") or [])
    return out


def synced(text, name=None, pills=None, theirs=None):
    """The file's text with the actions it lacks added: the bar's from the preset, and those of each pill
    on the bar (pills: their names; None: the bar's now) from its <Name>Config.json; the part of a pill
    that's no longer on the bar taken out. Nothing else changes."""
    if not text.strip():
        text = preset(name or preset_name())
    pills = on_bar() if pills is None else set(pills)
    want = {"bar": loads(preset(name or preset_name()))["bar"]}
    own = pill_keys()
    want.update({p: k for p, k in own.items() if p in pills})
    for part, actions in want.items():
        have = loads(text).get(part)
        if not isinstance(have, dict):
            if part in loads(text):         # (not an object: left as it is, check says so)
                continue
            text = appended(text, part, actions)
            continue
        for action, keys in actions.items():
            if action not in have:
                text = added(text, part, action, keys)
    for part in own:
        if part not in pills and part in loads(text):
            text = configtext.without_key(text, part)
    # the Hyprland binds: the bar's and the pills' on the bar; a pill's go with it
    defs = hypr_defs(pills)
    have = loads(text).get("hyprland")
    if have is None:
        text = appended(text, "hyprland", hypr_keys(defs, lua_binds() if theirs is None else theirs), HYPR_HEADING)
    elif isinstance(have, dict):
        new = [a for a in defs if a not in have]
        if new:
            keys = hypr_keys({a: defs[a] for a in new}, lua_binds() if theirs is None else theirs)
            for a in new:
                text = added(text, "hyprland", a, keys[a])
        everyone = hypr_defs()
        for a in list(have):
            if (a in everyone or a.startswith("mode.")) and a not in defs:     # (a pill off the bar, a mode gone)
                text = configtext.set_member(text, "hyprland", a, None)
    return text


def with_keys(text, part, action, keys):
    """The text with one action's keys set (⚙'s rebinding): only actions the bar knows, only keys it
    can read (else ValueError, said in words)."""
    if action not in known().get(part, {}):
        raise ValueError(f"no action {action!r} in {part!r}")
    if not isinstance(keys, list) or any(parse_key(k) is None for k in keys):
        raise ValueError(f"not keys the bar reads: {keys!r}")
    if loads(text).get(part) is None:
        return appended(text, part, {action: keys})
    return configtext.set_member(text, part, action, keys) if action in loads(text)[part] else added(text, part, action, keys)


def label_key(action):
    """The text an action is called by in ⚙ (Language.t): the owner's "<owner>.key_<what>"; a mode's
    is the bar's (bar.key_mode, with {mode})."""
    owner, what = action.split(".", 1)
    if owner == "mode":
        return "bar.key_mode"
    return f"{owner}.key_" + re.sub(r"(?<!^)([A-Z])", r"_\1", what).lower()


def with_vim(text, on):
    data = loads(text) if text.strip() else {}
    for action, key in VIM.items():
        keys = list((data.get("bar") or {}).get(action) or [])
        new = keys + [key] if on and key not in keys else [k for k in keys if k != key] if not on else keys
        if new != keys:
            text = configtext.set_member(text, "bar", action, new)
    return text


def write(new):
    p = path()
    old = p.read_text() if p.exists() else ""
    if new != old:
        p.parent.mkdir(parents=True, exist_ok=True)
        with open(p, "w") as f:         # in place (a stow link stays a link)
            f.write(new)


def report(found, as_json):
    if as_json:
        print(json.dumps(found))
        return 1 if found else 0
    for f in found:
        print(f"{path()}:{f['line']}: {tr(f['text'], **f['vars'])}" if f["line"] else tr(f["text"], **f["vars"]))
    if not found:
        print(tr("bar.keys_fine", path=str(path())))
    return 1 if found else 0


def main(argv):
    cmd = argv[0] if argv else "check"
    as_json = "--json" in argv
    if cmd == "path":
        print(path())
        return 0
    if cmd == "sync":
        text = path().read_text() if path().exists() else ""
        try:
            write(synced(text))
        except Exception as e:        # (unreadable: left as it is, check says where)
            print(f"keys.py sync: {e}", file=sys.stderr)
        if path().exists():
            write_binds(path().read_text())
        return report(problems(path().read_text()), as_json)
    if cmd == "check":
        return report(problems(path().read_text() if path().exists() else preset(preset_name())), as_json)
    if cmd == "hyprland":
        print(binds_path())
        return 0
    if cmd == "set" and len(argv) == 4:
        try:
            write(with_keys(path().read_text() if path().exists() else synced(""), argv[1], argv[2], json.loads(argv[3])))
        except (ValueError, json.JSONDecodeError) as e:
            print(f"keys.py set: {e}", file=sys.stderr)
            return 2
        write_binds(path().read_text())
        return 0
    if cmd == "vim" and len(argv) > 1 and argv[1] in ("on", "off"):
        text = path().read_text() if path().exists() else ""
        write(with_vim(synced(text), argv[1] == "on"))
        return 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
