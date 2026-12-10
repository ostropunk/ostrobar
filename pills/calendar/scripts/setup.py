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
from language import answer, ask, tr  # noqa: E402  (the bar's language, elements/scripts/language.py)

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
    ("Nextcloud", "https://<your server>/remote.php/dav/", tr("calendar.your_nextcloud_s_address")),
    ("Fastmail", "https://caldav.fastmail.com/", tr("calendar.an_app_password_settings_privacy_security")),
    ("iCloud", "https://caldav.icloud.com/", tr("calendar.an_app_specific_password_account_apple")),
    ("mailbox.org", "https://dav.mailbox.org/", ""),
    ("Posteo", "https://posteo.de:8443/", ""),
    (tr("calendar.another"), "", tr("calendar.the_caldav_address_your_provider_gives")),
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
        print(tr("calendar.dry_run_not_written"))
        return True
    if not ask(tr("calendar.update_a_copy_of_it_is", name=path.name) if path.exists() else tr("calendar.make", name=path.name)):
        return False
    if path.exists():
        STATE.mkdir(parents=True, exist_ok=True)
        backup = STATE / f"{path.parent.name}-{path.name}-{dt.datetime.now():%Y%m%d-%H%M%S}"
        backup.write_text(path.read_text())
        print("  " + tr("calendar.the_old_one_is_in", backup=backup))
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "w") as f:
        f.write(text)
    os.chmod(path, mode)
    return True


# ───────── 1. khal ─────────
def khal_config(dry):
    if not KHAL.exists():
        print("\n" + tr("calendar.khal_has_no_config_yet_one"))
        return write(KHAL, KHAL_NEW, dry)
    text = KHAL.read_text()
    have = {k: (re.search(rf"^\s*{k}\s*=\s*(.+?)\s*$", text, re.M) or [None, None])[1] for k in ("dateformat", "longdateformat")}
    if all(v == "%Y-%m-%d" for v in have.values()):
        print("\n" + tr("calendar.khal_s_config_dates_as_yyyy", khal=KHAL))
        return True
    print("\n" + tr("calendar.khal_s_config_writes_dates_as", khal=KHAL, dateformat=have['dateformat'] or tr("calendar.your_language_does")))
    print(tr("calendar.hands_khal_dates_as_yyyy_mm"))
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
        print("\n" + tr("calendar.no_secret_service_is_running_so"))
        print("  " + tr("calendar.keepassxc_tools_settings_secret_service_integration"))
        print("  " + tr("calendar.gnome_keyring_pacman_s_gnome_keyring"))
        print(tr("calendar.then_run_this_again"))
        return False
    print("\n" + tr("calendar.which_server"))
    for i, (name, url, note) in enumerate(CALDAV, 1):
        print(f"  {i}  {name}" + (f"  ({note})" if note else ""))
    a = answer(tr("calendar.a_number"))
    if not (a.isdigit() and 1 <= int(a) <= len(CALDAV)):
        return False
    name, url, note = CALDAV[int(a) - 1]
    if "<" in url or not url:
        url = answer(tr("calendar.the_address_like", url=url) if url else tr("calendar.the_address"))
    else:
        url = answer(tr("calendar.the_address"), url)
    user = answer(tr("calendar.your_user_name_often_your_email"))
    if not url.startswith("https://") or not user:
        print("  " + tr("calendar.an_https_address_and_a_user"))
        return False
    if dry:
        print(tr("calendar.dry_run_no_password_asked_for"))
        password = None
    else:
        for _ in range(3):
            try:
                password = getpass.getpass(tr("calendar.the_password_not_shown_enter_to"))
            except EOFError:
                password = ""
            if not password:
                return False
            ok, why = caldav_ok(url, user, password)
            if ok:
                break
            print("  " + tr("calendar.that_didn_t_work", why=why))
            password = None
        if not password:
            return False
        r = subprocess.run(["secret-tool", "store", f"--label=Calendar {user} (ostrobar)", "service", SERVICE, "account", user],
                           input=password, text=True)
        password = None
        if r.returncode != 0:
            print("  " + tr("calendar.the_secret_service_didn_t_take"))
            return False
        print("  " + tr("calendar.it_works_and_the_password_is"))
    remote = (f'type = "caldav"\nurl = "{url}"\nusername = "{user}"\n'
              f'password.fetch = ["command", "secret-tool", "lookup", "service", "{SERVICE}", "account", "{user}"]\n')
    return write(VDIR, vdir_text(remote), dry, 0o600)


def setup_google(dry):
    print("\n" + tr("calendar.google_wants_every_app_that_reads"))
    print(tr("calendar.free_a_few_minutes"))
    print("  1. " + tr("calendar.console_cloud_google_com_a_new"))
    print("  2. " + tr("calendar.apis_services_library_google_calendar_api"))
    print("  3. " + tr("calendar.oauth_consent_screen_external_add_your"))
    print("  4. " + tr("calendar.credentials_create_credentials_oauth_client_id"))
    print("  5. " + tr("calendar.copy_its_client_id_and_client"))
    print(tr("calendar.vdirsyncer_then_opens_google_in_your"))
    if shutil.which("pacman") and subprocess.run(["pacman", "-T", "python-aiohttp-oauthlib"], capture_output=True).returncode != 0:
        print("\n" + tr("calendar.vdirsyncer_needs_python_aiohttp_oauthlib_for"))
        if not run(["sudo", "pacman", "-S", "--needed", "python-aiohttp-oauthlib"], dry):
            return False
    if not needs.secret_service():
        print("\n" + tr("calendar.no_secret_service_is_running_to"))
        print(tr("calendar.integration_or_gnome_keyring_then_run"))
        return False
    client_id = answer("\n" + tr("calendar.the_client_id"))
    if not client_id:
        return False
    if dry:
        print(tr("calendar.dry_run_no_secret_asked_for"))
    else:
        try:
            secret = getpass.getpass(tr("calendar.the_client_secret_not_shown"))
        except EOFError:
            secret = ""
        if not secret:
            return False
        r = subprocess.run(["secret-tool", "store", "--label=Google calendar client (ostrobar)", "service", SERVICE, "account", "google-client"],
                           input=secret, text=True)
        secret = None
        if r.returncode != 0:
            print("  " + tr("calendar.the_secret_service_didn_t_take"))
            return False
    remote = (f'type = "google_calendar"\ntoken_file = "~/.local/share/vdirsyncer/google-token"\n'
              f'client_id = "{client_id}"\n'
              f'client_secret.fetch = ["command", "secret-tool", "lookup", "service", "{SERVICE}", "account", "google-client"]\n')
    return write(VDIR, vdir_text(remote), dry, 0o600)


def setup_local(dry):
    name = answer("\n" + tr("calendar.a_name_for_your_calendar"), tr("calendar.personal"))
    folder = CALENDARS / re.sub(r"[^\w-]+", "-", name.lower()).strip("-")
    print("\n" + tr("calendar.a_calendar_folder_khal_and_the", folder=folder))
    if dry:
        print(tr("calendar.dry_run_not_made"))
        return True
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "displayname").write_text(name)
    (folder / "color").write_text("#83C092")
    return True


def sources(dry):
    if VDIR.exists():
        pairs = re.findall(r"^\[pair\s+(\S+?)\]", VDIR.read_text(), re.M)
        print("\n" + tr("calendar.vdirsyncer_is_set_up_already_it", vdir=VDIR, pairs=', '.join(pairs) or tr("calendar.no_pairs")))
        return "vdir"
    print("\n" + tr("calendar.where_do_your_calendars_come_from"))
    print("  1  " + tr("calendar.an_online_calendar_over_caldav_nextcloud"))
    print("  2  Google Calendar")
    print("  3  " + tr("calendar.only_this_computer_no_syncing"))
    a = answer(tr("calendar.a_number_enter_stop_here"))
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
        print("\n" + tr("calendar.the_first_sync_vdirsyncer_finds_your"))
        if not dry and not ask(tr("calendar.sync_now")):
            print("  " + tr("calendar.later", discover="vdirsyncer discover && vdirsyncer metasync && vdirsyncer sync"))
            return
        for cmd in (["vdirsyncer", "discover"], ["vdirsyncer", "metasync"], ["vdirsyncer", "sync"]):
            if not run(cmd, dry):
                print("  " + tr("calendar.that_didn_t_work_the_message"))
                return
    if kind in ("vdir", "vdir-new"):
        enabled = subprocess.run(["systemctl", "--user", "is-enabled", "vdirsyncer.timer"], capture_output=True, text=True).stdout.strip()
        if enabled == "enabled":
            print("\n" + tr("calendar.vdirsyncer_timer_syncs_every_15_minutes"))
        elif dry or ask("\n" + tr("calendar.sync_every_15_minutes_from_now")):
            run(["systemctl", "--user", "enable", "--now", "vdirsyncer.timer"], dry)


# ───────── 4. the check ─────────
def check(dry):
    if not shutil.which("khal"):     # only reads: a dry run too
        return
    r = subprocess.run(["khal", "printcalendars"], capture_output=True, text=True)
    cals = [c for c in r.stdout.splitlines() if c.strip()]
    if r.returncode == 0 and cals:
        print("\n" + (tr("calendar.khal_sees_1_calendar_the_pill", cals=cals[0]) if len(cals) == 1
                      else tr("calendar.khal_sees_calendars_the_pill_shows", count=len(cals), calendars=', '.join(cals))))
    else:
        print("\n" + (tr("calendar.khal_sees_no_calendars_yet", strip=r.stderr.strip()[:200]) if r.stderr.strip() else tr("calendar.khal_sees_no_calendars_yet_2")))


def status():
    """One line on what's set up (khal reading calendars, and where they come from), or None."""
    if not KHAL.exists():
        return None
    cals = [d.name for d in CALENDARS.iterdir() if d.is_dir()] if CALENDARS.is_dir() else []
    if VDIR.exists():
        pairs = re.findall(r"^\[pair\s+(\S+?)\]", VDIR.read_text(), re.M)
        return tr("calendar.khal_and_vdirsyncer", pairs=', '.join(pairs) or tr("calendar.no_pairs_2"))
    if not cals:
        return None
    return tr("calendar.khal_1_calendar_on_this_computer") if len(cals) == 1 else tr("calendar.khal_calendars_on_this_computer", count=len(cals))


def main():
    ap = argparse.ArgumentParser(description="Set up the calendar pill")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--status", action="store_true", help="say whether it's set up (exit 0) or not (1), change nothing")
    opts = ap.parse_args()
    if opts.status:
        line = status()
        print(line or tr("calendar.not_set_up_yet"))
        return 0 if line else 1
    dry = opts.dry_run
    print(tr("calendar.calendar_your_calendars_synced_by_vdirsyncer"))
    if not shutil.which("khal"):
        print(tr("calendar.khal_isn_t_installed_pacman_s"))
        return 1
    if not khal_config(dry):
        return 1
    kind = sources(dry)
    if kind is None:
        print(tr("calendar.nothing_more_set_up_run_this"))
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
