#!/usr/bin/env python3
"""Tests for elements/scripts/configtext.py's edits that change one thing and leave the rest of your config as
it is (remove_pills, set_member, add_pill):  python3 tests/configtext_test.py   (exit 1 on a failure).
Each case: the text before, the change, the text expected after, character for character.
Also: the copies of config.json from before a change are trimmed to ten, and places.py's cache to a day."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "elements" / "scripts"))
import configtext as ct                                     # noqa: E402

CONFIG = """// mine
{
    "bar": {
        "left": [
            "workspaces",
            { "music": [{ "musicClient": { "workspace": "musik" } }, "cava", "music"] },
            // "yields": steps aside while another box in the row is pinned open
            { "windowTitle": { "yields": true } }
        ],
        "right": [
            { "clock": [{ "calendar": { "defaultCalendar": "Personlig" } }, "clock"] },
            { "messages": ["signal", "phone", "mail"] },
            "power"
        ]
    },
    "monitors": { "HDMI-A-1": { "left": ["workspaces", "phone"] } },
    "themeApps": {
        "kitty": true, "zen": false,
        "mpv": true
    }
}
"""

CASES = [
    ("a pill alone in a list, inline", lambda t: ct.remove_pills(t, ["phone"]),
     CONFIG.replace('"signal", "phone", "mail"', '"signal", "mail"')
           .replace('["workspaces", "phone"]', '["workspaces"]')),
    ("a pill with settings in a box", lambda t: ct.remove_pills(t, ["calendar"]),
     CONFIG.replace('[{ "calendar": { "defaultCalendar": "Personlig" } }, "clock"]', '["clock"]')),
    ("the last one in a row, its comment with it", lambda t: ct.remove_pills(t, ["windowTitle"]),
     CONFIG.replace(''' "music"] },
            // "yields": steps aside while another box in the row is pinned open
            { "windowTitle": { "yields": true } }
        ]''', ''' "music"] }
        ]''')),
    ("a box left empty goes", lambda t: ct.remove_pills(t, ["signal", "phone", "mail"]),
     CONFIG.replace('''            { "messages": ["signal", "phone", "mail"] },
''', "").replace('["workspaces", "phone"]', '["workspaces"]')),
    ("the first one, on its own line", lambda t: ct.remove_pills(t, ["workspaces"]),
     CONFIG.replace('''        "left": [
            "workspaces",
''', '''        "left": [
''').replace('["workspaces", "phone"]', '["phone"]')),
    ("a row left empty is []", lambda t: ct.remove_pills(t, ["clock", "calendar", "signal", "phone", "mail", "power"]),
     CONFIG.replace('''        "right": [
            { "clock": [{ "calendar": { "defaultCalendar": "Personlig" } }, "clock"] },
            { "messages": ["signal", "phone", "mail"] },
            "power"
        ]''', '''        "right": []''').replace('["workspaces", "phone"]', '["workspaces"]')),
    ("a pill not there: nothing changes", lambda t: ct.remove_pills(t, ["weather"]), CONFIG),
    ("an app turned off", lambda t: ct.set_member(t, "themeApps", "kitty", False),
     CONFIG.replace('"kitty": true', '"kitty": false')),
    ("an app added", lambda t: ct.set_member(t, "themeApps", "brave", True),
     CONFIG.replace('"mpv": true', '"mpv": true, "brave": true')),
    ("an app taken out, mid-line", lambda t: ct.set_member(t, "themeApps", "zen", None),
     CONFIG.replace('"kitty": true, "zen": false,', '"kitty": true,')),
    ("the last app taken out", lambda t: ct.set_member(t, "themeApps", "mpv", None),
     CONFIG.replace('''"zen": false,
        "mpv": true''', '"zen": false')),
    ("written into an empty config.json (the defaults): a new object",
     lambda t: ct.set_member("", "wallpaper", "pictures", {"everforest/dark": "/a.png"}),
     '{\n    "wallpaper": { "pictures": {"everforest/dark": "/a.png"} }\n}\n'),
    ("added to a one-line object (a new config)",
     lambda t: ct.set_member('{ "themeApps": { "kitty": true } }', "themeApps", "gtk", False),
     '{ "themeApps": { "kitty": true, "gtk": false } }'),
    ("the last entry taken out: the object goes too",
     lambda t: ct.set_member(ct.set_member(ct.set_member(t, "themeApps", "kitty", None), "themeApps", "zen", None), "themeApps", "mpv", None),
     CONFIG.replace(''' } },
    "themeApps": {
        "kitty": true, "zen": false,
        "mpv": true
    }
''', " } }\n")),
    ("a pill added to a row of a line each", lambda t: ct.add_pill(t, "weather", "right"),
     CONFIG.replace('            "power"\n        ]', '            "power",\n            "weather"\n        ]')),
    ("a pill added: a row that isn't there", lambda t: ct.add_pill(t, "weather", "center"),
     CONFIG.replace('            "power"\n        ]\n', '            "power"\n        ],\n        "center": ["weather"]\n')),
    ("a pill added to a one-line row", lambda t: ct.add_pill('{ "bar": { "left": ["a"] } }', "x", "left"),
     '{ "bar": { "left": ["a", "x"] } }'),
    ("a pill added to rows per edge: the top's",
     lambda t: ct.add_pill('{ "bar": { "top": { "left": [] }, "bottom": {} } }', "x", "left"),
     '{ "bar": { "top": { "left": ["x"] }, "bottom": {} } }'),
    ("a pill added to a side bar that isn't there yet",
     lambda t: ct.add_pill('{ "bar": { "left": ["a"] } }', "x", "middle", bar="side-right"),
     '{ "bar": { "left": ["a"], "side": { "right": { "middle": ["x"] } } } }'),
    ("a pill added to the bottom edge", lambda t: ct.add_pill('{ "bar": { "left": ["a"] } }', "x", "left", bar="bottom"),
     '{ "bar": { "left": ["a"], "bottom": { "left": ["x"] } } }'),
    ("a pill added to a monitor's own rows", lambda t: ct.add_pill(t, "weather", "left", monitor="HDMI-A-1"),
     CONFIG.replace('"left": ["workspaces", "phone"]', '"left": ["workspaces", "phone", "weather"]')),
    ("a pill added to a mode of yours", lambda t: ct.add_pill('{ "modes": { "work": { "bar": { "right": ["a"] } } } }', "x", "right", mode="work"),
     '{ "modes": { "work": { "bar": { "right": ["a", "x"] } } } }'),
    ("a mode without a bar gets one", lambda t: ct.add_pill('{ "modes": { "quiet": { "when": {} } } }', "x", "left", mode="quiet"),
     '{ "modes": { "quiet": { "when": {}, "bar": { "left": ["x"] } } } }'),
    ("themeApps not there yet", lambda t: ct.set_member(t, "themeApps", "kitty", False),
     None),     # checked by parsing below
]


def main():
    bad = 0
    for name, change, want in CASES:
        text = CONFIG if want is not None else '{\n    "theme": "nord/dark"\n}\n'
        got = change(text)
        try:
            ct.loads(got)
        except ValueError as e:
            print(f"FAIL {name}: not valid any more ({e})\n{got}")
            bad += 1
            continue
        if want is None:
            ok = ct.loads(got).get("themeApps") == {"kitty": False} and '"theme": "nord/dark"' in got
        else:
            ok = got == want
        if not ok:
            bad += 1
            print(f"FAIL {name}:")
            import difflib
            print("".join(difflib.unified_diff((want or "").splitlines(True), got.splitlines(True), "want", "got")))
        else:
            print(f"ok   {name}")
    # a setting's default can't be null: Config.qml checks your value's kind against the default's,
    # so any real value would be "the wrong kind" (leave it out, as a comment, and name its kind in
    # Config.qml's extraKinds, as "home" and "monitors" are)
    from needs import DEFAULT_CONFIG
    nulls = [k for k, v in ct.loads(DEFAULT_CONFIG.read_text()).items() if v is None]
    if nulls:
        bad += 1
        print(f"FAIL config.default.json: null defaults {nulls}: a value of yours there would be refused")
    else:
        print("ok   no null defaults in config.default.json")
    # the cursor is opt-in: a config that doesn't name it keeps its own cursor (the install helper ticks it)
    off = ct.merged('{ "themeApps": { "kitty": false } }')["themeApps"]
    on = ct.merged('{ "themeApps": { "cursor": true } }')["themeApps"]
    if off.get("cursor") is False and on.get("cursor") is True and off.get("gtk") is True:
        print("ok   themeApps cursor: off unless yours turns it on")
    else:
        bad += 1
        print(f"FAIL themeApps cursor: off {off.get('cursor')}, on {on.get('cursor')}, gtk {off.get('gtk')}")
    # the copies from before a change: the newest ten kept (they can hold your places); other files left
    import tempfile
    with tempfile.TemporaryDirectory() as tmp:
        d = Path(tmp)
        names = [f"config-202612{day:02d}-120000.json" for day in range(1, 16)]
        for n in names:
            (d / n).write_text("{}")
        (d / "config.last-good.json").write_text("{}")
        ct.trim_backups(d)
        left = sorted(p.name for p in d.iterdir())
        if left == sorted(names[-10:] + ["config.last-good.json"]):
            print("ok   config backups: the newest ten kept, the last good one too")
        else:
            bad += 1
            print(f"FAIL config backups: {left}")
    # places.py's answers: older than a day deleted, newer ones and the request stamps kept
    import os, time
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "elements" / "scripts"))
    import places
    with tempfile.TemporaryDirectory() as tmp:
        places.CACHE = Path(tmp)
        old, new, stamp = Path(tmp) / "a.json", Path(tmp) / "b.json", Path(tmp) / "last-photon.komoot.io"
        for p in (old, new, stamp):
            p.write_text("{}")
        os.utime(old, (time.time() - 2 * 86400,) * 2)
        os.utime(stamp, (time.time() - 2 * 86400,) * 2)
        places.tidy()
        if not old.exists() and new.exists() and stamp.exists():
            print("ok   places cache: answers older than a day deleted")
        else:
            bad += 1
            print(f"FAIL places cache: old {old.exists()}, new {new.exists()}, stamp {stamp.exists()}")
    print(f"\n{len(CASES) + 4 - bad} of {len(CASES) + 4} passed")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
