#!/usr/bin/env python3
"""keys.py: your keys file (~/.config/ostrobar/keys.json), made, kept up to date and checked. The bar
runs it at start (sync) and whenever the file changes (check); `ostrobar keys …` is this too.

    python3 keys.py sync [--json]       no file yet: made from the preset (keys/vim.json with config.json's
                                        "keyboardVim", else keys/arrows.json); one there: the actions it
                                        lacks added (new ones, after an update), nothing else touched
    python3 keys.py check [--json]      what's wrong in it: a key in two actions of one part, a key name
                                        or an action the bar doesn't know, a Hyprland bind taking the key
                                        first (it gets the key before the bar does). Exit 1 if anything is
    python3 keys.py vim on|off          vim's h / j / k / l as the arrows, added or taken out
    python3 keys.py path                where the file is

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
         "Home", "End", "PageUp", "PageDown", "Insert"} | {f"F{n}" for n in range(1, 25)}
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


def known():
    """Every part and its actions: the bar's (the presets'), each pill's."""
    return {"bar": loads(preset("arrows"))["bar"], **pill_keys()}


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
    if key in NAMED or (len(key) == 1 and key.isprintable() and not key.isspace() and not key.isupper()):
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


def line_of(text, needle, start=0):
    i = text.find(needle, start)
    return text.count("\n", 0, i) + 1 if i >= 0 else 0


def problems(text, binds=None):
    """What's wrong in the file's text: [{text, vars, line}]."""
    try:
        data = loads(text) if text.strip() else {}
    except Exception as e:
        m = re.search(r"line (\d+)", str(e))
        return [{"text": "bar.problem.keys_unreadable", "vars": {}, "line": int(m.group(1)) if m else 0}]
    known_ = known()
    out = []
    binds = hyprland_binds() if binds is None else binds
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
                if part != "bar" and c in nav:
                    out.append({"text": "bar.problem.keys_hidden", "vars": {"key": k, "action": action, "other": nav[c]}, "line": line})
                if c in binds:
                    out.append({"text": "bar.problem.keys_hyprland", "vars": {"key": k, "action": action, "bind": binds[c]}, "line": line})
    return out


def appended(text, part, actions):
    """The text with a pill's part added last, under a line saying whose it is."""
    body = ",\n".join(f"        {json.dumps(a)}: {json.dumps(k)}" for a, k in actions.items())
    block = f"    // ── {part}'s card ──\n    {json.dumps(part)}: {{\n{body}\n    }}"
    root = configtext.skip_gap(text, 0)
    items = configtext.entries(text, root)
    if not items:
        return text[:root + 1] + "\n" + block + "\n" + text[root + 1:].lstrip("\n")
    last = len(text[:items[-1]["end"]].rstrip())
    return text[:last] + ",\n" + block + text[last:]


def synced(text, name=None, pills=None):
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
                text = configtext.set_member(text, part, action, keys)
    for part in own:
        if part not in pills and part in loads(text):
            text = configtext.without_key(text, part)
    return text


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
        return report(problems(path().read_text()), as_json)
    if cmd == "check":
        return report(problems(path().read_text() if path().exists() else preset(preset_name())), as_json)
    if cmd == "vim" and len(argv) > 1 and argv[1] in ("on", "off"):
        text = path().read_text() if path().exists() else ""
        write(with_vim(synced(text), argv[1] == "on"))
        return 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
