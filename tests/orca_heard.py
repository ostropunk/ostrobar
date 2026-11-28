#!/usr/bin/env python3
"""What Orca says about the bar while a command runs: a screen reader test without listening.

    python3 -I tests/orca_heard.py [--app NAME] -- <command …>
    e.g.  … -- qs ipc -p ~/.config/quickshell/ostrobar call bar navKey right

Restarts Orca (`orca --replace`, through Hyprland) with its debug output going into a pipe, runs
the command, then restarts Orca plain again (or stops it, if it wasn't running before). Prints one line per thing Orca said.

**Privacy**: Orca's debug output has everything, including every key typed in any app (a password
in KeePassXC too). Nothing of it reaches the disk: the pipe is read in memory here, and only what
Orca says while handling an object event from the bar (quickshell) is kept; key presses (and the
key echo said with them) and texts of one or two characters never are. Not covered: text typed
into the bar's own fields while it runs could be read back as part of the bar's events. So:
don't type anywhere while it runs.
--app NAME: what Orca says for another app instead (its name as Orca logs it, e.g. kgx for GNOME
Console: the installer's questions). Only in a test machine: in a terminal that's what it prints.
Needs Orca, and the bar started with a screen reader there (or QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1).
"""
import os
import re
import subprocess
import sys
import tempfile
import threading
import time

if "--" not in sys.argv:
    sys.exit(__doc__)
cmd = sys.argv[sys.argv.index("--") + 1:]
APP = sys.argv[sys.argv.index("--app") + 1] if "--app" in sys.argv[:sys.argv.index("--")] else "quickshell"

deq = re.compile(r"Dequeued \S+ for .* in (\S+) \(")
speech = re.compile(r"^\S+ - SPEECH OUTPUT: '(.*)'\{")
heard = []


def listen(fifo):
    app = None
    with open(fifo, encoding="utf-8", errors="replace") as src:
        for line in src:
            m = deq.search(line)
            if m:
                app = m.group(1)
                continue
            # a key press (Orca's "vvvvv PROCESS/HANDLE KEY_…" blocks, its key echo inside), the end of
            # an event, or anything about the keyboard: nothing kept until the bar's next event
            up = line.upper()
            if ("FINISHED" in line or "VVVVV PROCESS" in up or "VVVVV HANDLE" in up
                    or "KEY_PRESSED" in up or "KEY_RELEASED" in up or ("KEYBOARD" in up and "EVENT" in up)):
                app = None
                continue
            if app != APP:
                continue
            s = speech.search(line)
            if s and len(s.group(1).strip()) > 2:
                heard.append(s.group(1))


def orca(args):
    subprocess.run(["hyprctl", "eval", f'hl.exec_cmd("orca --replace{args}")'], stdout=subprocess.DEVNULL)


was_running = subprocess.run(["pgrep", "-x", "orca"], stdout=subprocess.DEVNULL).returncode == 0

with tempfile.TemporaryDirectory() as d:
    fifo = os.path.join(d, "orca.fifo")
    os.mkfifo(fifo, 0o600)
    t = threading.Thread(target=listen, args=(fifo,), daemon=True)
    t.start()
    orca(f" --debug-file {fifo}")
    time.sleep(6)                       # Orca starting up, and finding the bar
    try:
        subprocess.run(cmd)
        time.sleep(1.5)                 # the last things said
    finally:
        if was_running:
            orca("")                    # plain again: nothing logged from here on
        else:
            subprocess.run(["pkill", "-x", "orca"])
        t.join(timeout=10)
print("\n".join(heard))
