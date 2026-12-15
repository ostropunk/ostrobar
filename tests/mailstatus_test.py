#!/usr/bin/env python3
"""pills/mail/scripts/setup.py --status asks the keyring whether the password is there (SearchItems,
through busctl), never for the password itself: lookup asks to unlock a locked keyring, a prompt for a
question that changes nothing (⚙ asks it), and secret-tool search fetches it too (KeePassXC tells you).
A scratch home with an aerc account and a stand-in secret-tool and busctl that record their calls.
    python3 tests/mailstatus_test.py      (exit 1 on a failure)
"""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SETUP = ROOT / "pills" / "mail" / "scripts" / "setup.py"
bad = 0


def check(name, ok, detail=""):
    global bad
    print(f"{'ok  ' if ok else 'FAIL'} {name}" + (f": {detail}" if detail and not ok else ""))
    bad += not ok


with tempfile.TemporaryDirectory() as tmp:
    home = Path(tmp)
    (home / ".config/aerc").mkdir(parents=True)
    (home / ".config/aerc/accounts.conf").write_text(
        "[Test]\nsource = imaps://test%40example.org@imap.example.org:993\n"
        "outgoing = smtps://test%40example.org@smtp.example.org:465\nfrom = Test <test@example.org>\n")
    fake = home / "bin"
    fake.mkdir()
    (fake / "secret-tool").write_text(
        '#!/bin/sh\necho "$*" >> "$HOME/calls"\n'
        'case "$1" in search) echo "[/org/freedesktop/secrets/collection/login/1]"; echo "label = Mail";; '
        'lookup) printf secret;; esac\n')
    (fake / "secret-tool").chmod(0o755)
    (fake / "busctl").write_text(
        '#!/bin/sh\necho "busctl $*" >> "$HOME/calls"\n'
        'echo \'aoao 1 "/org/freedesktop/secrets/collection/login/1" 0\'\n')
    (fake / "busctl").chmod(0o755)
    env = {**os.environ, "HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config"),
           "PATH": f"{fake}:/usr/bin:/bin"}
    r = subprocess.run([sys.executable, str(SETUP), "--status"], capture_output=True, text=True, env=env, timeout=60)
    calls = (home / "calls").read_text() if (home / "calls").exists() else ""
    check("--status: set up (exit 0)", r.returncode == 0, (r.returncode, r.stdout, r.stderr[-300:]))
    check("--status asks whether it's there (SearchItems)", "SearchItems" in calls, calls)
    check("--status never reads the password (lookup: a keyring prompt; search: fetches it)",
          not any(l.startswith(("lookup", "search")) for l in calls.splitlines()), calls)
    # the config folder moved (XDG_CONFIG_HOME): the account is read there, by the set-up and by the helper
    (home / ".config/aerc").rename(home / "aerc")
    (home / "elsewhere").mkdir()
    (home / "aerc").rename(home / "elsewhere/aerc")
    env["XDG_CONFIG_HOME"] = str(home / "elsewhere")
    r = subprocess.run([sys.executable, str(SETUP), "--status"], capture_output=True, text=True, env=env, timeout=60)
    check("XDG_CONFIG_HOME elsewhere: --status finds the account", r.returncode == 0, (r.returncode, r.stderr[-300:]))
    r = subprocess.run([sys.executable, "-c", "import sys; sys.path.insert(0, sys.argv[1]); import mail; print(mail.Account().addr)",
                        str(SETUP.parent)], capture_output=True, text=True, env=env, timeout=60)
    check("and so does the mail helper", r.stdout.strip() == "test@example.org", (r.stdout, r.stderr[-300:]))
print("all passed" if not bad else f"{bad} failed")
sys.exit(1 if bad else 0)
