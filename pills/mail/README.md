# mail

The number of unread mails, and a full mail client for one account.

## Using it

- **Hover**: the newest unread.
- **Click**: the mail client. Until the keyring is unlocked the envelope shows a lock: click it.
- **Filters** over the list of messages: All · Unread · Starred · With attachments (in a search
  too). Shift+U switches between Unread and All.
- **Search**: on Gmail with its search words (`from:anna has:attachment`) over all your mail; on any
  other server the words anywhere in the messages of the folder you're in.
- **Sent mail** is saved under Sent (Gmail does that by itself).
- **Keys** in the client (when you're not typing in a field): ↑↓ or j/k move · Enter opens · r reply · R reply all · f forward · c new mail · a archive · Del delete · u read/unread · Shift+U unread only · s star · / search · z or F11 full screen · Esc closes. While writing: Tab / Shift+Tab between the fields, Ctrl+Enter sends, Esc cancels.
- **Send to → Mail** (the extra `mail.compose`): a place, link, text or event from another pill as a new mail.
- **As a background service** (⚙ → Pills, or config.json `"services": ["mail"]`): no envelope on the
  bar, but new mail still comes as notifications. Their Open, `mail toggle`, `mail compose` and Send to
  → Mail go to your mail client (the `client` setting) instead of the envelope's.
- **Attach** opens the file chooser: several files at a time, up to 25 MB together. A forwarded mail doesn't bring the original's attachments.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `client` | `"aerc"` | the mail client used while the envelope isn't on a bar (a background service): "aerc" (in a terminal), "thunderbird", or a command that takes a mailto: link as its last argument |

In your `config.json`: `{ "mail": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `mail toggle` | the client |
| `mail compose` | a new mail |
| `mail fullscreen` | full screen |
| `mail unlock` | unlock the keyring |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `python`, `python-gobject`, `python-jeepney`, `libsecret`, `xdg-utils`, `aerc`, `xdg-desktop-portal`, `xdg-desktop-portal-gtk`.

Set-up: `python3 pills/mail/scripts/setup.py` (the install helper runs it when you choose the pill).

`python3 commands/check.py` says what's missing.
<!-- /generated -->

- **The account**: the first one in aerc's `~/.config/aerc/accounts.conf` (IMAP and SMTP; `smtps://` for TLS on port 465, `smtp://` for STARTTLS on 587).
- **The password**: in your keyring (the Secret Service: KeePassXC or GNOME Keyring), never in a file. Without one there, clicking the lock runs the account's `source-cred-cmd`. By hand: `secret-tool store --label="ostrobar mail" service ostrobar-mail account <your IMAP user name>`.
- Gmail, Fastmail and iCloud want an app password. Microsoft's own mail (Outlook, Hotmail) doesn't take passwords over IMAP and can't be used.
- The file chooser stays above the mail panel with a window rule that floats it (its title is `ostrobar-attach-dialog`); the dotfiles' `hyprland.lua` has one.

## How it works

`Mail.qml` and `scripts/mail.py` (IMAP/SMTP). `mail.py` runs on its own and serves the bar over `$XDG_RUNTIME_DIR/ostrobar-mail.sock`: the bar starts it when nothing listens, a reload just reconnects (no new keyring prompt), and it quits a minute after the last bar is gone. Its log is `mail.log` in the bar's state folder. The file chooser is the portal's (`elements/scripts/pickfiles.py`; zenity when no portal answers); full screen steps down while it's up.
