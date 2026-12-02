#!/usr/bin/env python3
"""The keyring (the Secret Service: GNOME Keyring, KeePassXC …) through secret-tool, one way for every pill.

    has(service, account)              stored? Never asks to unlock: a locked keyring answers too
                                       (`secret-tool search --all` lists the item without its secret)
    secret(service, account, wait=60)  the secret, or None (not there, no keyring, nobody unlocked it in
                                       `wait` seconds). May ask to unlock: only for something you asked for

From the shell or QML (nothing printed for `has`; `get` prints the secret, so only into a variable):
    python3 -I elements/scripts/secretservice.py has SERVICE ACCOUNT          exit 0 stored, 1 not
    python3 -I elements/scripts/secretservice.py get SERVICE ACCOUNT [WAIT]   the secret on stdout, exit 1 without

Why: `secret-tool lookup` on a locked keyring waits for the unlock prompt for good. A check at every bar
start left one such process behind per start (capture's stream address, 2026-12-02).
Storing and clearing stay with the setups (they label what they store).
"""
import shutil
import subprocess
import sys


def has(service, account, wait=10):
    if not shutil.which("secret-tool"):
        return False
    try:
        r = subprocess.run(["secret-tool", "search", "--all", "service", service, "account", account],
                           capture_output=True, text=True, timeout=wait)
    except (OSError, subprocess.TimeoutExpired):
        return False
    return any(line.startswith("[") for line in r.stdout.splitlines())


def secret(service, account, wait=60):
    if not shutil.which("secret-tool"):
        return None
    try:
        r = subprocess.run(["secret-tool", "lookup", "service", service, "account", account],
                           capture_output=True, text=True, timeout=wait)
    except (OSError, subprocess.TimeoutExpired):
        return None
    return r.stdout.splitlines()[0] if r.returncode == 0 and r.stdout.strip() else None


def main(argv):
    if len(argv) >= 3 and argv[0] == "has":
        return 0 if has(argv[1], argv[2]) else 1
    if len(argv) >= 3 and argv[0] == "get":
        s = secret(argv[1], argv[2], float(argv[3]) if len(argv) > 3 else 60)
        if s is None:
            return 1
        sys.stdout.write(s + "\n")
        return 0
    sys.stderr.write(__doc__.split("\n\n")[2] + "\n")
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
