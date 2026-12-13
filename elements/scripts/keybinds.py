#!/usr/bin/env python3
"""keybinds.py: every keyboard shortcut Hyprland has now, with what each does, as JSON (All settings →
Keyboard shortcuts reads it again after each Hyprland reload, so an edit to hyprland.lua shows).

    python3 keybinds.py            [{ "keys": ["Super", "Q"], "does": "…", "kind": "exec", "bar": false,
                                      "description": "…", "line": 316 }, …]

Hyprland's own list (`hyprctl binds -j`) says which keys are bound and the kind of action (with a Lua
config its argument is only a number); hyprland.lua says what each runs, and its comment. The two are
matched by their keys; a bind made in a loop (workspaces 1–9) has Hyprland's side only. `bar`: it
calls ostrobar (qs … ipc call, capture.sh). Mouse binds are left out."""
import json, os, re, subprocess

MODS = [(64, "Super"), (4, "Ctrl"), (8, "Alt"), (1, "Shift")]
NAMES = {"return": "Enter", "space": "Space", "escape": "Esc", "print": "Print", "tab": "Tab",
         "left": "←", "right": "→", "up": "↑", "down": "↓", "backspace": "Backspace", "delete": "Delete"}


def key_name(k):
    k = str(k)
    return NAMES.get(k.lower(), k.upper() if len(k) == 1 else k[:1].upper() + k[1:])


def combo(mods, key):
    return tuple([n for bit, n in MODS if mods & bit] + [key_name(key)])


def from_hyprland():
    try:
        out = subprocess.run(["hyprctl", "binds", "-j"], capture_output=True, text=True, timeout=5).stdout
        return [b for b in json.loads(out) if not b.get("mouse") and not str(b.get("key", "")).startswith("mouse")]
    except Exception:
        return []


def lua_file():
    return os.path.join(os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config"), "hypr", "hyprland.lua")


def call_text(src, start):
    """The text of the call whose "(" is at start (to its matching ")")."""
    depth = 0
    i = start
    quote = None
    while i < len(src):
        c = src[i]
        if quote:
            if c == "\\":
                i += 2
                continue
            if c == quote:
                quote = None
        elif c in "\"'":
            quote = c
        elif c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0:
                return src[start + 1:i]
        i += 1
    return src[start + 1:]


def split_args(s):
    """Top-level comma split of a Lua argument list."""
    out, depth, cur, quote = [], 0, "", None
    for c in s:
        if quote:
            cur += c
            if c == quote:
                quote = None
            continue
        if c in "\"'":
            quote = c
        elif c in "({[":
            depth += 1
        elif c in ")}]":
            depth -= 1
        elif c == "," and depth == 0:
            out.append(cur.strip())
            cur = ""
            continue
        cur += c
    if cur.strip():
        out.append(cur.strip())
    return out


def from_lua():
    try:
        src = open(lua_file(), encoding="utf-8", errors="replace").read()
    except OSError:
        return {}
    # local strings ("local mainMod = \"SUPER\"", "local terminal = \"kitty\"")
    strings = dict(re.findall(r'local\s+(\w+)\s*=\s*"([^"]*)"', src))

    def value(expr):
        """A string expression's value: literals and local strings joined with .. (else None)."""
        parts = [p.strip() for p in re.split(r"\.\.", expr)]
        out = ""
        for p in parts:
            m = re.fullmatch(r'"([^"]*)"|\'([^\']*)\'', p)
            if m:
                out += m.group(1) if m.group(1) is not None else m.group(2)
            elif p in strings:
                out += strings[p]
            else:
                return None
        return out

    # local functions that call the bar (a helper the binds use: `local function cap(…) … ostrobar … end`)
    bar_fns = {m.group(1) for m in re.finditer(r"local\s+function\s+(\w+)\s*\((.*?)\nend", src, re.S) if "ostrobar" in m.group(0)}
    # … and which of the bar's commands each runs: `ipc call capture " .. ipc` → ("capture", the place of ipc)
    helper_calls = {}
    for m in re.finditer(r"local\s+function\s+(\w+)\s*\(([^)]*)\)(.*?)\nend", src, re.S):
        params = [p.strip() for p in m.group(2).split(",")]
        c = re.search(r'ipc call ([\w ]*?)\s*"\s*\.\.\s*(\w+)', m.group(3))
        if m.group(1) in bar_fns and c and c.group(2) in params:
            helper_calls[m.group(1)] = (c.group(1).strip(), params.index(c.group(2)))
    found = {}
    for m in re.finditer(r"hl\.bind\s*\(", src):
        if "--" in src[src.rfind("\n", 0, m.start()) + 1:m.start()]:
            continue                                    # (commented out: no bind)
        line = src.count("\n", 0, m.start()) + 1
        args = split_args(call_text(src, m.end() - 1))
        if len(args) < 2:
            continue
        keys = value(args[0])
        if keys is None:
            continue                                    # (built in a loop: Hyprland's side tells)
        parts = [p.strip() for p in keys.split("+") if p.strip()]
        mods = 0
        for p in parts[:-1]:
            mods |= {"SUPER": 64, "WIN": 64, "LOGO": 64, "CTRL": 4, "CONTROL": 4, "ALT": 8, "SHIFT": 1}.get(p.upper(), 0)
        action = args[1]
        cmd = re.match(r"hl\.dsp\.exec_cmd\s*\((.*)\)\s*$", action, re.S)
        does = (value(cmd.group(1)) or cmd.group(1)) if cmd else re.sub(r"^hl\.dsp\.", "", action)
        helper = re.match(r"(\w+)\s*\(", action)
        via_bar = bool(helper and helper.group(1) in bar_fns)
        call = None
        if helper and helper.group(1) in helper_calls:
            prefix, at = helper_calls[helper.group(1)]
            hargs = split_args(call_text(action, helper.end() - 1))
            arg = value(hargs[at]) if at < len(hargs) else None
            call = f"{prefix} {arg}".strip() if arg is not None else None
        # its description: a Lua comment at the line's end, or the line just above
        lines = src.split("\n")
        here = lines[line - 1]
        note = here.split("--", 1)[1].strip() if "--" in here and '"' not in here.split("--", 1)[1] else ""
        if not note and line >= 2 and lines[line - 2].strip().startswith("--"):
            note = lines[line - 2].strip().lstrip("-").strip()
        # (not a description: commented-out code, a section's header with a link)
        if re.search(r"https?://|\w[.:]\w+\(|\)\s*$|=", note):
            note = ""
        found[combo(mods, parts[-1])] = {"does": does, "line": line, "note": note, "bar": via_bar,
                                         "mods": mods, "key": parts[-1], "call": call}
    return found


def bar_file():
    """The bar's own binds file (keys.json "hyprland", written by keys.py): each bind's keys → { action,
    does: the bar's command }."""
    f = os.path.join(os.environ.get("XDG_STATE_HOME") or os.path.expanduser("~/.local/state"), "ostrobar", "keys", "hyprland.lua")
    try:
        src = open(f, encoding="utf-8").read()
    except OSError:
        return {}
    found = {}
    for m in re.finditer(r'^hl\.bind\("([^"]+)",\s*hl\.dsp\.exec_cmd\(bar \.\. "([^"]+)".*--\s*([\w.]+)\s*$', src, re.M):
        parts = [p.strip() for p in m.group(1).split("+")]
        mods = 0
        for p in parts[:-1]:
            mods |= {"SUPER": 64, "CTRL": 4, "ALT": 8, "SHIFT": 1}.get(p.upper(), 0)
        found[combo(mods, parts[-1])] = {"action": m.group(3), "does": m.group(2)}
    return found


def main():
    lua = from_lua()
    mine = bar_file()
    out = []
    for b in from_hyprland():
        keys = combo(b.get("modmask", 0), b.get("key", ""))
        kind = re.sub(r"^HL\.Dispatcher\((.*)\)$", r"\1", str(b.get("dispatcher", "")))
        if keys in mine:        # the bar's own file's (⚙ shows these from keys.json)
            out.append({"keys": list(keys), "does": mine[keys]["does"], "kind": kind, "bar": True,
                        "action": mine[keys]["action"], "description": "", "line": 0, "submap": b.get("submap", "")})
            continue
        src = lua.get(keys, {})
        does = src.get("does") or kind
        bar = src.get("bar", False) or bool(re.search(r"ipc call|capture\.sh|ostrobar", does))
        # the bar's: what it asks for ("music toggle", "shot area"), not the whole command
        short = re.search(r"ipc call\s+(.*)$", does)
        helper = re.match(r'\w+\(\s*"([^"]*)"', does)
        if bar:
            does = short.group(1) if short else helper.group(1) if helper else does
        out.append({"keys": list(keys), "does": does, "kind": kind, "bar": bar,
                    "description": b.get("description") or src.get("note", ""),
                    "line": src.get("line", 0), "submap": b.get("submap", "")})
    print(json.dumps(digit_runs(out), ensure_ascii=False))


def digit_runs(binds):
    """Binds that differ only in their digit key (a loop's: Super+1 … Super+0, each to its workspace)
    as one entry, where the first of them was: keys [mods…, "1…0"], "digits": the workspaces they
    reach in the keys' order (1 … 9, then 0 as 10). Three or more make a run; fewer stay as they are."""
    def group(b):
        k = b["keys"]
        return (tuple(k[:-1]), b["kind"], b["does"], b["bar"], b["submap"]) if len(k[-1]) == 1 and k[-1].isdigit() else None
    runs = {}
    for b in binds:
        g = group(b)
        if g:
            runs.setdefault(g, []).append(b)
    out, done = [], set()
    for b in binds:
        g = group(b)
        if not g or len(runs[g]) < 3:
            out.append(b)
            continue
        if g in done:
            continue
        done.add(g)
        run = sorted(runs[g], key=lambda x: (x["keys"][-1] == "0", x["keys"][-1]))
        first, last = run[0]["keys"][-1], run[-1]["keys"][-1]
        numbers = [10 if x["keys"][-1] == "0" else int(x["keys"][-1]) for x in run]
        out.append({**run[0], "keys": list(g[0]) + [f"{first}…{last}"], "digits": numbers,
                    "description": next((x["description"] for x in run if x["description"]), "")})
    return out


if __name__ == "__main__":      # (keys.py imports it for from_hyprland)
    main()
