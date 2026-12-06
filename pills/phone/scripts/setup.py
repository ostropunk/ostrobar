#!/usr/bin/env python3
"""Sets up the phone pill: which phone, paired through KDE Connect. commands/install.py runs it
(PhoneConfig.json's "setup"); it can run by itself too:  python3 pills/phone/scripts/setup.py [--dry-run]

1. KDE Connect's daemon (kdeconnectd) answering on the session bus.
2. A paired phone: if there's none, what the phone needs, and pairing one that's reachable
   (the phone shows the request; both show the same key).
3. The phone the pill uses: with one paired phone nothing needs choosing (the pill takes the first
   one); with several, the one chosen is written into config.json as the pill's "device".
4. What the phone lets through: battery, ring, files, clipboard, SMS, contacts. A part that's
   missing is switched on in the KDE Connect app on the phone (and its Android permission given).
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(os.environ.get("OSTROBAR_DIR") or Path(__file__).resolve().parents[3]) / "elements" / "scripts"))
import configtext  # noqa: E402
from lang import answer, ask, tr  # noqa: E402

BUS = "org.kde.kdeconnect"
DEVICE = "org.kde.kdeconnect.device"
# The plugins the pill uses → what it's for (the names the KDE Connect app shows)
PARTS = {
    "kdeconnect_battery": tr("battery (Battery report)"),
    "kdeconnect_findmyphone": tr("ringing it (Ring my phone)"),
    "kdeconnect_share": tr("sending it files (Share and receive)"),
    "kdeconnect_clipboard": tr("the clipboard (Clipboard sync)"),
    "kdeconnect_sms": tr("SMS (SMS; Android permission: SMS)"),
    "kdeconnect_contacts": tr("names in SMS (Contacts synchronizer; Android permission: Contacts)"),
}


def busctl(*args):
    """busctl --user -j …: the reply's data, or None."""
    r = subprocess.run(["busctl", "--user", "-j", *args], capture_output=True, text=True, timeout=15)
    if r.returncode != 0 or not r.stdout.strip():
        return None
    return json.loads(r.stdout).get("data")


def prop(dev, name):
    return busctl("get-property", BUS, f"/modules/kdeconnect/devices/{dev}", DEVICE, name)


def devices(paired):
    """[{id, name, type, paired, reachable}] that kdeconnectd knows (paired ones, or all)."""
    data = busctl("call", BUS, "/modules/kdeconnect", "org.kde.kdeconnect.daemon", "devices", "bb", "false",
                  "true" if paired else "false")
    if data is None:
        return None
    return [{"id": d, "name": prop(d, "name") or d, "type": prop(d, "type") or "", "paired": bool(prop(d, "isPaired")),
             "reachable": bool(prop(d, "isReachable"))} for d in data[0]]


def label(d):
    return f"{d['name']} ({d['type'] or tr('device')}, {tr('reachable') if d['reachable'] else tr('not reachable now')})  {d['id']}"


def pair(dry):
    """No paired phone: what to do, and pairing one that's reachable. The paired device, or None."""
    print("\n" + tr("No phone is paired yet. What it takes:"))
    print("  - " + tr("the KDE Connect app on the phone (F-Droid or Google Play), opened once"))
    print("  - " + tr("on the same network as this computer (or a VPN between them)"))
    for fw, cmd in (("ufw", "sudo ufw allow 1714:1764/udp; sudo ufw allow 1714:1764/tcp"),
                    ("firewalld", "sudo firewall-cmd --permanent --add-service=kdeconnect; sudo firewall-cmd --reload")):
        if subprocess.run(["systemctl", "is-active", "--quiet", fw]).returncode == 0:
            print("  - " + tr("%1 runs here: let KDE Connect through (ports 1714–1764):", fw))
            print(f"      {cmd}")
    subprocess.run(["kdeconnect-cli", "--refresh"], capture_output=True)
    print("\n" + tr("Looking for devices …"))
    time.sleep(4)
    found = [d for d in devices(False) or [] if d["reachable"] and not d["paired"]]
    if not found:
        print(tr("None to pair with. Open the app on the phone and run this again."))
        return None
    for i, d in enumerate(found, 1):
        print(f"  {i}  {label(d)}")
    a = answer(tr("Pair with which (a number, Enter = none)"))
    if not (a.isdigit() and 1 <= int(a) <= len(found)):
        return None
    d = found[int(a) - 1]
    if dry:
        print(tr("(dry run: no pairing asked for)"))
        return None
    path = f"/modules/kdeconnect/devices/{d['id']}"
    busctl("call", BUS, path, DEVICE, "requestPairing")
    key = prop(d["id"], "verificationKey")
    print(tr("Accept it on the phone; it shows the key %1, the same as here. Waiting a minute …", key) if key
          else tr("Accept it on the phone. Waiting a minute …"))
    for _ in range(60):
        time.sleep(1)
        if prop(d["id"], "isPaired"):
            print(tr("Paired."))
            d["paired"] = True
            return d
    busctl("call", BUS, path, DEVICE, "cancelPairing")
    print(tr("Not accepted in time; run this again to try once more."))
    return None


def choose(phones, current):
    print("\n" + tr("The paired devices:"))
    for i, d in enumerate(phones, 1):
        print(f"  {i} {'→' if d['id'] == current else ' '} {label(d)}")
    while True:
        a = answer(tr("Which one should the pill use (a number, Enter = keep the marked one)") if current
                   else tr("Which one should the pill use (a number)"))
        if not a and current:
            return current
        if a.isdigit() and 1 <= int(a) <= len(phones):
            return phones[int(a) - 1]["id"]


def check_parts(d):
    if not d["reachable"]:
        print("\n" + tr("%1 isn't reachable now, so what it lets through can't be checked (open the app on it).", d['name']))
        return
    loaded = set((busctl("call", BUS, f"/modules/kdeconnect/devices/{d['id']}", DEVICE, "loadedPlugins") or [[]])[0])
    missing = [what for plugin, what in PARTS.items() if plugin not in loaded]
    if not missing:
        print("\n" + tr("%1 lets everything the pill uses through.", d['name']))
        return
    print("\n" + tr("On %1, these are off (KDE Connect app → the computer → Plugin settings):", d['name']))
    for what in missing:
        print(f"  - {what}")
    print(tr("The rest of the pill works without them."))


def status():
    """The paired phone, or None (no KDE Connect, its daemon not answering, nothing paired)."""
    if not shutil.which("busctl"):
        return None
    paired = devices(True)
    if not paired:
        return None
    phone = next((d for d in paired if d["type"] == "phone"), paired[0])
    return tr("%1 paired", phone['name']) + (" " + tr("(and %1 more)", len(paired) - 1) if len(paired) > 1 else "")


def main():
    ap = argparse.ArgumentParser(description="Set up the phone pill")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--status", action="store_true", help="say whether it's set up (exit 0) or not (1), change nothing")
    opts = ap.parse_args()
    if opts.status:
        line = status()
        print(line or tr("not set up yet"))
        return 0 if line else 1
    dry = opts.dry_run
    print(tr("Phone: the phone KDE Connect pairs with."))

    if not shutil.which("kdeconnect-cli") or not shutil.which("busctl"):
        print(tr("KDE Connect isn't installed: pacman -S kdeconnect, then run this again."))
        return 1
    paired = devices(True)
    if paired is None and not (os.environ.get("WAYLAND_DISPLAY") or os.environ.get("DISPLAY")):
        # KDE Connect needs the desktop: it starts with it (on the bus, when the phone pill asks), not on a
        # text console, where the installer often runs before the first login
        print(tr("KDE Connect starts with your desktop, so the phone is paired from there: log in to Hyprland, then run"))
        me = Path(__file__).resolve()
        print("  python3 " + ("~/" + str(me.relative_to(Path.home())) if me.is_relative_to(Path.home()) else str(me)))
        return 1
    if paired is None:
        # in the desktop but not running: started here, and given a moment
        print(tr("Starting KDE Connect (kdeconnectd) …"))
        if not dry:
            subprocess.Popen(["kdeconnectd"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
            for _ in range(20):
                time.sleep(0.5)
                paired = devices(True)
                if paired is not None:
                    break
        if paired is None:
            print(tr("KDE Connect's daemon doesn't answer. Start it (kdeconnectd, or at every login in hyprland.lua:"))
            print("  " + tr("%1) and run this again.", 'hl.exec_cmd("kdeconnectd")'))
            return 1

    text = configtext.read()
    current = configtext.pill_settings(configtext.merged(text), "phone")
    if current is None:
        print(tr("(The phone pill isn't on the bar or running as a background service, so nothing is written into config.json; ./install.sh puts it on.)"))
    setting = (current or {}).get("device", "")

    phones = [d for d in paired if d["type"] == "phone"]
    if not paired:
        d = pair(dry)
        if not d:
            return 1
        paired, phones = [d], [d] if d["type"] == "phone" else []

    known = {d["id"]: d for d in paired}
    if setting and setting not in known:
        print("\n" + tr("config.json names the device %1, which isn't paired (any more).", setting))
    if len(phones) == 1 and len(paired) == 1 and setting in ("", phones[0]["id"]):
        device = phones[0]["id"]
        print("\n" + tr("The phone: %1", label(phones[0])))
        if setting:
            print(tr("(config.json names it; with only one paired phone that's not needed, but does no harm.)"))
    elif not phones and not setting:
        # a tablet or the like: the pill only picks a phone by itself, so it has to be named
        device = choose(paired, "")
    else:
        device = choose(paired, setting if setting in known else "")

    # what the pill would take by itself needn't be named: "device" only for another one
    wanted = None if phones and device == phones[0]["id"] else device
    if current is not None and wanted != (setting or None):
        configtext.write(text, configtext.set_pill(text, "phone", {"device": wanted}), dry, lambda q: ask(q))
    check_parts(known[device])
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        print()
        sys.exit(130)
