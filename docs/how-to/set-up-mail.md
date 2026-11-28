# Set up mail

The mail pill reads and sends mail for one account. You need the account's IMAP and SMTP access
and, for Gmail, Fastmail or iCloud, an app password (not your normal one). Microsoft's own mail
(Outlook, Hotmail) doesn't take passwords over IMAP, so it can't be used.

1. Make sure a keyring runs: KeePassXC with its Secret Service on, or GNOME Keyring.
2. Run the set-up (the install helper does this when you choose the mail pill):
   ```sh
   python3 ~/.config/quickshell/ostrobar/pills/mail/scripts/setup.py
   ```
   It finds your aerc account or writes one (it knows Gmail's, Fastmail's and iCloud's servers),
   asks for the password without showing it, tries it against the server, and only then puts it in
   the keyring.
3. Put `"mail"` on the bar ([change the bar](change-the-bar.md)) if it isn't there.
4. Click the envelope. A lock on it means the keyring is locked: click to unlock.

**By hand instead**: an account in `~/.config/aerc/accounts.conf` (the first one is used), and the
password in the keyring:

```sh
secret-tool store --label="ostrobar mail" service ostrobar-mail account <your IMAP user name>
```

**Attachments**: the file chooser should float above the mail panel. Add a window rule for its
title, `ostrobar-attach-dialog`, in `hyprland.lua`.

The client's keys: [the mail pill](../../pills/mail/README.md).
