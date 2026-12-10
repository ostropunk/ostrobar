#!/usr/bin/env python3
"""pythonExample: a pill written in Python, as a template. In the bar: how full the fullest disk
is. Hover: each disk as a meter; a list of them to click (opens it in the file manager); a toggle
for what the bar shows (used or free); a slider for how full is too full; a button to check again.
How a Python pill works: docs/how-to/python-pill.md; the helper: elements/scripts/ostrobar.py.
"""
import shutil
import subprocess
import time

from ostrobar import Pill, bar, button, buttons, listing, row, separator, slider, text, toggle

pill = Pill()
mounts = pill.settings.get("mounts", ["/"])
full_at = pill.settings.get("warnAt", 0.85)
show_free = False           # the toggle: the bar shows the free space instead of how full


def update():
    used = []
    for m in mounts:
        try:
            u = shutil.disk_usage(m)
            used.append((m, u.used / u.total, u.free))
        except OSError:
            used.append((m, None, 0))
    known = [u for u in used if u[1] is not None]
    fullest = max((u[1] for u in known), default=0)
    least_free = min((u[2] for u in known), default=0)
    pill.show(
        text=f"{least_free / 1e9:.0f} GB" if show_free else f"{round(fullest * 100)}%",
        icon="\uf0a0",       # a Nerd Font glyph (or an icon name of the theme's: "folder")
        color="warning" if fullest >= full_at else "",
        card={
            "title": pill.t("pythonExample.disks"),           # pill.t: in the bar's language (languages/ here)
            "width": "XS",
            "items": [bar(m, f, pill.t("pythonExample.gb_free", gb=f"{free / 1e9:.0f}"), "warning" if f >= full_at else "")
                      if f is not None else text(pill.t("pythonExample.not_there", mount=m), "dim") for m, f, free in used]
                     + [separator(),
                        # rows with an action are clickable; more than `show` of them scroll
                        listing(*[row(m, pill.t("pythonExample.open"), icon="folder", action="open:" + m) for m in mounts], show=4),
                        separator(),
                        toggle(pill.t("pythonExample.free_space_in_the_bar"), show_free, "free", icon="folder"),
                        slider(pill.t("pythonExample.too_full_at"), round(full_at * 100), "warnAt", min=50, max=100, step=5,
                               text=f"{round(full_at * 100)}%"),
                        separator(),
                        text(pill.t("pythonExample.checked", time=time.strftime('%H:%M:%S')), "dim"),
                        buttons(button(pill.t("pythonExample.check_again"), "refresh", icon="refresh"))],
        })


@pill.on("refresh")
def refresh(event):
    update()


@pill.on("free")          # the toggle: event["value"] is its new state
def free(event):
    global show_free
    show_free = event["value"]
    update()


@pill.on("warnAt")        # the slider, let go: event["value"] is where it is (here only until a restart;
def warn_at(event):       # to keep it, a setting in config.json: { "pythonExample": { "warnAt": 0.9 } })
    global full_at
    full_at = event["value"] / 100
    update()


@pill.on("open")          # the card opened: fresh numbers
def opened(event):
    update()


def open_folder(event):
    subprocess.Popen(["xdg-open", event["action"].split(":", 1)[1]], start_new_session=True,
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


for m in mounts:
    pill.on("open:" + m)(open_folder)

pill.every(pill.settings.get("every", 60), update)
pill.run()
