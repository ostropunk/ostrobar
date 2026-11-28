#!/usr/bin/env python3
"""Pick files to attach: the desktop portal's file chooser (the same dialog other apps use,
in the GTK theme), or zenity when no portal answers.

    pickfiles.py [--title TITLE]

Prints one JSON line per chosen file, {"path", "name", "size"}, and nothing if cancelled.
"""
import argparse
import json
import os
import subprocess
import sys
from urllib.parse import unquote, urlparse


def portal(title):
    """[paths], or None when there is no portal to ask"""
    try:
        from gi.repository import Gio, GLib
        bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    except Exception:
        return None
    # the portal answers with a Response signal on a request object whose path we can know
    # in advance (from our bus name and a token), so we listen before asking
    token = f"ostrobar{os.getpid()}"
    sender = bus.get_unique_name()[1:].replace(".", "_")
    handle = f"/org/freedesktop/portal/desktop/request/{sender}/{token}"
    loop = GLib.MainLoop()
    result = {}

    def on_response(_conn, _sender, _path, _iface, _signal, params):
        code, res = params.unpack()
        result["code"] = code              # 0 chosen, 1 cancelled, 2 failed
        result["uris"] = res.get("uris", [])
        loop.quit()

    bus.signal_subscribe("org.freedesktop.portal.Desktop", "org.freedesktop.portal.Request", "Response",
                         handle, None, Gio.DBusSignalFlags.NONE, on_response)
    opts = {"handle_token": GLib.Variant("s", token), "multiple": GLib.Variant("b", True),
            "modal": GLib.Variant("b", True)}
    try:
        bus.call_sync("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop",
                      "org.freedesktop.portal.FileChooser", "OpenFile",
                      GLib.Variant("(ssa{sv})", ("", title, opts)), GLib.VariantType("(o)"),
                      Gio.DBusCallFlags.NONE, 10000, None)
    except GLib.Error as e:
        print("portal:", e.message, file=sys.stderr)
        return None
    loop.run()
    if result.get("code") == 2:
        return None
    return [unquote(urlparse(u).path) for u in result.get("uris", []) if u.startswith("file://")]


def zenity(title):
    try:
        r = subprocess.run(["zenity", "--file-selection", "--multiple", "--separator=\n", "--title", title],
                           capture_output=True, text=True)
    except FileNotFoundError:
        sys.exit("no file picker: neither a desktop portal nor zenity")
    return [p for p in r.stdout.splitlines() if p]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--title", default="Attach files")
    title = ap.parse_args().title
    paths = portal(title)
    if paths is None:
        paths = zenity(title)
    for p in paths:
        if os.path.isfile(p):
            print(json.dumps({"path": p, "name": os.path.basename(p), "size": os.path.getsize(p)}), flush=True)


if __name__ == "__main__":
    main()
