#!/usr/bin/env python3
"""Sets up the atlas (map) pill's two links to the rest of the computer. commands/install.py runs it
(AtlasConfig.json's "setup"); it runs by itself too:

    python3 pills/atlas/scripts/setup.py [--dry-run]    ask about each
    python3 pills/atlas/scripts/setup.py --status       what's set up (exit 0 if the map takes geo: links)
    python3 pills/atlas/scripts/setup.py --undo         both taken back

1. geo: links (a place, RFC 5870): the map as the computer's handler for them, the standard way (a
   .desktop file with MimeType=x-scheme-handler/geo, made the default with xdg-mime). Then a place
   opened anywhere lands in the map: a link in a browser or a mail, and what your phone shares through
   KDE Connect (it opens what it gets with the default handler). The one there before is kept and
   put back by --undo.
2. Where am I: geoclue, the system's location service, from the Wi-Fi networks around (no Wi-Fi, no
   GPS: a desktop can't be found, and the map uses the bar's own place, config "location"). It answers
   only the apps its config allows: one entry for ostrobar in /etc/geoclue/geoclue.conf (with sudo,
   shown first; --undo takes it out).
"""
import argparse
import json
import os
import pathlib
import shutil
import subprocess
import sys

BAR = pathlib.Path(os.environ.get("OSTROBAR_DIR") or pathlib.Path(__file__).resolve().parents[3])
sys.path.insert(0, str(BAR / "elements" / "scripts"))
from lang import ask, tr  # noqa: E402  (the bar's language, elements/scripts/lang.py)

APPS = pathlib.Path(os.environ.get("XDG_DATA_HOME") or pathlib.Path.home() / ".local/share") / "applications"
DESKTOP = APPS / "ostrobar-atlas.desktop"
STATE = pathlib.Path(os.environ.get("XDG_STATE_HOME") or pathlib.Path.home() / ".local/state") / "ostrobar" / "atlas-setup.json"
GEOCLUE = pathlib.Path("/etc/geoclue/geoclue.conf")
ENTRY = "[ostrobar]\nallowed=true\nsystem=false\nusers=\n"


def run(cmd, dry, **kw):
    print("  $ " + " ".join(cmd))
    return True if dry else subprocess.run(cmd, **kw).returncode == 0


def handler():
    r = subprocess.run(["xdg-mime", "query", "default", "x-scheme-handler/geo"], capture_output=True, text=True)
    return r.stdout.strip()


def state():
    try:
        return json.loads(STATE.read_text())
    except (OSError, ValueError):
        return {}


def save(d):
    STATE.parent.mkdir(parents=True, exist_ok=True)
    STATE.write_text(json.dumps(d))


def has_wifi():
    r = subprocess.run(["nmcli", "-t", "-f", "TYPE", "device"], capture_output=True, text=True) if shutil.which("nmcli") else None
    if r and r.returncode == 0:
        return "wifi" in r.stdout.split()
    return any(p.name.startswith("wl") for p in pathlib.Path("/sys/class/net").iterdir())


def geoclue_allowed():
    try:
        return "[ostrobar]" in GEOCLUE.read_text()
    except OSError:
        return False


def setup_handler(dry):
    now = handler()
    if now == DESKTOP.name:
        print("  ✓ " + tr("geo: links open in the map."))
        return
    print("\n" + tr("geo: links (a place): now they open with %1.", now or tr("nothing")))
    print(tr("The map can take them: a place opened anywhere (a browser, a mail, what your phone shares through KDE Connect) shows there."))
    if not ask(tr("Make the map open geo: links?")):
        return
    cmd = str(BAR / "commands" / "ostrobar")
    text = ("[Desktop Entry]\nType=Application\nName=ostrobar map\nNoDisplay=true\n"
            f"Exec={cmd} atlas open %u\nMimeType=x-scheme-handler/geo;\n")
    print(f"  {DESKTOP}:\n" + "".join("    " + l + "\n" for l in text.splitlines()))
    if not dry:
        APPS.mkdir(parents=True, exist_ok=True)
        DESKTOP.write_text(text)
        save({**state(), "before": now})
    run(["xdg-mime", "default", DESKTOP.name, "x-scheme-handler/geo"], dry)


def setup_geoclue(dry):
    if not shutil.which("/usr/lib/geoclue") and not pathlib.Path("/usr/lib/geoclue").exists():
        print("\n" + tr("Where am I: geoclue isn't installed (sudo pacman -S geoclue); the map uses the bar's place."))
        return
    if not has_wifi():
        print("\n" + tr("Where am I: this computer has no Wi-Fi, which geoclue finds a place from: the map uses the bar's place (config \"location\")."))
        return
    if geoclue_allowed():
        print("  ✓ " + tr("geoclue answers the bar."))
        return
    print("\n" + tr("Where am I: geoclue answers only the apps its config allows. This goes into %1 (with sudo):", GEOCLUE))
    print("".join("    " + l + "\n" for l in ENTRY.splitlines()))
    if ask(tr("Add it?")):
        if run(["sudo", "sh", "-c", f'printf "\\n%s" "$1" >> {GEOCLUE}', "sh", ENTRY], dry) and not dry:
            save({**state(), "geoclue": True})


def undo(dry):
    s = state()
    if handler() == DESKTOP.name:
        before = s.get("before", "")
        if before:
            run(["xdg-mime", "default", before, "x-scheme-handler/geo"], dry)
        print("  " + tr("geo: links: back to %1.", before or tr("none")))
    if DESKTOP.exists() and not dry:
        DESKTOP.unlink()
    if s.get("geoclue") and geoclue_allowed():
        run(["sudo", "python3", "-c", "import sys,re,pathlib; p=pathlib.Path(sys.argv[1]); "
             "p.write_text(re.sub(r'\\n?\\[ostrobar\\]\\nallowed=true\\nsystem=false\\nusers=\\n?', '\\n', p.read_text()))", str(GEOCLUE)], dry)
    if not dry:
        STATE.unlink(missing_ok=True)


def main():
    ap = argparse.ArgumentParser(description="Set up the atlas (map) pill's links to the computer")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--status", action="store_true")
    ap.add_argument("--undo", action="store_true")
    a = ap.parse_args()
    if a.status:
        ok = handler() == DESKTOP.name
        print(tr("geo: links open in the map") if ok else tr("not set up yet"))
        return 0 if ok else 1
    if a.undo:
        undo(a.dry_run)
        return 0
    print(tr("The map: geo: links, and where am I."))
    setup_handler(a.dry_run)
    setup_geoclue(a.dry_run)
    return 0


if __name__ == "__main__":
    sys.exit(main())
