#!/usr/bin/env python3
"""Your places, config's "location" (the bar's place) and "home", kept in the keyring instead of as plain
text in config.json. A place kept there reads "keyring" in config.json; without a keyring (none
running, secret-tool not installed) it stays in config.json as plain text, and the bar says so.

    load(config, key, wait=60)   the place { name, lat, lon }, or None (not set; or in a keyring
                                 nobody unlocked within `wait` seconds). "location": "home" → your home
    keep(key, place)             into the keyring: True; False: there's none to keep it in; None:
                                 it's locked and nobody unlocked it in time
    save(text, key, place)       config.json's text with the place: "keyring" when it's kept there,
                                 else the place itself

From the shell or QML:
    python3 -I elements/scripts/privateplace.py get KEY [WAIT]   the place as JSON; exit 1: none
    python3 -I elements/scripts/privateplace.py put KEY           the place as JSON from stdin; exit 1: no
                                                                  keyring, 3: locked (not unlocked in time)
    python3 -I elements/scripts/privateplace.py clear KEY

The keyring item: service "ostrobar-place", account the key ("location", "home").
"""
import json
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import secretservice  # noqa: E402

SERVICE = "ostrobar-place"
MARK = "keyring"
AT_HOME = "home"            # config "location": "home": the bar's place is your home (elements/Location.qml)
KEYS = ("location", "home")
LABELS = {"location": "ostrobar: the bar's place", "home": "ostrobar: your home"}


def valid(p):
    return (isinstance(p, dict) and isinstance(p.get("lat"), (int, float)) and isinstance(p.get("lon"), (int, float))
            and math.isfinite(p["lat"]) and math.isfinite(p["lon"]) and abs(p["lat"]) <= 90 and abs(p["lon"]) <= 180)


def clean(p):
    return {"name": str(p.get("name") or "")[:200], "lat": round(float(p["lat"]), 6), "lon": round(float(p["lon"]), 6)}


def load(config, key, wait=60):
    v = (config or {}).get(key)
    if key == "location" and v == AT_HOME:
        return load(config, "home", wait)
    if v == MARK:
        s = secretservice.secret(SERVICE, key, wait)
        try:
            p = json.loads(s) if s else None
        except ValueError:
            return None
        return clean(p) if valid(p) else None
    return clean(v) if valid(v) else None


def keep(key, place):
    if not valid(place):
        return False
    return secretservice.store(SERVICE, key, LABELS.get(key, "ostrobar: " + key),
                                                json.dumps(clean(place), ensure_ascii=False))


def save(text, key, place):
    import configtext                                   # noqa: E402  (here, on the path above)
    value = json.dumps(MARK) if keep(key, place) else configtext.inline(clean(place))
    return configtext.set_key(text, key, value)


def main(argv):
    if len(argv) >= 2 and argv[0] == "get" and argv[1] in KEYS:
        s = secretservice.secret(SERVICE, argv[1], float(argv[2]) if len(argv) > 2 else 60)
        try:
            p = json.loads(s) if s else None
        except ValueError:
            p = None
        if not valid(p):
            return 1
        sys.stdout.write(json.dumps(clean(p), ensure_ascii=False) + "\n")
        return 0
    if len(argv) >= 2 and argv[0] == "put" and argv[1] in KEYS:
        try:
            p = json.loads(sys.stdin.read())
        except ValueError:
            return 1
        r = keep(argv[1], p)
        return 0 if r else 3 if r is None else 1
    if len(argv) >= 2 and argv[0] == "clear" and argv[1] in KEYS:
        return 0 if secretservice.clear(SERVICE, argv[1]) else 1
    sys.stderr.write(__doc__.split("\n\n")[2] + "\n")
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
