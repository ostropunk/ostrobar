#!/usr/bin/env python3
"""The keys file (elements/scripts/keys.py, keys/*.json): the presets read and agree (vim = the arrows
plus h / j / k / l); every action of the bar's has a key in BarNav.qml (navKeys.asKey); sync makes the
file from a preset, adds a missing action back with the comments kept, and changes nothing the second
time; vim on / off adds and takes out h / j / k / l and leaves the file as it was; check finds a key in
two actions, an unknown key, an unknown action, a Hyprland bind on the same key, a card key the bar's
navigation takes first, and nothing in a preset. A pill's card keys (its <Name>Config.json "keys"):
its part added while it's on the bar, last, yours kept; taken out when it's off.
    python3 tests/keys_test.py"""
import os
import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HOME = Path(tempfile.mkdtemp())             # (never the real hyprland.lua or state: set before keys.py reads them)
os.environ["XDG_CONFIG_HOME"] = str(HOME / "config")
os.environ["XDG_STATE_HOME"] = str(HOME / "state")
sys.path.insert(0, str(ROOT / "elements" / "scripts"))
import configtext  # noqa: E402
import keys  # noqa: E402
from needs import loads  # noqa: E402

bad = 0
nomode = lambda h: {a: k for a, k in h.items() if not a.startswith("mode.")}      # (the default config's modes: theirs)


def check(name, ok, detail=""):
    global bad
    print(("ok   " if ok else "FAIL ") + name + ("" if ok or not detail else f": {detail}"))
    bad |= not ok


arrows, vim = loads(keys.preset("arrows")), loads(keys.preset("vim"))
check("the presets have the same actions", {p: set(a) for p, a in arrows.items()} == {p: set(a) for p, a in vim.items()})
check("vim = the arrows plus h / j / k / l",
      all(vim["bar"][a] == arrows["bar"][a] + ([keys.VIM[a]] if a in keys.VIM else []) for a in arrows["bar"]))
bar_qml = (ROOT / "elements/BarNav.qml").read_text()
as_key = re.search(r"readonly property var asKey: \(\{(.*?)\}\)", bar_qml, re.S)
named = set(re.findall(r'"(bar\.\w+)":', as_key.group(1))) if as_key else set()
check("every action has its key in BarNav.qml (navKeys.asKey)", named == set(arrows["bar"]), sorted(set(arrows["bar"]) ^ named))
check("a preset has nothing wrong", keys.problems(keys.preset("arrows"), {}) == [] and keys.problems(keys.preset("vim"), {}) == [])

for k, want in [("Shift+Tab", True), ("h", True), ("Ctrl+r", True), ("F6", True), ("Super+Shift+Left", True),
                ("H", False), ("Hyper+x", False), ("Shift+Shift+a", False), ("", False), ("Leftt", False)]:
    check(f"key name {k!r}: {'read' if want else 'not one'}", (keys.parse_key(k) is not None) == want)

if True:
    made = keys.synced("", "arrows", set())
    check("no file: the preset, and the Hyprland binds after it", made.startswith(keys.preset("arrows").rstrip()[:-1].rstrip())
          and nomode(loads(made)["hyprland"]) == {"bar.nav": ["Super+b"]}, made[-400:])
    check("sync again: nothing changes", keys.synced(made, "arrows", set()) == made)
    lacking = made.replace('        "bar.nextBar": ["F6"],\n', "")
    back = keys.synced(lacking, "arrows", set())
    check("an action missing: added back", loads(back)["bar"].get("bar.nextBar") == ["F6"], back[-300:])
    check("…the comments kept", back.count("//") == lacking.count("//"))
    check("…on a line of its own, as the others", '\n        "bar.nextBar": ["F6"]\n' in back or '\n        "bar.nextBar": ["F6"],\n' in back, back[-500:])
    commented = made.replace('"bar.previousBar": ["Shift+F6"]', '"bar.previousBar": ["Shift+F6"]   // mine')
    one = keys.added(commented, "bar", "bar.extra", ["F9"])
    check("…after a trailing comment, not inside it", '"bar.previousBar": ["Shift+F6"],   // mine\n        "bar.extra": ["F9"]\n' in one, one[-300:])
    on = keys.with_vim(made, True)
    check("vim on: h / j / k / l added", loads(on)["bar"] == vim["bar"])
    check("vim on twice: the same", keys.with_vim(on, True) == on)
    check("vim off: as it was", keys.with_vim(on, False) == made)
    # a pill's card keys: its part while it's on the bar (from its <Name>Config.json "keys"), gone after
    mail_keys = keys.pill_keys().get("mail", {})
    check("mail has its own keys (MailConfig.json)", mail_keys.get("mail.reply") == ["r"], mail_keys)
    with_mail = keys.synced(made, "arrows", {"mail"})
    check("mail on the bar: its part added, last, with its line", loads(with_mail).get("mail") == mail_keys
          and with_mail.rstrip().endswith("}\n}") and "// ── mail's card ──" in with_mail)
    check("…synced again: the same", keys.synced(with_mail, "arrows", {"mail"}) == with_mail)
    mine = configtext.set_member(with_mail, "mail", "mail.reply", ["x"])
    check("…a key of yours kept", loads(keys.synced(mine, "arrows", {"mail"}))["mail"]["mail.reply"] == ["x"])
    check("mail off the bar: its part gone, line and all", keys.synced(with_mail, "arrows", set()) == made)
    check("every pill's keys read and none hidden by the bar's", all(
        keys.problems(keys.synced(made, "arrows", {p}), {}) == [] for p in keys.pill_keys()),
        [(p, keys.problems(keys.synced(made, "arrows", {p}), {})) for p in keys.pill_keys()])
    keys.write(made)
    check("written where path() says", keys.path().read_text() == made)

t = keys.preset("arrows").replace('"bar.back": ["Escape"]', '"bar.back": ["Escape", "Tab", "Hyper+x"], "bar.fly": ["q"]') \
    .replace('"bar.nextBar": ["F6"]', '"bar.nextBar": ["Super+b"]')
found = {p["text"].split(".")[-1]: p for p in keys.problems(t, {"Super+b": "Super+B"})}
check("a key in two actions", found.get("keys_twice", {}).get("vars", {}).get("other") == "bar.next", found)
check("…said at its line", found.get("keys_twice", {}).get("line") == t[:t.index('"bar.back"')].count("\n") + 1)
check("an unknown key", "keys_bad_key" in found)
check("an unknown action", "keys_unknown_action" in found)
check("a Hyprland bind on the same key", found.get("keys_hyprland", {}).get("vars", {}).get("bind") == "Super+B")
free = {p["vars"]["action"]: p["vars"]["key"] for p in keys.problems(t, {"Super+b": "Super+B"}) if p["text"].endswith("keys_free")}
check("a free key: its own default first (bar.nextBar: F6, Super+b taken)", free.get("bar.nextBar") == "F6", free)
check("…else the part's list (bar.back: F1, not a letter)", free.get("bar.back") == "F1", free)
check("…once an action, and none for what isn't a clash", sorted(free) == ["bar.back", "bar.nextBar"], free)
# the Hyprland binds (keys.json "hyprland"): a pill's with it, yours kept from hyprland.lua, the file the
# bar writes for Hyprland, and what the check says
base = keys.synced("", "arrows", set(), {})
with_music = keys.synced(base, "arrows", {"music"}, {})
h = loads(with_music)["hyprland"]
check("hyprland: a pill's binds added one to a line", '\n        "music.next": ["XF86AudioNext"],\n' in keys.synced(keys.synced(base, "arrows", {"capture"}, {}), "arrows", {"capture", "music"}, {}))
check("hyprland: music on the bar adds its binds", h.get("music.next") == ["XF86AudioNext"] and h.get("music.toggle") == [], h)
check("hyprland: …off again, they go (the bar's stay)", nomode(loads(keys.synced(with_music, "arrows", set(), {}))["hyprland"]) == {"bar.nav": ["Super+b"]})
gone = configtext.set_member(base, "hyprland", "mode.nosuchmode", ["Super+F12"])
check("hyprland: a mode no longer in config.json: its bind goes", "mode.nosuchmode" not in loads(keys.synced(gone, "arrows", set(), {}))["hyprland"])
theirs = {"Super+Ctrl+n": {"key": "Super+Ctrl+n", "line": 7, "does": "qs -p ~/x ipc call bar nav", "call": "bar nav", "bar": False}}
check("hyprland: a bind of the bar's in hyprland.lua gives its key", loads(keys.synced("", "arrows", set(), theirs))["hyprland"]["bar.nav"] == ["Super+Ctrl+n"])
lua = keys.binds_text(loads(with_music), keys.hypr_defs(), {})
check("binds file: Super+b → SUPER + B, the bar's command", 'hl.bind("SUPER + B", hl.dsp.exec_cmd(bar .. "bar nav"))' in lua, lua)
cap = keys.binds_text({"hyprland": {"capture.area": ["Print"]}}, keys.hypr_defs(), {})
check("binds file: a fallback when the bar doesn't answer (capture.sh)",
      'hl.bind("Print", hl.dsp.exec_cmd(bar .. "capture shot area" .. " || sh " .. dir .. "/pills/capture/scripts/capture.sh shot area"))' in cap, cap)
check("binds file: the bar's folder without a trailing /", re.search(r'local dir = "[^"]*[^/]"', cap) is not None, cap)
check("a mode: its action (mode.game → mode toggle game), no key to start with",
      keys.hypr_defs(set(), ["game"]).get("mode.game") == {"keys": [], "call": "mode toggle game"})
check("binds file: locked where the action says", 'hl.bind("XF86AudioPlay", hl.dsp.exec_cmd(bar .. "music playPause"), { locked = true })' in lua, lua)
lua2 = keys.binds_text(loads(with_music), keys.hypr_defs(), {"Super+b": {"key": "Super+b", "line": 3, "does": "x", "call": None, "bar": False}})
check("binds file: a key hyprland.lua binds is left out", "SUPER + B" not in lua2 and "XF86AudioPlay" in lua2)
mine = {"Super+b": {"key": "Super+b", "line": 3, "does": "qs ipc call bar nav", "call": "bar nav", "bar": False}}
said = lambda txt, th, ld: sorted(p["text"].split(".")[-1] for p in keys.problems(txt, {}, th, ld))
check("check: the bar's bind still in hyprland.lua (loaded)", said(base, mine, True) == ["keys_in_hyprland"], said(base, mine, True))
check("check: not loaded: said once, alone", said(base, mine, False) == ["keys_not_loaded"], said(base, mine, False))
other = {"Super+b": {"key": "Super+b", "line": 3, "does": "firefox", "call": None, "bar": False}}
check("check: the key runs something else there (and a free one said)", said(base, other, True) == ["keys_free", "keys_taken"], said(base, other, True))
check("…not loaded: only that, said once", said(base, other, False) == ["keys_not_loaded"], said(base, other, False))
helper = {"Super+b": {"key": "Super+b", "line": 3, "does": "cap(…)", "call": None, "bar": True}}
check("check: a helper of yours that calls the bar: fine", said(base, helper, True) == [])
check("check: all fine when loaded and free", said(base, {}, True) == [])
# hyprland.lua read as text: its binds, and whether it loads the bar's file
conf = HOME / "config" / "hypr" / "hyprland.lua"
conf.parent.mkdir(parents=True)
conf.write_text('local mainMod = "SUPER"\nlocal bar = "qs -p ~/.config/quickshell/ostrobar ipc call "\n'
                'local function cap(ipc, fallback)\n    return hl.dsp.exec_cmd("qs -p ~/.config/quickshell/ostrobar ipc call capture " .. ipc .. " || sh x " .. fallback)\nend\n'
                'hl.bind("SHIFT + Print", cap("shot window", "shot window"))\n'
                'hl.bind(mainMod .. " + CTRL + M", hl.dsp.exec_cmd("qs -p ~/.config/quickshell/ostrobar ipc call music toggle"))\n'
                'hl.bind("XF86AudioPlay", hl.dsp.exec_cmd("playerctl play-pause"), { locked = true })\n'
                '-- hl.bind(mainMod .. " + B", hl.dsp.exec_cmd("firefox"))\n')
lb = keys.lua_binds()
check("hyprland.lua: Super+Ctrl+M read as the bar's music toggle", lb.get("Super+Ctrl+m", {}).get("call") == "music toggle", lb)
check("hyprland.lua: a media key read with its command", lb.get("xf86audioplay", {}).get("does") == "playerctl play-pause", lb)
check("hyprland.lua: a bind through a helper of yours read as the bar's command", lb.get("Shift+print", {}).get("call") == "capture shot window", lb)
check("hyprland.lua: a commented-out bind isn't one", "Super+b" not in lb, lb)
check("hyprland.lua: not loading the bar's binds", not keys.loaded())
conf.write_text(conf.read_text() + 'pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/keys/hyprland.lua")\n')
check("…and loading them", keys.loaded())
keys.write_binds(with_music)
check("binds file written where binds_path() says", keys.binds_path().is_relative_to(HOME / "state")
      and "SUPER + B" in keys.binds_path().read_text() and "XF86AudioPlay" not in keys.binds_path().read_text())
# ⚙'s rebinding: one action's keys set; only actions and keys the bar knows
set1 = keys.with_keys(base, "bar", "bar.right", ["Right", "n"])
check("set: an action's keys changed, the rest as it was", loads(set1)["bar"]["bar.right"] == ["Right", "n"]
      and set1.replace('"bar.right": ["Right", "n"]', '"bar.right": ["Right"]') == base)
check("set: a Hyprland bind's keys", loads(keys.with_keys(base, "hyprland", "bar.nav", ["Super+n"]))["hyprland"]["bar.nav"] == ["Super+n"])
for bad_args in [("bar", "bar.nosuch", ["n"]), ("bar", "bar.right", ["Leftt"]), ("nopart", "bar.right", ["n"])]:
    try:
        keys.with_keys(base, *bad_args)
        check(f"set {bad_args}: refused", False)
    except ValueError:
        check(f"set {bad_args}: refused", True)
# every action has the words ⚙ calls it by, in its owner's English
def en_text(owner):
    f = ROOT / ("languages" if owner == "bar" else f"pills/{owner}/languages") / "en.json"
    return loads(f.read_text()).get("text", {})
everything = {**{a: None for part in keys.known().values() for a in part}, "mode.game": None}
missing = [a for a in everything if keys.label_key(a).split(".", 1)[1] not in en_text(keys.label_key(a).split(".")[0])]
check("every action has its words (<owner>.key_<what> in en.json)", missing == [], missing)
check("label key: mail.replyAll → mail.key_reply_all", keys.label_key("mail.replyAll") == "mail.key_reply_all")
hid = keys.problems(keys.synced(keys.preset("vim"), "vim", {"mail"}).replace('"mail.star": ["s"]', '"mail.star": ["j"]'), {})
free = [p["vars"] for p in hid if p["text"].endswith("keys_free")]
check("…its own default free again: suggested (mail.star: s)", free == [{"key": "s", "action": "mail.star"}], free)
hy = keys.problems(keys.synced(keys.preset("arrows"), "arrows", set(), {}), {"Super+b": "Super+B", "Super+a": "Super+A"},
                   {"Super+b": {"call": "", "bar": False, "line": 3, "does": "firefox"}}, True)
free = [p["vars"] for p in hy if p["text"].endswith("keys_free")]
check("a Hyprland bind of yours on the bar's: Super + the first free letter (Super+c)",
      free == [{"key": "Super+c", "action": "bar.nav"}], hy)
check("a card key the bar's navigation takes first (vim's j)", [p["vars"].get("other") for p in hid if p["text"].endswith("keys_hidden")] == ["bar.down"], hid)
check("an unreadable file", keys.problems('{ "bar": { "bar.left": ["Left" }', {})[0]["text"] == "bar.problem.keys_unreadable")
import shutil  # noqa: E402
shutil.rmtree(HOME, ignore_errors=True)
sys.exit(bad)
