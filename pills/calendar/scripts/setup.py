#!/usr/bin/env python3
"""Sets up the calendar pill: your calendars, synced by vdirsyncer and read by khal. commands/install.py
runs it (CalendarConfig.json's "setup"); it runs by itself too:
python3 pills/calendar/scripts/setup.py [--dry-run]

1. khal's config: made when there's none (every calendar in ~/.local/share/calendars, dates as
   YYYY-MM-DD, which the pill hands khal); an existing one is only checked for that date format.
2. Where the calendars come from. A vdirsyncer config of yours is left as it is. Without one:
   - an online calendar over CalDAV (Nextcloud, Fastmail, iCloud, mailbox.org, Posteo, …): the
     password is tried against the server, then kept in the Secret Service (service
     ostrobar-calendar), and vdirsyncer's config gets the command that looks it up: never a file
   - Google: your own OAuth client (Google asks every app to have one): the steps, then Google asks
     you in the browser
   - only on this computer: a calendar folder, no syncing
3. The first sync, and vdirsyncer.timer (every 15 minutes).
4. A check: khal lists your calendars.
Every file is shown before it's written, and an existing one is backed up first.
"""
import argparse
import base64
import datetime as dt
import getpass
import os
import re
import shutil
import ssl
import subprocess
import sys
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(os.environ.get("OSTROBAR_DIR") or Path(__file__).resolve().parents[3]) / "elements" / "scripts"))
import needs  # noqa: E402  (what's there: secret_service)
from lang import answer, ask, tr  # noqa: E402  (the bar's language, elements/scripts/lang.py)

HOME = Path.home()
CONFIG = Path(os.environ.get("XDG_CONFIG_HOME") or HOME / ".config")
KHAL = CONFIG / "khal" / "config"
VDIR = CONFIG / "vdirsyncer" / "config"
CALENDARS = HOME / ".local/share/calendars"
STATE = Path(os.environ.get("XDG_STATE_HOME") or HOME / ".local/state") / "ostrobar"
SERVICE = "ostrobar-calendar"
ISO = {"dateformat": "%Y-%m-%d", "longdateformat": "%Y-%m-%d",
       "datetimeformat": "%Y-%m-%d %H:%M", "longdatetimeformat": "%Y-%m-%d %H:%M", "timeformat": "%H:%M"}
# CalDAV servers that are known: name → (address, a note)
CALDAV = [
    ("Nextcloud", "https://<your server>/remote.php/dav/", tr("your Nextcloud's address")),
    ("Fastmail", "https://caldav.fastmail.com/", tr("an app password (Settings → Privacy & Security → Integrations)")),
    ("iCloud", "https://caldav.icloud.com/", tr("an app-specific password (account.apple.com → Sign-In and Security)")),
    ("mailbox.org", "https://dav.mailbox.org/", ""),
    ("Posteo", "https://posteo.de:8443/", ""),
    (tr("another"), "", tr("the CalDAV address your provider gives")),
]

KHAL_NEW = f"""# khal: the calendars the ostrobar calendar pill shows (made by its setup)
[calendars]
[[calendars]]
path = ~/.local/share/calendars/*
type = discover

[locale]
# dates as YYYY-MM-DD: the calendar pill hands khal dates that way
{chr(10).join(f"{k} = {v}" for k, v in ISO.items())}
firstweekday = 0
weeknumbers = left
"""


def run(cmd, dry, **kw):
    print(f"  $ {' '.join(cmd)}")
    return True if dry else subprocess.run(cmd, **kw).returncode == 0


def write(path, text, dry, mode=0o644):
    """Shows the file, asks, backs an existing one up, writes it."""
    print(f"\n{path}:")
    for line in text.rstrip("\n").splitlines():
        print("  " + line)
    if dry:
        print(tr("(dry run: not written)"))
        return True
    if not ask(tr("Update %1 (a copy of it is kept)?", path.name) if path.exists() else tr("Make %1?", path.name)):
        return False
    if path.exists():
        STATE.mkdir(parents=True, exist_ok=True)
        backup = STATE / f"{path.parent.name}-{path.name}-{dt.datetime.now():%Y%m%d-%H%M%S}"
        backup.write_text(path.read_text())
        print("  " + tr("(the old one is in %1)", backup))
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "w") as f:
        f.write(text)
    os.chmod(path, mode)
    return True


# ───────── 1. khal ─────────
def khal_config(dry):
    if not KHAL.exists():
        print("\n" + tr("khal has no config yet: one that reads every calendar in ~/.local/share/calendars."))
        return write(KHAL, KHAL_NEW, dry)
    text = KHAL.read_text()
    have = {k: (re.search(rf"^\s*{k}\s*=\s*(.+?)\s*$", text, re.M) or [None, None])[1] for k in ("dateformat", "longdateformat")}
    if all(v == "%Y-%m-%d" for v in have.values()):
        print("\n" + tr("khal's config (%1): dates as YYYY-MM-DD, as the pill needs.", KHAL))
        return True
    print("\n" + tr("khal's config (%1) writes dates as %2; the calendar pill", KHAL, have['dateformat'] or tr("your language does")))
    print(tr("hands khal dates as YYYY-MM-DD, so it needs that format (only the date format changes)."))
    new = text
    for k, v in ISO.items():
        if re.search(rf"^\s*{k}\s*=", new, re.M):
            new = re.sub(rf"^(\s*){k}\s*=.*$", rf"\g<1>{k} = {v}", new, flags=re.M)
        elif "[locale]" in new:
            new = new.replace("[locale]", f"[locale]\n{k} = {v}", 1)
        else:
            new = new.rstrip("\n") + f"\n\n[locale]\n{k} = {v}\n"
    return write(KHAL, new, dry)


# ───────── 2. where the calendars come from ─────────
def caldav_ok(url, user, password):
    """Does the server take these? A PROPFIND (what CalDAV clients ask first)."""
    req = urllib.request.Request(url, method="PROPFIND", data=b'<?xml version="1.0"?><d:propfind xmlns:d="DAV:"><d:prop><d:current-user-principal/></d:prop></d:propfind>',
                                 headers={"Depth": "0", "Content-Type": "application/xml",
                                          "Authorization": "Basic " + base64.b64encode(f"{user}:{password}".encode()).decode()})
    try:
        with urllib.request.urlopen(req, timeout=20, context=ssl.create_default_context()) as r:
            return r.status in (200, 207), ""
    except urllib.error.HTTPError as e:
        return (e.code in (301, 302, 307, 308)), ("wrong name or password" if e.code == 401 else f"the server said {e.code}")
    except (OSError, ValueError) as e:
        return False, str(getattr(e, "reason", e))


def vdir_text(remote):
    return f"""# vdirsyncer: your calendars, synced into ~/.local/share/calendars (made by ostrobar's calendar setup).
# vdirsyncer.timer runs `vdirsyncer sync` every 15 minutes.
[general]
status_path = "~/.local/share/vdirsyncer/status/"

[pair calendar]
a = "calendar_remote"
b = "calendar_local"
collections = ["from a"]
metadata = ["color", "displayname"]
conflict_resolution = "a wins"

[storage calendar_remote]
{remote}
[storage calendar_local]
type = "filesystem"
path = "~/.local/share/calendars/"
fileext = ".ics"
"""


def setup_caldav(dry):
    if not needs.secret_service():
        print("\n" + tr("No Secret Service is running, so there's nowhere to keep the password. One of:"))
        print("  " + tr("KeePassXC: Tools → Settings → Secret Service Integration, on (and the group shared)"))
        print("  " + tr("GNOME Keyring: pacman -S gnome-keyring (it starts when asked)"))
        print(tr("Then run this again."))
        return False
    print("\n" + tr("Which server?"))
    for i, (name, url, note) in enumerate(CALDAV, 1):
        print(f"  {i}  {name}" + (f"  ({note})" if note else ""))
    a = answer(tr("A number"))
    if not (a.isdigit() and 1 <= int(a) <= len(CALDAV)):
        return False
    name, url, note = CALDAV[int(a) - 1]
    if "<" in url or not url:
        url = answer(tr("The address, like %1", url) if url else tr("The address"))
    else:
        url = answer(tr("The address"), url)
    user = answer(tr("Your user name (often your email address)"))
    if not url.startswith("https://") or not user:
        print("  " + tr("An https:// address and a user name are needed."))
        return False
    if dry:
        print(tr("(dry run: no password asked for or stored)"))
        password = None
    else:
        for _ in range(3):
            try:
                password = getpass.getpass(tr("The password (not shown; Enter to stop): "))
            except EOFError:
                password = ""
            if not password:
                return False
            ok, why = caldav_ok(url, user, password)
            if ok:
                break
            print("  " + tr("That didn't work: %1", why))
            password = None
        if not password:
            return False
        r = subprocess.run(["secret-tool", "store", f"--label=Calendar {user} (ostrobar)", "service", SERVICE, "account", user],
                           input=password, text=True)
        password = None
        if r.returncode != 0:
            print("  " + tr("The Secret Service didn't take it (is it unlocked?)."))
            return False
        print("  " + tr("It works, and the password is in the Secret Service."))
    remote = (f'type = "caldav"\nurl = "{url}"\nusername = "{user}"\n'
              f'password.fetch = ["command", "secret-tool", "lookup", "service", "{SERVICE}", "account", "{user}"]\n')
    return write(VDIR, vdir_text(remote), dry, 0o600)


def setup_google(dry):
    print("\n" + tr("Google wants every app that reads your calendar to have an OAuth client of its own, made by you"))
    print(tr("(free, a few minutes):"))
    print("  1. " + tr("console.cloud.google.com → a new project (any name)"))
    print("  2. " + tr("APIs & Services → Library → \"Google Calendar API\" → Enable"))
    print("  3. " + tr("OAuth consent screen: External; add your own Google address as a test user"))
    print("  4. " + tr("Credentials → Create credentials → OAuth client ID → Desktop app"))
    print("  5. " + tr("Copy its client ID and client secret: they're asked for below"))
    print(tr("vdirsyncer then opens Google in your browser once, where you allow it to read your calendars."))
    if shutil.which("pacman") and subprocess.run(["pacman", "-T", "python-aiohttp-oauthlib"], capture_output=True).returncode != 0:
        print("\n" + tr("vdirsyncer needs python-aiohttp-oauthlib for Google:"))
        if not run(["sudo", "pacman", "-S", "--needed", "python-aiohttp-oauthlib"], dry):
            return False
    if not needs.secret_service():
        print("\n" + tr("No Secret Service is running to keep the client secret in (KeePassXC's Secret Service"))
        print(tr("Integration, or GNOME Keyring). Then run this again."))
        return False
    client_id = answer("\n" + tr("The client ID"))
    if not client_id:
        return False
    if dry:
        print(tr("(dry run: no secret asked for or stored)"))
    else:
        try:
            secret = getpass.getpass(tr("The client secret (not shown): "))
        except EOFError:
            secret = ""
        if not secret:
            return False
        r = subprocess.run(["secret-tool", "store", "--label=Google calendar client (ostrobar)", "service", SERVICE, "account", "google-client"],
                           input=secret, text=True)
        secret = None
        if r.returncode != 0:
            print("  " + tr("The Secret Service didn't take it (is it unlocked?)."))
            return False
    remote = (f'type = "google_calendar"\ntoken_file = "~/.local/share/vdirsyncer/google-token"\n'
              f'client_id = "{client_id}"\n'
              f'client_secret.fetch = ["command", "secret-tool", "lookup", "service", "{SERVICE}", "account", "google-client"]\n')
    return write(VDIR, vdir_text(remote), dry, 0o600)


def setup_local(dry):
    name = answer("\n" + tr("A name for your calendar"), tr("Personal"))
    folder = CALENDARS / re.sub(r"[^\w-]+", "-", name.lower()).strip("-")
    print("\n" + tr("A calendar folder: %1 (khal and the pill keep its events there; nothing is synced).", folder))
    if dry:
        print(tr("(dry run: not made)"))
        return True
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "displayname").write_text(name)
    (folder / "color").write_text("#83C092")
    return True


def sources(dry):
    if VDIR.exists():
        pairs = re.findall(r"^\[pair\s+(\S+?)\]", VDIR.read_text(), re.M)
        print("\n" + tr("vdirsyncer is set up already (%1: %2); it's left as it is.", VDIR, ', '.join(pairs) or tr("no pairs?")))
        return "vdir"
    print("\n" + tr("Where do your calendars come from?"))
    print("  1  " + tr("an online calendar over CalDAV (Nextcloud, Fastmail, iCloud, mailbox.org, Posteo, …)"))
    print("  2  Google Calendar")
    print("  3  " + tr("only this computer (no syncing)"))
    a = answer(tr("A number (Enter = stop here)"))
    if a == "1":
        return "vdir-new" if setup_caldav(dry) else None
    if a == "2":
        return "vdir-new" if setup_google(dry) else None
    if a == "3":
        return "local" if setup_local(dry) else None
    return None


# ───────── 3. syncing ─────────
def syncing(kind, dry):
    if kind == "vdir-new":
        print("\n" + tr("The first sync: vdirsyncer finds your calendars (Google: it opens your browser once), then fetches them."))
        if not dry and not ask(tr("Sync now?")):
            print("  " + tr("Later:  %1", "vdirsyncer discover && vdirsyncer metasync && vdirsyncer sync"))
            return
        for cmd in (["vdirsyncer", "discover"], ["vdirsyncer", "metasync"], ["vdirsyncer", "sync"]):
            if not run(cmd, dry):
                print("  " + tr("That didn't work; the message above says why. Run this again once it's fixed."))
                return
    if kind in ("vdir", "vdir-new"):
        enabled = subprocess.run(["systemctl", "--user", "is-enabled", "vdirsyncer.timer"], capture_output=True, text=True).stdout.strip()
        if enabled == "enabled":
            print("\n" + tr("vdirsyncer.timer syncs every 15 minutes."))
        elif dry or ask("\n" + tr("Sync every 15 minutes from now on (vdirsyncer.timer)?")):
            run(["systemctl", "--user", "enable", "--now", "vdirsyncer.timer"], dry)


# ───────── 4. the check ─────────
def check(dry):
    if not shutil.which("khal"):     # only reads: a dry run too
        return
    r = subprocess.run(["khal", "printcalendars"], capture_output=True, text=True)
    cals = [c for c in r.stdout.splitlines() if c.strip()]
    if r.returncode == 0 and cals:
        print("\n" + (tr("khal sees 1 calendar: %1. The pill shows it.", cals[0]) if len(cals) == 1
                      else tr("khal sees %1 calendars: %2. The pill shows them.", len(cals), ', '.join(cals))))
    else:
        print("\n" + (tr("khal sees no calendars yet: %1.", r.stderr.strip()[:200]) if r.stderr.strip() else tr("khal sees no calendars yet.")))


def status():
    """One line on what's set up (khal reading calendars, and where they come from), or None."""
    if not KHAL.exists():
        return None
    cals = [d.name for d in CALENDARS.iterdir() if d.is_dir()] if CALENDARS.is_dir() else []
    if VDIR.exists():
        pairs = re.findall(r"^\[pair\s+(\S+?)\]", VDIR.read_text(), re.M)
        return tr("khal and vdirsyncer (%1)", ', '.join(pairs) or tr("no pairs"))
    if not cals:
        return None
    return tr("khal, 1 calendar on this computer") if len(cals) == 1 else tr("khal, %1 calendars on this computer", len(cals))


def main():
    ap = argparse.ArgumentParser(description="Set up the calendar pill")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--status", action="store_true", help="say whether it's set up (exit 0) or not (1), change nothing")
    opts = ap.parse_args()
    if opts.status:
        line = status()
        print(line or tr("not set up yet"))
        return 0 if line else 1
    dry = opts.dry_run
    print(tr("Calendar: your calendars, synced by vdirsyncer and read by khal."))
    if not shutil.which("khal"):
        print(tr("khal isn't installed: pacman -S khal vdirsyncer python-icalendar, then run this again."))
        return 1
    if not khal_config(dry):
        return 1
    kind = sources(dry)
    if kind is None:
        print(tr("Nothing more set up; run this again whenever you like."))
        return 0
    syncing(kind, dry)
    check(dry)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        print()
        sys.exit(130)
