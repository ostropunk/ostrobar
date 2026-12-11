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
import secretservice  # noqa: E402  (the keyring: elements/scripts/secretservice.py)
from language import answer, ask, tr  # noqa: E402  (the bar's language, elements/scripts/language.py)

ACCOUNTS = Path.home() / ".config/aerc/accounts.conf"
SERVICE = "ostrobar-mail"

# Providers whose servers are known: domain → (imap host, smtp url form, note)
PROVIDERS = {
    ("gmail.com", "googlemail.com"): ("imap.gmail.com", "smtps://{u}@smtp.gmail.com:465",
        tr("mail.gmail_wants_an_app_password_myaccount")),
    ("fastmail.com", "fastmail.fm"): ("imap.fastmail.com", "smtps://{u}@smtp.fastmail.com:465",
        tr("mail.fastmail_wants_an_app_password_settings")),
    ("icloud.com", "me.com", "mac.com"): ("imap.mail.me.com", "smtp://{u}@smtp.mail.me.com:587",
        tr("mail.icloud_wants_an_app_specific_password")),
    ("outlook.com", "hotmail.com", "live.com", "msn.com"): (None, None,
        tr("mail.microsoft_s_own_mail_no_longer")),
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
    print("\n" + tr("mail.no_account_in_config_aerc_accounts"))
    print(tr("mail.reads_its_account_from_there_a"))
    addr = answer("  " + tr("mail.your_email_address"))
    if "@" not in addr:
        print("  " + tr("mail.that_s_not_an_address_nothing"))
        return None
    name = answer("  " + tr("mail.your_name_as_others_see_it"))
    domain = addr.rsplit("@", 1)[1].lower()
    imap, smtp, note = next((v for k, v in PROVIDERS.items() if domain in k), (f"imap.{domain}", "smtps://{u}@smtp." + domain + ":465", ""))
    if note:
        print(f"  {note}")
    if imap is None:
        return None
    user = answer("  " + tr("mail.the_login_name"), addr)
    imap = answer("  " + tr("mail.the_imap_server_port_993_tls"), imap)
    smtp = answer("  " + tr("mail.sending_smtps_465_for_tls_smtp"), smtp.format(u=quote(user, safe="")))
    lookup = f"secret-tool lookup service {SERVICE} account {user}"
    text = (f"\n[{answer('  ' + tr('mail.a_name_for_the_account'), domain.split('.')[0].capitalize())}]\n"
            f"source            = imaps://{quote(user, safe='')}@{imap}:993\n"
            f"source-cred-cmd   = {lookup}\n"
            f"outgoing          = {smtp}\n"
            f"outgoing-cred-cmd = {lookup}\n"
            f"default           = INBOX\n"
            f"from              = {f'{name} <{addr}>' if name else addr}\n"
            f"cache-headers     = true\n")
    print("\n" + tr("mail.into", accounts=ACCOUNTS) + text)
    if dry:
        print(tr("mail.dry_run_not_written"))
    elif ask(tr("mail.add_it_to", name=ACCOUNTS.name) if ACCOUNTS.exists() else tr("mail.make_with_it", name=ACCOUNTS.name)):
        ACCOUNTS.parent.mkdir(parents=True, exist_ok=True)
        fd = os.open(ACCOUNTS, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)   # aerc wants it private
        with os.fdopen(fd, "a") as f:
            f.write(text)
        os.chmod(ACCOUNTS, 0o600)
    else:
        return None
    return {"user": user, "imap": imap, "imap_port": 993}


def stored(user):
    return secretservice.secret(SERVICE, user)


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
    # (whether it's there, not the password: reading it asks to unlock a locked keyring, a prompt
    # for a question that changes nothing)
    if not acct or not shutil.which("secret-tool") or not secretservice.has(SERVICE, acct["user"]):
        return None
    return tr("mail.its_password_in_the_secret_service", account=acct['from'] or acct['user'])


def main():
    ap = argparse.ArgumentParser(description="Set up the mail pill")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--status", action="store_true", help="say whether it's set up (exit 0) or not (1), change nothing")
    opts = ap.parse_args()
    if opts.status:
        line = status()
        print(line or tr("mail.not_set_up_yet"))
        return 0 if line else 1
    dry = opts.dry_run
    print(tr("mail.mail_the_account_and_its_password"))

    if not needs.secret_service():
        print(tr("mail.no_secret_service_is_running_so"))
        print("  " + tr("mail.keepassxc_tools_settings_secret_service_integration"))
        print("    " + tr("mail.settings_secret_service_integration_the_group"))
        print("  " + tr("mail.gnome_keyring_pacman_s_gnome_keyring"))
        print(tr("mail.then_run_this_again_without_it"))
        return 1

    acct = read_account()
    if acct:
        print("\n" + tr("mail.the_account_from", accounts=ACCOUNTS, name=acct['name'], address=acct['from'] or acct['user']))
        print("  " + tr("mail.receiving_sending", imap=acct['imap'], smtp=acct['smtp']))
    else:
        acct = new_account(dry)
        if not acct:
            return 1

    have = stored(acct["user"])
    if have:
        ok, why = login_ok(acct, have)
        have = None
        if ok:
            print("\n" + tr("mail.a_password_for_is_in_the", user=acct['user']))
            if not ask(tr("mail.keep_it")):
                ok = False
        else:
            print("\n" + tr("mail.the_stored_password_for_didn_t", user=acct['user'], why=why))
        if ok:
            return 0
    else:
        print("\n" + tr("mail.no_password_for_in_the_secret", user=acct['user']))

    if dry:
        print(tr("mail.dry_run_no_password_asked_for"))
        return 0
    for _ in range(3):
        try:
            password = getpass.getpass(tr("mail.the_password_for_not_shown_enter", user=acct['user']))
        except EOFError:
            password = ""
        if not password:
            return 1
        ok, why = login_ok(acct, password)
        if not ok:
            print("  " + tr("mail.the_server_said_no", why=why))
            continue
        r = subprocess.run(["secret-tool", "store", f"--label=Mail {acct['user']} (ostrobar)", "service", SERVICE,
                            "account", acct["user"]], input=password, text=True)
        password = None
        if r.returncode == 0:
            print(tr("mail.stored_in_the_secret_service_the"))
            print(tr("mail.commands_restart_sh"))
            return 0
        print(tr("mail.the_secret_service_didn_t_take"))
        return 1
    return 1


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        print()
        sys.exit(130)
