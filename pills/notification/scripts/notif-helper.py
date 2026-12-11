#!/usr/bin/env python3
"""Helpers for ostrobar's notifications (Notifs.qml), run on a click. Who sent what is found by
Notifs.qml and notif-watch.awk; these get those pids.

  focus <class> [pid…]      focus the window owned by the first of those pids (or their parents);
                            falls back to the first window whose class matches
  reply <class> [pid…]      (the reply's text on stdin, never on a command line, which anyone on the
                            computer can read) quick reply for apps without a native inline reply
                            (Signal): the bar has already run the notification's default action, which
                            opens the conversation; this focuses the window, pastes the text, presses
                            Enter, then puts focus, the special workspace and the clipboard back the
                            way they were (a picture as a picture, copied files as files)
"""
import json
import subprocess
import sys
import time


def hypr(*args):
    return subprocess.run(["hyprctl", *args], capture_output=True, text=True).stdout


def dispatch(expr):
    hypr("dispatch", expr)


def clients():
    try:
        return json.loads(hypr("clients", "-j"))
    except json.JSONDecodeError:
        return []


def find_window(cls, pids):
    cs = clients()
    by_pid = {c["pid"]: c for c in cs}
    for p in pids:
        if p in by_pid:
            return by_pid[p]
    cls = cls.lower()
    if cls:
        for c in cs:
            k = c.get("class", "").lower()
            if k and (k == cls or cls.endswith("." + k) or k.endswith("." + cls) or cls.startswith(k + "-")):
                return c
    return None


def focus(win):
    dispatch(f'hl.dsp.focus({{ window = "address:{win["address"]}" }})')


def clipboard_now():
    """What's on the clipboard, to put back afterwards: (type, its bytes, secret), or None when it's
    empty. One type is kept, the one that says most: a picture, else copied files, else text."""
    try:
        types = subprocess.run(["wl-paste", "--list-types"], capture_output=True, timeout=1).stdout.decode(errors="replace").split()
        if not types:
            return None
        kind = (next((t for t in types if t.startswith("image/")), None)
                or ("text/uri-list" if "text/uri-list" in types else None)
                or next((t for t in types if t in ("text/plain;charset=utf-8", "UTF8_STRING", "text/plain")), None)
                or types[0])
        data = subprocess.run(["wl-paste", "-n", "-t", kind], capture_output=True, timeout=2).stdout
    except subprocess.TimeoutExpired:
        return None
    # a password manager marks what it copies as secret (KeePassXC: x-kde-passwordManagerHint);
    # put back without the mark, cliphist would keep the password in the history
    return (kind, data, "x-kde-passwordManagerHint" in types) if data else None


def reply(cls, text, pids):
    win = find_window(cls, pids)
    if not win or not text:
        return 1
    active = json.loads(hypr("activewindow", "-j") or "{}")
    mons = json.loads(hypr("monitors", "-j") or "[]")
    shown = next((m["specialWorkspace"]["name"] for m in mons if m.get("focused")), "")
    old = clipboard_now()

    time.sleep(0.6)                      # the default action is opening the conversation
    focus(win)
    time.sleep(0.25)
    # stdin: the reply isn't on a command line; --sensitive: a clipboard history (cliphist) leaves it out
    subprocess.run(["wl-copy", "--sensitive"], input=text.encode())
    time.sleep(0.1)
    addr = win["address"]
    dispatch(f'hl.dsp.send_shortcut({{ mods = "CTRL", key = "V", window = "address:{addr}" }})')
    time.sleep(0.15)
    dispatch(f'hl.dsp.send_shortcut({{ mods = "", key = "Return", window = "address:{addr}" }})')
    time.sleep(0.3)

    ws = win.get("workspace", {}).get("name", "")
    if ws.startswith("special:") and ws != shown:
        dispatch(f'hl.dsp.workspace.toggle_special({json.dumps(ws[len("special:"):])})')
    if active.get("address") and active["address"] != addr:
        focus(active)
    if old:
        kind, data, secret = old
        subprocess.run(["wl-copy", "--type", kind, *(["--sensitive"] if secret else [])], input=data)
    else:
        subprocess.run(["wl-copy", "--clear"])
    return 0


def main(argv):
    if argv[:1] == ["focus"] and len(argv) >= 2:
        win = find_window(argv[1], [int(p) for p in argv[2:] if p.isdigit()])
        if not win:
            return 1
        focus(win)
    elif argv[:1] == ["reply"] and len(argv) >= 2:
        return reply(argv[1], sys.stdin.read(), [int(p) for p in argv[2:] if p.isdigit()])
    else:
        print(__doc__, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
