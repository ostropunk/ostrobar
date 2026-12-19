# mail

The number of unread mails, and a mail client for one account.

- **Hover**: the newest unread; a click opens one. **Click**: the client, with folders, a list, and the mail or a draft.
- **Locked keyring**: the envelope is a lock. Click it to unlock.
- **Search**: on Gmail with its search words (`from:anna has:attachment`) in all your mail; on other servers the words anywhere in the open
  folder's mails. The filters work in a search too.
- **New mail** comes into the open list by itself. While a screen reader runs the list keeps still, and the refresh button says `+2`.
- **Pictures from the web** are hidden: fetching them tells the sender that you read the mail. Show them once, or always from that sender.
  Pictures that only track are never fetched.
- **A link** whose text is another address than its own shows where it goes.
- **Attachments**: a click saves and opens one, a right click only saves it, in your download folder. Up to 25 MB together in a mail you send. A
  mail you forward goes without its attachments.
- **A draft** is kept until the bar is closed; *New* goes on with it.
- **Notifications**: a click opens the mail, *Reply* answers in the notification.
- The arrows move between the paragraphs of a mail.

## Keys

In the card, when you aren't typing in a field. Yours go in `keys.json` ([keys](../../docs/reference/keys.md)).

| Keys | |
|---|---|
| `r`, `Shift+R`, `f` | Reply, reply to all, forward |
| `c` or `n` | New mail |
| `a` or `e`; `Delete` or `#` | Archive; move to the trash |
| `u`, `s` | Read or unread; star |
| `j`, `k` | The next and the previous mail |
| `o` | The first link in the paragraph |
| `/` or `Ctrl+F`; `Shift+U` | Search; only unread |
| `F5`; `F11` or `z` | Check for new mail; full screen |

While writing: `Ctrl+Enter` sends, `Esc` discards the draft.

## Without the envelope

As a service (`"services": ["mail"]`) new mail comes as notifications. Opening one, `mail toggle`, `mail compose` and *Send to → Mail* then go to
the program in the `client` setting.

Settings: [MailConfig.json](MailConfig.json).

## Commands

`ostrobar-rs mail <command>`: `toggle`, `compose`, `fullscreen`, `unlock`.

## The account

The first one in aerc's `~/.config/aerc/accounts.conf`, over IMAP and SMTP: `imaps://` and `smtps://` with TLS from the start, `imap://` and
`smtp://` with STARTTLS. Nothing is sent unencrypted, or to a server whose certificate isn't valid.

```ini
[Personal]
source   = imaps://ada%40example.org@imap.example.org
outgoing = smtps://ada%40example.org@smtp.example.org
from     = Ada Made-up <ada@example.org>
```

The password is in your keyring:

```sh
secret-tool store --label="ostrobar mail" service ostrobar-mail account ada@example.org
```

Without one there, unlocking runs the account's `source-cred-cmd`. Gmail, Fastmail and iCloud need an app password. Microsoft's mail takes no
passwords over IMAP, and can't be used.

Unlocked, the password is in the pill's memory alone. Your other programs can't read it there, and it's in no crash report.

## What it keeps

The addresses in your mail, for suggestions, and the senders whose pictures are always shown: in the pill's state folder. ⚙ → Privacy → Forget
everything deletes them. Mails are in memory only.

Needs `libsecret` and `curl`; a portal for the file chooser; aerc for the default `client`.
