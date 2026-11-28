#!/usr/bin/env python3
"""Sets up the mail pill: the account and its password. commands/install.py runs it (MailConfig.json's
"setup"); it can run by itself too:  python3 pills/mail/scripts/setup.py [--dry-run]

1. A Secret Service to keep the password in (KeePassXC, GNOME Keyring, KWallet): one must be running.
2. The account: the first one in aerc's ~/.config/aerc/accounts.conf, or a new one written there
   (with known settings for some providers), its password commands asking the Secret Service.
3. The password: typed here (not shown), tried against the IMAP server, and only then handed to
   the Secret Service (secret-tool store … service ostrobar-mail account <user>). It's never
   written to a file and never printed.
"""
import argparse
import configparser
import getpass
import imaplib
import os
import shutil
import ssl
import subprocess
import sys
from pathlib import Path
from urllib.parse import quote, unquote, urlparse

sys.path.insert(0, str(Path(os.environ.get("OSTROBAR_DIR") or Path(__file__).resolve().parents[3]) / "elements" / "scripts"))
import needs  # noqa: E402  (what's there: secret_service)
from lang import answer, ask, tr  # noqa: E402  (the bar's language, elements/scripts/lang.py)

ACCOUNTS = Path.home() / ".config/aerc/accounts.conf"
SERVICE = "ostrobar-mail"

# Providers whose servers are known: domain → (imap host, smtp url form, note)
PROVIDERS = {
    ("gmail.com", "googlemail.com"): ("imap.gmail.com", "smtps://{u}@smtp.gmail.com:465",
        tr("Gmail wants an app password (myaccount.google.com/apppasswords; needs 2-step verification).")),
    ("fastmail.com", "fastmail.fm"): ("imap.fastmail.com", "smtps://{u}@smtp.fastmail.com:465",
        tr("Fastmail wants an app password (Settings → Privacy & Security → Integrations).")),
    ("icloud.com", "me.com", "mac.com"): ("imap.mail.me.com", "smtp://{u}@smtp.mail.me.com:587",
        tr("iCloud wants an app-specific password (account.apple.com → Sign-In and Security).")),
    ("outlook.com", "hotmail.com", "live.com", "msn.com"): (None, None,
        tr("Microsoft's own mail no longer takes passwords over IMAP (only OAuth), which the mail pill doesn't do.")),
}


def read_account():
    cfg = configparser.ConfigParser(interpolation=None)
    cfg.read(ACCOUNTS)
    if not cfg.sections():
        return None
    name = cfg.sections()[0]
    a = cfg[name]
    src, out = urlparse(a.get("source", "")), urlparse(a.get("outgoing", ""))
    return {"name": name, "user": unquote(src.username or ""), "imap": src.hostname, "imap_port": src.port or 993,
            "smtp": out.hostname, "from": a.get("from", ""), "cred": a.get("source-cred-cmd", "")}


def new_account(dry):
    print("\n" + tr("No account in ~/.config/aerc/accounts.conf yet (aerc is the mail client the pill opens; the pill"))
    print(tr("reads its account from there). A new one:"))
    addr = answer("  " + tr("Your email address"))
    if "@" not in addr:
        print("  " + tr("That's not an address; nothing written."))
        return None
    name = answer("  " + tr("Your name, as others see it"))
    domain = addr.rsplit("@", 1)[1].lower()
    imap, smtp, note = next((v for k, v in PROVIDERS.items() if domain in k), (f"imap.{domain}", "smtps://{u}@smtp." + domain + ":465", ""))
    if note:
        print(f"  {note}")
    if imap is None:
        return None
    user = answer("  " + tr("The login name"), addr)
    imap = answer("  " + tr("The IMAP server (port 993, TLS)"), imap)
    smtp = answer("  " + tr("Sending (smtps://…:465 for TLS, smtp://…:587 for STARTTLS)"), smtp.format(u=quote(user, safe="")))
    lookup = f"secret-tool lookup service {SERVICE} account {user}"
    text = (f"\n[{answer('  ' + tr('A name for the account'), domain.split('.')[0].capitalize())}]\n"
            f"source            = imaps://{quote(user, safe='')}@{imap}:993\n"
            f"source-cred-cmd   = {lookup}\n"
            f"outgoing          = {smtp}\n"
            f"outgoing-cred-cmd = {lookup}\n"
            f"default           = INBOX\n"
            f"from              = {f'{name} <{addr}>' if name else addr}\n"
            f"cache-headers     = true\n")
    print("\n" + tr("Into %1:", ACCOUNTS) + text)
    if dry:
        print(tr("(dry run: not written)"))
    elif ask(tr("Add it to %1?", ACCOUNTS.name) if ACCOUNTS.exists() else tr("Make %1 with it?", ACCOUNTS.name)):
        ACCOUNTS.parent.mkdir(parents=True, exist_ok=True)
        fd = os.open(ACCOUNTS, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)   # aerc wants it private
        with os.fdopen(fd, "a") as f:
            f.write(text)
        os.chmod(ACCOUNTS, 0o600)
    else:
        return None
    return {"user": user, "imap": imap, "imap_port": 993}


def stored(user):
    r = subprocess.run(["secret-tool", "lookup", "service", SERVICE, "account", user], capture_output=True, text=True)
    return r.stdout.splitlines()[0] if r.returncode == 0 and r.stdout.strip() else None


def login_ok(acct, password):
    try:
        with imaplib.IMAP4_SSL(acct["imap"], acct["imap_port"], ssl_context=ssl.create_default_context(), timeout=30) as c:
            c.login(acct["user"], password)
        return True, ""
    except (imaplib.IMAP4.error, OSError) as e:
        return False, str(e) or type(e).__name__


def status():
    """The account, when aerc has one and its password is in the Secret Service, or None."""
    acct = read_account()
    if not acct or not shutil.which("secret-tool") or not stored(acct["user"]):
        return None
    return tr("%1, its password in the Secret Service", acct['from'] or acct['user'])


def main():
    ap = argparse.ArgumentParser(description="Set up the mail pill")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--status", action="store_true", help="say whether it's set up (exit 0) or not (1), change nothing")
    opts = ap.parse_args()
    if opts.status:
        line = status()
        print(line or tr("not set up yet"))
        return 0 if line else 1
    dry = opts.dry_run
    print(tr("Mail: the account and its password."))

    if not needs.secret_service():
        print(tr("No Secret Service is running, so there's nowhere to keep the password. One of:"))
        print("  " + tr("KeePassXC: Tools → Settings → Secret Service Integration, on; then in the database's"))
        print("    " + tr("settings, Secret Service Integration: the group to share (it must stay unlocked)"))
        print("  " + tr("GNOME Keyring: pacman -S gnome-keyring (it starts when asked)"))
        print(tr("Then run this again. Without it the pill uses the account's own password command."))
        return 1

    acct = read_account()
    if acct:
        print("\n" + tr("The account (from %1, [%2]): %3", ACCOUNTS, acct['name'], acct['from'] or acct['user']))
        print("  " + tr("receiving %1, sending %2", acct['imap'], acct['smtp']))
    else:
        acct = new_account(dry)
        if not acct:
            return 1

    have = stored(acct["user"])
    if have:
        ok, why = login_ok(acct, have)
        have = None
        if ok:
            print("\n" + tr("A password for %1 is in the Secret Service already, and it works.", acct['user']))
            if not ask(tr("Keep it?")):
                ok = False
        else:
            print("\n" + tr("The stored password for %1 didn't work (%2).", acct['user'], why))
        if ok:
            return 0
    else:
        print("\n" + tr("No password for %1 in the Secret Service yet.", acct['user']))

    if dry:
        print(tr("(dry run: no password asked for or stored)"))
        return 0
    for _ in range(3):
        try:
            password = getpass.getpass(tr("The password for %1 (not shown; Enter to stop): ", acct['user']))
        except EOFError:
            password = ""
        if not password:
            return 1
        ok, why = login_ok(acct, password)
        if not ok:
            print("  " + tr("The server said no: %1", why))
            continue
        r = subprocess.run(["secret-tool", "store", f"--label=Mail {acct['user']} (ostrobar)", "service", SERVICE,
                            "account", acct["user"]], input=password, text=True)
        password = None
        if r.returncode == 0:
            print(tr("Stored in the Secret Service. The mail pill picks it up by itself (or restart the bar:"))
            print(tr("commands/restart.sh)."))
            return 0
        print(tr("The Secret Service didn't take it (is it unlocked?)."))
        return 1
    return 1


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        print()
        sys.exit(130)
