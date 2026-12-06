#!/usr/bin/env python3
"""Background services (config.json "services", elements/Services.qml), without a running bar:

1. every pill's "service" (<Name>Config.json) names singletons in its own folder and says what it gives;
2. the docs' table (docs/reference/config.md, "Background services") lists exactly those pills, with
   their own words;
3. a pill kept for its services counts as used (its folder stays in a slim install, its packages and
   set-up come), and "services" is written keeping each entry's settings (elements/scripts/needs.py);
4. a backend that answers or takes something registers it itself (a Share.accept in a backend, not in
   the pill), so it's there without the pill.
    python3 tests/services_test.py
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "elements", "scripts"))
import needs  # noqa: E402

bad = 0


def check(name, ok, detail=None):
    global bad
    print(("ok   " if ok else "FAIL ") + name + ("" if ok or detail is None else f": {detail}"))
    if not ok:
        bad += 1


# 1. the declarations
services = {}
for name in needs.pill_names():
    s = needs.pill_config(name).get("service")
    if not s:
        continue
    services[name] = s
    folder = os.path.join(ROOT, "pills", name)
    for b in s.get("backends", []):
        path = os.path.join(folder, b + ".qml")
        single = os.path.isfile(path) and re.search(r"^pragma Singleton", open(path, encoding="utf-8").read(), re.M)
        check(f"{name}: backend {b} is a singleton in its folder", bool(single))
    check(f"{name}: names its backends", bool(s.get("backends")))
    check(f"{name}: says what it gives (one sentence)", isinstance(s.get("gives"), str) and s["gives"].endswith("."), s.get("gives"))
check("some pills give background services", len(services) >= 5, sorted(services))

# 2. the docs' table
doc = open(os.path.join(ROOT, "docs", "reference", "config.md"), encoding="utf-8").read()
part = doc.split("## Background services", 1)[1].split("\n## ", 1)[0] if "## Background services" in doc else ""
rows = dict(re.findall(r"^\| `(\w+)` \| (.+?) \|$", part, re.M))
check("docs: the table lists the pills that have them", set(rows) == set(services),
      {"missing": sorted(set(services) - set(rows)), "extra": sorted(set(rows) - set(services))})
for name, s in services.items():
    want = s["gives"].rstrip(".").replace("ipc call capture …", "`ipc call capture …`").replace("ipc call alarm add 07:30", "`ipc call alarm add 07:30`")
    if name in rows:
        check(f"docs: {name}'s words are its own", rows[name].lower() == want.lower(), (rows[name], want))

# 3. counted as used; written keeping settings
config = {"bar": {"left": ["clock"]}, "services": ["weather", {"departures": {"stop": "x"}}, 7]}
check("used: on the bar and in services", needs.used_pills(config) == ["clock", "departures", "weather"], needs.used_pills(config))
check("service_pills: only those in services", needs.service_pills(config) == ["departures", "weather"])
out = needs.services_for(config, ["departures", "phone"])
check("services_for: settings kept, new by name, the rest out", out == [{"departures": {"stop": "x"}}, "phone"], out)
check("services_for: none left", needs.services_for(config, []) == [])
check("no services: nothing extra used", needs.used_pills({"bar": {"left": ["clock"]}}) == ["clock"])
# a pill's settings found and changed in "services" too (the pills' set-ups, ⚙)
import configtext  # noqa: E402
check("pill_settings: from services", configtext.pill_settings(config, "departures") == {"stop": "x"}
      and configtext.pill_settings(config, "weather") == {} and configtext.pill_settings(config, "phone") is None)
check("pill_settings: the bar's first", configtext.pill_settings({"bar": {"left": [{"weather": {"provider": "a"}}]},
                                                                  "services": [{"weather": {"provider": "b"}}]}, "weather") == {"provider": "a"})
text = '{\n    "bar": { "left": ["clock"] },\n    "services": ["weather", { "departures": { "stop": "x" } }]\n}\n'
out = configtext.set_pill(text, "weather", {"provider": "metno"})
check("set_pill: in services", configtext.loads(out)["services"][0] == {"weather": {"provider": "metno"}}, out)
check("inline: an empty object", configtext.inline({"departures": {}}) == '{ "departures": {} }')

# 4. receivers and answers in backends
for name, s in services.items():
    folder = os.path.join(ROOT, "pills", name)
    pill = os.path.join(folder, name[0].upper() + name[1:] + "Pill.qml")
    if os.path.isfile(pill):
        check(f"{name}: its pill registers nothing in Share (its backend does)",
              "Share.accept(" not in open(pill, encoding="utf-8").read())

print(f"{bad} failed" if bad else "services: ok")
sys.exit(1 if bad else 0)
