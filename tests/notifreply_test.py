#!/usr/bin/env python3
"""The notification's quick reply by pasting (pills/notification/scripts/notif-helper.py reply) puts
the clipboard back as it was: a copied picture as that picture (it was read as text, found none and
cleared the clipboard), copied files as files, text as text, a password manager's copy marked
secret again, an empty one empty. And the reply's text is read from stdin: the bar doesn't start it with
the text as an argument, nor does it start anything that way (anyone on the computer can read a
command line). The phone card's text messages the same way (Phone.qml → phone.py reply / send).

Against stand-ins for wl-paste, wl-copy and hyprctl (a folder put first on PATH), which record
every call. No display needed.
    python3 tests/notifreply_test.py      (exit 1 on a failure)
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HELPER = ROOT / "pills" / "notification" / "scripts" / "notif-helper.py"
REPLY = "hemligt svar 42"

FAKES = {
    # the clipboard: $CLIP/types (one a line) and $CLIP/<type with / → _> for each type's bytes
    "wl-paste": r'''#!/bin/sh
echo "wl-paste $*" >> "$CLIP/calls"
[ "$1" = --list-types ] && { cat "$CLIP/types" 2>/dev/null; exit 0; }
t=""; while [ $# -gt 0 ]; do [ "$1" = -t ] && t=$2; shift; done
[ "$t" = text ] && t=$(grep -m1 '^text/' "$CLIP/types")       # (as wl-paste does: any text type)
f="$CLIP/$(printf %s "$t" | tr '/' '_')"
[ -f "$f" ] && cat "$f" || { echo "No suitable type of content copied" >&2; exit 1; }
''',
    # each copy: its arguments, then its stdin, in copies/<n>
    "wl-copy": r'''#!/bin/sh
echo "wl-copy $*" >> "$CLIP/calls"
n=$(ls "$CLIP/copies" | wc -l); { echo "$*"; cat; } > "$CLIP/copies/$n"
''',
    "hyprctl": r'''#!/bin/sh
echo "hyprctl $*" >> "$CLIP/calls"
case "$1" in
  clients) echo '[{"address": "0x1", "pid": 4242, "class": "signal", "workspace": {"name": "1"}}]' ;;
  activewindow) echo '{"address": "0x2"}' ;;
  monitors) echo '[{"focused": true, "specialWorkspace": {"name": ""}}]' ;;
esac
''',
}

bad = 0


def check(what, ok, detail=""):
    global bad
    print(("ok   " if ok else "FAIL ") + what + ("" if ok or not detail else f": {detail}"))
    bad += not ok


def run(clip):
    """notif-helper.py reply with this clipboard ({type: bytes}, in the order offered); returns
    the calls made and the copies (arguments line, then the bytes)."""
    with tempfile.TemporaryDirectory() as d:
        d = Path(d)
        bin_, c = d / "bin", d / "clip"
        bin_.mkdir(); c.mkdir(); (c / "copies").mkdir()
        for name, body in FAKES.items():
            (bin_ / name).write_text(body); (bin_ / name).chmod(0o755)
        (c / "types").write_text("".join(t + "\n" for t in clip))
        for t, data in clip.items():
            (c / t.replace("/", "_")).write_bytes(data)
        env = dict(os.environ, PATH=f"{bin_}:{os.environ['PATH']}", CLIP=str(c))
        r = subprocess.run([sys.executable, "-I", str(HELPER), "reply", "signal", "4242"], input=REPLY.encode(),
                           env=env, capture_output=True, timeout=20)
        calls = (c / "calls").read_text() if (c / "calls").exists() else ""
        copies = [(c / "copies" / str(i)).read_bytes() for i in range(len(list((c / "copies").iterdir())))]
        return r.returncode, calls, copies


def last(copies):
    head, _, data = copies[-1].partition(b"\n")
    return head.decode(), data


png = bytes([0x89]) + b"PNG\r\n\x1a\n" + bytes(range(256))
code, calls, copies = run({"image/png": png})
check("reply runs", code == 0, code)
check("the reply pasted from stdin", any(c.partition(b"\n")[2] == REPLY.encode() for c in copies), copies)
check("the reply marked sensitive: no clipboard history keeps it",
      any(c.partition(b"\n")[2] == REPLY.encode() and b"--sensitive" in c.partition(b"\n")[0] for c in copies), copies)
check("the reply's text on no command line", REPLY not in calls, calls)
head, data = last(copies)
check("a copied picture comes back as the picture", head == "--type image/png" and data == png, (head, data[:20]))

code, calls, copies = run({"text/uri-list": b"file:///home/me/a.png\n", "x-special/gnome-copied-files": b"copy\nfile:///home/me/a.png"})
head, data = last(copies)
check("copied files come back as files", head == "--type text/uri-list" and data == b"file:///home/me/a.png\n", (head, data))

code, calls, copies = run({"text/plain;charset=utf-8": b"hej", "text/plain": b"hej", "TEXT": b"hej"})
head, data = last(copies)
check("text comes back as text", head in ("", "--type text/plain;charset=utf-8") and data == b"hej", (head, data))

code, calls, copies = run({"text/plain;charset=utf-8": b"pw", "x-kde-passwordManagerHint": b"secret"})
head, data = last(copies)
check("a password manager's copy comes back marked secret", "--sensitive" in head.split() and data == b"pw", (head, data))

code, calls, copies = run({})
head, data = last(copies)
check("an empty clipboard is left empty", head == "--clear", head)

# the bar starts it with the text on stdin, not as an argument (Notifs.qml's command for it)
qml = (ROOT / "pills" / "notification" / "Notifs.qml").read_text()
start = [l for l in qml.splitlines() if 'helper, "reply"' in l]
check("Notifs.qml starts the reply without its text in the command", len(start) == 1 and "text]" not in start[0]
      and ", text" not in start[0].split("command:")[-1].split("]")[0], start)

# the phone's text messages: started without the text, phone.py reads it from stdin
phone = (ROOT / "pills" / "phone" / "Phone.qml").read_text()
for verb in ("reply", "send"):
    start = [l for l in phone.splitlines() if f'script, "{verb}"' in l]
    check(f"Phone.qml starts {verb} without its text in the command", len(start) == 1
          and "text]" not in start[0] and "execDetached" not in start[0], start)
helper = (ROOT / "pills" / "phone" / "scripts" / "phone.py").read_text()
check("phone.py reads the message from stdin", "sys.stdin.read()" in helper and helper.count("text(), [])") == 2)

print("\n" + ("all passed" if not bad else f"{bad} failed"))
sys.exit(1 if bad else 0)
