#!/usr/bin/env python3
"""Sets up live streaming for the capture pill: the address to stream to. commands/install.py runs it
(CaptureConfig.json's "setup"); it can run by itself too:  python3 pills/capture/scripts/setup.py

Streaming services give an RTMP address and a stream key (Twitch: Creator Dashboard → Settings →
Stream; YouTube: Studio → Go live → Stream). The two together, rtmp(s)://server/app/KEY, are what the
pill streams to. The key lets anyone stream as you: it's typed here (not shown) and kept only in the
Secret Service (secret-tool store … service ostrobar-stream account default), never in a file or
config.json, and never printed.

    setup.py            ask (streaming is optional: Enter skips it)
    setup.py --status   say whether an address is kept (its server, not the key), exit 0 / 1
    setup.py --forget   take the kept address away
"""
import argparse
import getpass
import os
import shutil
import subprocess
import sys
from pathlib import Path
from urllib.parse import urlparse

sys.path.insert(0, str(Path(os.environ.get("OSTROBAR_DIR") or Path(__file__).resolve().parents[3]) / "elements" / "scripts"))
import needs  # noqa: E402  (what's there: secret_service)
from lang import answer, ask, tr  # noqa: E402  (the bar's language, elements/scripts/lang.py)

SECRET = ["service", "ostrobar-stream", "account", "default"]
# where to find the address and key, for the services most people stream to
SERVICES = {
    "twitch": ("rtmp://live.twitch.tv/app/", tr("Twitch: Creator Dashboard → Settings → Stream: the primary stream key")),
    "youtube": ("rtmp://a.rtmp.youtube.com/live2/", tr("YouTube: Studio → Go live → Stream: the stream key")),
}


def stored():
    if not shutil.which("secret-tool"):
        return ""
    r = subprocess.run(["secret-tool", "lookup", *SECRET], capture_output=True, text=True)
    return r.stdout.strip() if r.returncode == 0 else ""


def server(url):
    """What can be said of an address: its scheme and host, not the key."""
    u = urlparse(url)
    return f"{u.scheme}://{u.hostname}" if u.hostname else "?"


def valid(url):
    u = urlparse(url)
    return u.scheme in ("rtmp", "rtmps") and bool(u.hostname) and len(u.path.strip("/")) > 0


def main():
    ap = argparse.ArgumentParser(description="Set up live streaming for the capture pill")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--status", action="store_true", help="say whether an address is kept (exit 0) or not (1)")
    ap.add_argument("--forget", action="store_true", help="take the kept address away")
    opts = ap.parse_args()
    have = stored()
    if opts.status:
        print(tr("streams to %1", server(have)) if have else tr("not set up yet"))
        return 0 if have else 1
    if opts.forget:
        if have and not opts.dry_run:
            subprocess.run(["secret-tool", "clear", *SECRET])
        print(tr("The streaming address is gone.") if have else tr("There was no streaming address."))
        return 0

    print(tr("Live streaming from the capture pill: where to stream to (optional)."))
    if not needs.secret_service():
        print(tr("No Secret Service is running, so there's nowhere to keep the stream key. One of:"))
        print("  " + tr("KeePassXC: Tools → Settings → Secret Service Integration, on; then in the database's"))
        print("    " + tr("settings, Secret Service Integration: the group to share (it must stay unlocked)"))
        print("  " + tr("GNOME Keyring: pacman -S gnome-keyring (it starts when asked)"))
        print(tr("Then run this again."))
        return 1
    if have:
        print(tr("It streams to %1 now.", server(have)))
        if not ask(tr("Change it?"), default=False):
            return 0
    elif not ask(tr("Set up streaming now?"), default=False):
        print(tr("Later: %1", "python3 ~/.config/quickshell/ostrobar/pills/capture/scripts/setup.py"))
        return 0

    print()
    for name, (_, where) in SERVICES.items():
        print("  " + where)
    which = answer("\n" + tr("Twitch, YouTube or another (t / y / o)"), "t").lower()[:1]
    if which in ("t", "y"):
        base = SERVICES["twitch" if which == "t" else "youtube"][0]
        key = getpass.getpass(tr("The stream key (not shown): ")).strip()
        url = base + key if key else ""
    else:
        print(tr("The whole address, rtmp:// or rtmps://, with the key at its end."))
        url = getpass.getpass(tr("The address (not shown): ")).strip()
    if not valid(url):
        print(tr("That isn't an RTMP address with a key (rtmp(s)://server/app/key): nothing kept."))
        return 1
    if opts.dry_run:
        print(tr("(dry run: not kept)"))
        return 0
    r = subprocess.run(["secret-tool", "store", "--label=ostrobar: the stream address", *SECRET],
                       input=url, text=True, capture_output=True)
    if r.returncode != 0:
        print(tr("The Secret Service didn't take it: %1", r.stderr.strip() or "?"))
        return 1
    print(tr("Kept. The capture pill streams to %1 (Super+Alt+L, or Go live in its card).", server(url)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
