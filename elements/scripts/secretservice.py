#!/usr/bin/env python3
"""The keyring (the Secret Service: GNOME Keyring, KeePassXC …) through secret-tool, one way for every pill.

    has(service, account)              stored? Never asks to unlock, and never fetches the secret: the
                                       Secret Service's SearchItems (busctl) gives the items' paths only,
                                       a locked keyring's too. (`secret-tool search` fetches every match's
                                       secret: KeePassXC tells you each time; only where there's no busctl)
    secret(service, account, wait=60)  the secret, or None (not there, no keyring, nobody unlocked it in
                                       `wait` seconds). May ask to unlock: only for something you asked for

    store(service, account, label, value)  kept in the keyring under that label: True; False when there's
                                       no keyring to keep it in; None when it's locked and nobody
                                       unlocked it in time
    clear(service, account)            out of the keyring
    unlocked()                         a keyring that's open now? Never asks to unlock: for something
                                       that tries again by itself, and waits quietly until you've opened it

From the shell or QML (nothing printed for `has`; `get` prints the secret, so only into a variable):
    python3 -I elements/scripts/secretservice.py has SERVICE ACCOUNT          exit 0 stored, 1 not
    python3 -I elements/scripts/secretservice.py get SERVICE ACCOUNT [WAIT]   the secret on stdout, exit 1 without
    python3 -I elements/scripts/secretservice.py store SERVICE ACCOUNT LABEL  the secret from stdin; exit 1: no keyring, 3: locked
    python3 -I elements/scripts/secretservice.py clear SERVICE ACCOUNT

Why: `secret-tool lookup` on a locked keyring waits for the unlock prompt for good. A check at every bar
start left one such process behind per start (capture's stream address, 2026-12-02).
Setups store their own (they label what they store); store() is for what the bar keeps itself (your
places: elements/scripts/privateplace.py).
"""
import re
import shutil
import subprocess
import sys

AT_SETUP = 300      # store's wait in a setup run by hand: time to find and unlock the keyring


def has(service, account, wait=10):
    if shutil.which("busctl"):
        try:
            r = subprocess.run(["busctl", "--user", "call", "org.freedesktop.secrets", "/org/freedesktop/secrets",
                                "org.freedesktop.Secret.Service", "SearchItems", "a{ss}", "2",
                                "service", service, "account", account],
                               capture_output=True, text=True, timeout=wait)
        except (OSError, subprocess.TimeoutExpired):
            return False
        return r.returncode == 0 and '"/' in r.stdout     # "aoao 1 "/org/…" 0": an item, unlocked or locked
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


def store(service, account, label, value, wait=60):
    if not shutil.which("secret-tool"):
        return False
    try:
        r = subprocess.run(["secret-tool", "store", f"--label={label}", "service", service, "account", account],
                           input=value, capture_output=True, text=True, timeout=wait)
    except subprocess.TimeoutExpired:
        return None
    except OSError:
        return False
    return r.returncode == 0


def clear(service, account, wait=10):
    if not shutil.which("secret-tool"):
        return False
    try:
        r = subprocess.run(["secret-tool", "clear", "service", service, "account", account],
                           capture_output=True, text=True, timeout=wait)
    except (OSError, subprocess.TimeoutExpired):
        return False
    return r.returncode == 0


def unlocked(wait=5):
    def prop(path, iface, name):
        r = subprocess.run(["busctl", "--user", "get-property", "org.freedesktop.secrets", path, iface, name],
                           capture_output=True, text=True, timeout=wait)
        return r.stdout.strip() if r.returncode == 0 else ""
    try:
        found = re.findall(r'"(/[^"]+)"', prop("/org/freedesktop/secrets", "org.freedesktop.Secret.Service", "Collections"))
        return any(prop(c, "org.freedesktop.Secret.Collection", "Locked") == "b false" for c in found)
    except (OSError, subprocess.TimeoutExpired):
        return False


def main(argv):
    if len(argv) >= 3 and argv[0] == "has":
        return 0 if has(argv[1], argv[2]) else 1
    if len(argv) >= 3 and argv[0] == "get":
        s = secret(argv[1], argv[2], float(argv[3]) if len(argv) > 3 else 60)
        if s is None:
            return 1
        sys.stdout.write(s + "\n")
        return 0
    if len(argv) >= 4 and argv[0] == "store":
        r = store(argv[1], argv[2], argv[3], sys.stdin.read().strip())
        return 0 if r else 3 if r is None else 1
    if len(argv) >= 3 and argv[0] == "clear":
        return 0 if clear(argv[1], argv[2]) else 1
    sys.stderr.write(__doc__.split("\n\n")[2] + "\n")
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
