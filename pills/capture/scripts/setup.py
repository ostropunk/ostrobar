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
import secretservice  # noqa: E402  (the keyring: elements/scripts/secretservice.py)
from language import answer, ask, tr  # noqa: E402  (the bar's language, elements/scripts/language.py)

SECRET = ["service", "ostrobar-stream", "account", "default"]
# where to find the address and key, for the services most people stream to
SERVICES = {
    "twitch": ("rtmp://live.twitch.tv/app/", tr("capture.twitch_creator_dashboard_settings_stream_the")),
    "youtube": ("rtmp://a.rtmp.youtube.com/live2/", tr("capture.youtube_studio_go_live_stream_the")),
}


def stored():
    return secretservice.secret(SECRET[1], SECRET[3]) or ""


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
        print(tr("capture.streams_to", server=server(have)) if have else tr("capture.not_set_up_yet"))
        return 0 if have else 1
    if opts.forget:
        if have and not opts.dry_run:
            subprocess.run(["secret-tool", "clear", *SECRET])
        print(tr("capture.the_streaming_address_is_gone") if have else tr("capture.there_was_no_streaming_address"))
        return 0

    print(tr("capture.live_streaming_from_the_capture_pill"))
    if not needs.secret_service():
        print(tr("capture.no_secret_service_is_running_so"))
        print("  " + tr("capture.keepassxc_tools_settings_secret_service_integration"))
        print("    " + tr("capture.settings_secret_service_integration_the_group"))
        print("  " + tr("capture.gnome_keyring_pacman_s_gnome_keyring"))
        print(tr("capture.then_run_this_again"))
        return 1
    if have:
        print(tr("capture.it_streams_to_now", server=server(have)))
        if not ask(tr("capture.change_it"), default=False):
            return 0
    elif not ask(tr("capture.set_up_streaming_now"), default=False):
        print(tr("capture.later", py="python3 ~/.config/quickshell/ostrobar/pills/capture/scripts/setup.py"))
        return 0

    print()
    for name, (_, where) in SERVICES.items():
        print("  " + where)
    which = answer("\n" + tr("capture.twitch_youtube_or_another_t_y"), "t").lower()[:1]
    if which in ("t", "y"):
        base = SERVICES["twitch" if which == "t" else "youtube"][0]
        key = getpass.getpass(tr("capture.the_stream_key_not_shown")).strip()
        url = base + key if key else ""
    else:
        print(tr("capture.the_whole_address_rtmp_or_rtmps"))
        url = getpass.getpass(tr("capture.the_address_not_shown")).strip()
    if not valid(url):
        print(tr("capture.that_isn_t_an_rtmp_address"))
        return 1
    if opts.dry_run:
        print(tr("capture.dry_run_not_kept"))
        return 0
    r = subprocess.run(["secret-tool", "store", "--label=ostrobar: the stream address", *SECRET],
                       input=url, text=True, capture_output=True)
    if r.returncode != 0:
        print(tr("capture.the_secret_service_didn_t_take", strip=r.stderr.strip() or "?"))
        return 1
    print(tr("capture.kept_the_capture_pill_streams_to", server=server(url)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
