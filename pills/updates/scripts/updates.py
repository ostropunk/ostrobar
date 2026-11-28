#!/usr/bin/env python3
"""Pending package updates for ostrobar's updates pill.

    updates.py check [--if-older SECONDS] [--helper auto|yay|paru|pikaur|none] [--lang sv]
        checks and writes ~/.cache/ostrobar/updates.json:
        {"checked": ms, "repo": [{"name", "from", "to"}], "aur": [...], "helper": "yay", "errors": [...]}
        and sends a notification when packages turn up that weren't pending at the last check.
        --if-older: only if the last check is older than that (the bar starting, a reload).
    updates.py command [--helper …]
        prints the shell command that updates everything (the helper's -Syu, else pacman's).

Repos: checkupdates (pacman-contrib), which syncs into a database of its own, so checking never
leaves the system half-updated (a bare `pacman -Sy` would). AUR: the helper's -Qua. Nothing here
installs anything.
"""
import fcntl
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

CACHE = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "ostrobar"
STATE = CACHE / "updates.json"
HELPERS = ["yay", "paru", "pikaur"]          # AUR helpers that know -Qua and -Syu, in this order
LINE = re.compile(r"^(\S+)\s+(\S+)\s+->\s+(\S+)")
HERE = Path(__file__).resolve().parent


def arg(name, default=None):
    a = sys.argv
    return a[a.index(name) + 1] if name in a and a.index(name) + 1 < len(a) else default


def helper():
    want = arg("--helper", "auto")
    if want == "none":
        return None
    if want != "auto":
        return want if shutil.which(want) else None
    return next((h for h in HELPERS if shutil.which(h)), None)


def strings():
    """The pill's words in the bar's language (languages/<code>.json), English otherwise."""
    lang = arg("--lang", "en")
    try:
        if re.fullmatch(r"[a-z]{2,3}", lang):
            return json.loads((HERE.parents[2] / "languages" / f"{lang}.json").read_text()).get("strings", {})
    except (OSError, ValueError):
        pass
    return {}


def t(words, text, *args):
    s = words.get(text) or text
    for i, a in enumerate(args, 1):
        s = s.replace(f"%{i}", str(a))
    return s


def listed(cmd, ok_codes, errors, what):
    """Run a lister; its "name old -> new" lines as dicts."""
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=180)
    except (OSError, subprocess.TimeoutExpired) as e:
        errors.append(f"{what}: {e}")
        return []
    if r.returncode not in ok_codes:
        msg = (r.stderr.strip().splitlines() or [f"exit {r.returncode}"])[-1]
        errors.append(f"{what}: {msg}")
        return []
    out = []
    for line in r.stdout.splitlines():
        m = LINE.match(line.strip())
        if m:
            out.append({"name": m[1], "from": m[2], "to": m[3]})
    return out


def check():
    CACHE.mkdir(parents=True, exist_ok=True)
    with open(CACHE / "updates.lock", "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)          # one check at a time (two bars, a click)
        old = {}
        try:
            old = json.loads(STATE.read_text())
        except (OSError, ValueError):
            pass
        older = arg("--if-older")
        if older and time.time() * 1000 - old.get("checked", 0) < float(older) * 1000:
            return 0
        errors = []
        repo = []
        if shutil.which("checkupdates"):
            # 0: updates, 2: none, 1: failed (offline …)
            repo = listed(["checkupdates", "--nocolor"], (0, 2), errors, "checkupdates")
        else:
            errors.append("checkupdates: not installed (pacman-contrib)")
        h = helper()
        aur = listed([h, "-Qua"], (0, 1), errors, h) if h else []     # yay -Qua: 1 = nothing pending
        new = {"checked": int(time.time() * 1000), "repo": repo, "aur": aur, "helper": h or "", "errors": errors}
        tmp = STATE.with_suffix(".tmp")
        tmp.write_text(json.dumps(new, ensure_ascii=False))
        tmp.replace(STATE)                         # the bar watches the file: whole, at once
        # a notification for what wasn't pending before (not for what was already there)
        before = {p["name"] for p in old.get("repo", []) + old.get("aur", [])}
        fresh = [p["name"] for p in repo + aur if p["name"] not in before]
        if fresh and shutil.which("notify-send"):
            w = strings()
            count = len(repo) + len(aur)
            names = ", ".join(fresh[:6]) + (" …" if len(fresh) > 6 else "")
            subprocess.run(["notify-send", "-a", "ostrobar", "-i", "system-software-update",
                            t(w, "%1 updates", count) if count != 1 else t(w, "1 update"), names],
                           capture_output=True)
    return 0


def command():
    h = helper()
    print(f"{h} -Syu" if h else "sudo pacman -Syu")
    return 0


if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else ""
    if what == "check":
        sys.exit(check())
    if what == "command":
        sys.exit(command())
    sys.exit(__doc__)
