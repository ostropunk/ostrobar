#!/usr/bin/env python3
"""Switch Num Lock / Caps Lock from the bar, on the real keyboards.

    lockkeys.py check          {"num": true|false, "caps": true|false}: can the bar switch it here
    lockkeys.py toggle caps|num

How: the key press is written into each keyboard's own event device (/dev/input/eventN), so the
compositor sees it come from that keyboard. A virtual keyboard (uinput, wtype) can't do this: Hyprland
keeps a lock state per keyboard, and a virtual one only changes its own. Writing needs write access to
the keyboards, which the installer's opt-in gives (a udev rule: the group "ostrobar-keys" may write to
keyboards, never read them). Without it, check says false and the pills only show the state.

Caps Lock isn't offered when Hyprland's kb_options remap the key (caps:escape, ctrl:nocaps, …): a press
would then be that other key.

Every keyboard whose state isn't the new one gets a press, so several keyboards (a laptop's and a USB
one) end up alike. The new state is the opposite of the main keyboard's (Hyprland's "main").
"""
import json
import os
import re
import struct
import subprocess
import sys
import time

EV_SYN, EV_KEY = 0, 1
KEYCODE = {"caps": 58, "num": 69}
BUS_VIRTUAL = 0x06
# xkb options that make the Caps Lock key something else
CAPS_REMAPS = re.compile(r"^(caps:(?!shiftlock|capslock)|ctrl:(nocaps|swapcaps))")


def keyboards():
    """The physical keyboards with lock lights: [{name, dev}], from /proc/bus/input/devices."""
    out = []
    try:
        blocks = open("/proc/bus/input/devices").read().split("\n\n")
    except OSError:
        return out
    for b in blocks:
        bus = re.search(r"^I: Bus=([0-9a-f]+)", b, re.M)
        name = re.search(r'^N: Name="(.*)"', b, re.M)
        handlers = re.search(r"^H: Handlers=(.*)$", b, re.M)
        led = re.search(r"^B: LED=([0-9a-f ]+)$", b, re.M)
        if not (bus and name and handlers and led) or int(bus.group(1), 16) == BUS_VIRTUAL:
            continue
        ev = re.search(r"\bevent\d+\b", handlers.group(1))
        if "kbd" not in handlers.group(1).split() or not ev or int(led.group(1).split()[-1], 16) & 0b11 == 0:
            continue
        out.append({"name": name.group(1), "dev": "/dev/input/" + ev.group(0)})
    return out


def hypr(*args):
    try:
        return json.loads(subprocess.run(["hyprctl", "-j", *args], capture_output=True, text=True, timeout=3).stdout)
    except (OSError, ValueError, subprocess.SubprocessError):
        return None


def slug(name):
    """A device name as Hyprland writes it: lower case, spaces as dashes."""
    return name.lower().replace(" ", "-")


def caps_remapped():
    opt = hypr("getoption", "input:kb_options") or {}
    return any(CAPS_REMAPS.match(o.strip()) for o in str(opt.get("str", "")).split(",") if o.strip())


def check():
    writable = any(os.access(k["dev"], os.W_OK) for k in keyboards())
    return {"num": writable, "caps": writable and not caps_remapped()}


def press(dev, code):
    fd = os.open(dev, os.O_WRONLY)
    try:
        # a release first: the kernel drops a press of a key it thinks is still down (a release that
        # went missing), and ignores a release of one that isn't
        for value in (0, 1, 0):
            os.write(fd, struct.pack("llHHi", 0, 0, EV_KEY, code, value))
            os.write(fd, struct.pack("llHHi", 0, 0, EV_SYN, 0, 0))
            time.sleep(0.02)
    finally:
        os.close(fd)


def toggle(key):
    field = "capsLock" if key == "caps" else "numLock"
    hk = [k for k in (hypr("devices") or {}).get("keyboards", []) if field in k]
    main = next((k for k in hk if k.get("main")), hk[0] if hk else None)
    if main is None:
        return 1
    target = not main[field]
    devices = [k for k in keyboards() if os.access(k["dev"], os.W_OK)]
    pressed = set()
    for k in hk:
        if k[field] == target:
            continue
        # Hyprland's name, without the "-1", "-2" it adds to a second device of the same name
        want = re.sub(r"-\d+$", "", k["name"]) if k["name"] not in {slug(d["name"]) for d in devices} else k["name"]
        d = next((d for d in devices if slug(d["name"]) == want and d["dev"] not in pressed), None)
        if d:
            press(d["dev"], KEYCODE[key])
            pressed.add(d["dev"])
    return 0 if pressed else 1


def main():
    if len(sys.argv) >= 2 and sys.argv[1] == "check":
        print(json.dumps(check()))
        return 0
    if len(sys.argv) == 3 and sys.argv[1] == "toggle" and sys.argv[2] in KEYCODE:
        return toggle(sys.argv[2])
    print(__doc__.split("\n\n")[1], file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
