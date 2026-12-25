#!/usr/bin/env python3
"""An example of a pill in Python, to copy and change.

On the bar, it shows how full the fullest disk is. The card has a meter for each disk, a list that opens
a disk in the file manager, a switch between used and free space, a slider for how full is too full, and
a button that checks again. It uses the library python/ostrobar.py.
"""
import shutil

from ostrobar import Pill, button, buttons, listing, meter, row, separator, slider, text, toggle

pill = Pill()
mounts = pill.settings.get("mounts", ["/"])
full_at = pill.settings.get("warnAt", 0.85)
show_free = False           # set by the toggle: show the free space on the bar, and not how full the disk is


def update():
    disks = []                   # the folder, how full its disk is from 0 to 1, and its free bytes
    for mount in mounts:
        try:
            usage = shutil.disk_usage(mount)
            disks.append((mount, usage.used / usage.total, usage.free))
        except OSError:
            disks.append((mount, None, 0))
    fullest = max((fullness for _, fullness, _ in disks if fullness is not None), default=0)
    least_free = min((free_bytes for _, fullness, free_bytes in disks if fullness is not None), default=0)
    pill.show(
        text=f"{least_free / 1e9:.0f} GB" if show_free else pill.percent(fullest),
        icon="\uf0a0",       # a character from the icon font, or the name of a theme icon such as "folder"
        color="warning" if fullest >= full_at else "",
        card={
            "title": pill.t("pythonExample.disks"),           # pill.t finds the text in languages/, in the bar's language
            "width": "XS",
            "items": [meter(mount, fullness, pill.t("pythonExample.gb_free", gb=f"{free_bytes / 1e9:.0f}"),
                            "warning" if fullness >= full_at else "")
                      if fullness is not None else text(pill.t("pythonExample.not_there", mount=mount), "dim")
                      for mount, fullness, free_bytes in disks]
                     + [separator(),
                        # A row with an action can be pressed. The list scrolls if there are more than `rows`.
                        listing(*[row(mount, pill.t("pythonExample.open"), icon="folder", action="open:" + mount)
                                  for mount in mounts], rows=4),
                        separator(),
                        toggle(pill.t("pythonExample.free_space_in_the_bar"), show_free, "free", icon="folder"),
                        slider(pill.t("pythonExample.too_full_at"), round(full_at * 100), "warnAt", min=50, max=100, step=5,
                               text=pill.percent(full_at)),
                        separator(),
                        text(pill.t("pythonExample.checked", time=pill.time()), "dim"),
                        buttons(button(pill.t("pythonExample.check_again"), "refresh", icon="refresh"))],
        })


@pill.on("refresh")
def refresh(event):
    update()


@pill.on("free")          # the toggle's new state is in event["value"]
def free(event):
    global show_free
    show_free = event["value"]
    update()


@pill.on("warnAt")        # the slider's new value is in event["value"]. It is forgotten at a restart.
def warn_at(event):       # A setting in config.json would last: { "pythonExample": { "warnAt": 0.9 } }
    global full_at
    full_at = event["value"] / 100
    update()


@pill.on("open")          # the card has opened, so read the disks again
def opened(event):
    update()


def open_folder(event):
    pill.start(["xdg-open", event["action"].split(":", 1)[1]])     # pill.start, not subprocess, so that the app stays open without the pill


for mount in mounts:
    pill.on("open:" + mount)(open_folder)

pill.every(pill.settings.get("updateEverySeconds", 60), update)
pill.run()
