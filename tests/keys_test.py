#!/usr/bin/env python3
"""The keys file (elements/scripts/keys.py, keys/*.json): the presets read and agree (vim = the arrows
plus h / j / k / l); every action of the bar's has a key in Bar.qml (navKeys.asKey); sync makes the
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
sys.path.insert(0, str(ROOT / "elements" / "scripts"))
import configtext  # noqa: E402
import keys  # noqa: E402
from needs import loads  # noqa: E402

bad = 0


def check(name, ok, detail=""):
    global bad
    print(("ok   " if ok else "FAIL ") + name + ("" if ok or not detail else f": {detail}"))
    bad |= not ok


arrows, vim = loads(keys.preset("arrows")), loads(keys.preset("vim"))
check("the presets have the same actions", {p: set(a) for p, a in arrows.items()} == {p: set(a) for p, a in vim.items()})
check("vim = the arrows plus h / j / k / l",
      all(vim["bar"][a] == arrows["bar"][a] + ([keys.VIM[a]] if a in keys.VIM else []) for a in arrows["bar"]))
bar_qml = (ROOT / "Bar.qml").read_text()
as_key = re.search(r"readonly property var asKey: \(\{(.*?)\}\)", bar_qml, re.S)
named = set(re.findall(r'"(bar\.\w+)":', as_key.group(1))) if as_key else set()
check("every action has its key in Bar.qml (navKeys.asKey)", named == set(arrows["bar"]), sorted(set(arrows["bar"]) ^ named))
check("a preset has nothing wrong", keys.problems(keys.preset("arrows"), {}) == [] and keys.problems(keys.preset("vim"), {}) == [])

for k, want in [("Shift+Tab", True), ("h", True), ("Ctrl+r", True), ("F6", True), ("Super+Shift+Left", True),
                ("H", False), ("Hyper+x", False), ("Shift+Shift+a", False), ("", False), ("Leftt", False)]:
    check(f"key name {k!r}: {'read' if want else 'not one'}", (keys.parse_key(k) is not None) == want)

with tempfile.TemporaryDirectory() as tmp:
    os.environ["XDG_CONFIG_HOME"] = tmp
    made = keys.synced("", "arrows", set())
    check("no file: the preset", made == keys.preset("arrows"))
    check("sync again: nothing changes", keys.synced(made, "arrows", set()) == made)
    lacking = made.replace('        "bar.nextBar": ["F6"],\n', "")
    back = keys.synced(lacking, "arrows", set())
    check("an action missing: added back", loads(back)["bar"].get("bar.nextBar") == ["F6"], back[-300:])
    check("…the comments kept", back.count("//") == lacking.count("//"))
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
hid = keys.problems(keys.synced(keys.preset("vim"), "vim", {"mail"}).replace('"mail.star": ["s"]', '"mail.star": ["j"]'), {})
check("a card key the bar's navigation takes first (vim's j)", [p["vars"].get("other") for p in hid if p["text"].endswith("keys_hidden")] == ["bar.down"], hid)
check("an unreadable file", keys.problems('{ "bar": { "bar.left": ["Left" }', {})[0]["text"] == "bar.problem.keys_unreadable")
sys.exit(bad)
