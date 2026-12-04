#!/usr/bin/env python3
"""whatsnew.py: what's new for users between two versions of the bar, from CHANGELOG.md.

    whatsnew.py FROM TO [--headlines] [--dir DIR]

FROM and TO are git revisions of the bar's folder (DIR, by default the one this script is in), such as
HEAD and @{u}. Prints the changelog entries TO has and FROM hadn't (new ones, and ones changed since),
the newest first: in full as Markdown, entries apart by a blank line, relative links made into links to
the files in DIR; or with --headlines only each entry's bold headline, one a line. Nothing when FROM
isn't before TO (another branch, a step back), or neither has a changelog.

elements/scripts/barupdate.sh (the update notification) and elements/BarUpdates.qml (the bar's "What's
new" window, and the notification after an update) run it; tests/barupdate_test.py checks it.
"""
import argparse, os, re, subprocess, sys
from pathlib import Path

ap = argparse.ArgumentParser(usage=__doc__)
ap.add_argument("old"); ap.add_argument("new")
ap.add_argument("--headlines", action="store_true")
ap.add_argument("--dir", type=Path, default=Path(__file__).resolve().parents[2])
a = ap.parse_args()
old, new, headlines, folder = a.old, a.new, a.headlines, a.dir.resolve()
for k in ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR", "GIT_PREFIX"):
    os.environ.pop(k, None)


def git(*a):
    r = subprocess.run(["git", "-C", str(folder), *a], capture_output=True, text=True)
    return r.stdout if r.returncode == 0 else None


def entries(rev):
    """the changelog's entries at rev: a "- " line and the indented lines after it"""
    text = git("show", f"{rev}:CHANGELOG.md") or ""
    out, cur = [], None
    for line in text.splitlines():
        if line.startswith("- "):
            cur = [line]; out.append(cur)
        elif cur is not None and line.startswith("  ") and line.strip():
            cur.append(line)
        else:
            cur = None
    return ["\n".join(e) for e in out]


def flat(entry):
    return " ".join(entry.split())


# only forward: FROM is an ancestor of TO
if git("merge-base", "--is-ancestor", old, new) is None:
    sys.exit(0)
before = {flat(e) for e in entries(old)}
fresh = [e for e in entries(new) if flat(e) not in before]


def headline(entry):
    m = re.search(r"\*\*(.+?)\*\*", entry)
    text = m.group(1) if m else re.split(r"(?<=[.:])\s", flat(entry)[2:], maxsplit=1)[0]
    return re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text).rstrip(":")


def linked(entry):
    # [text](docs/x.md) → the file in the bar's folder; web links stay
    def fix(m):
        target = m.group(2)
        if re.match(r"^[a-z]+:", target) or target.startswith("#"):
            return m.group(0)
        path, _, anchor = target.partition("#")
        return f"[{m.group(1)}](file://{folder / path}{'#' + anchor if anchor else ''})"
    return re.sub(r"\[([^\]]+)\]\(([^)]+)\)", fix, entry)


if headlines:
    print("\n".join(headline(e) for e in fresh))
else:
    print("\n\n".join(linked(e) for e in fresh))
