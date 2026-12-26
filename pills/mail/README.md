# Mail (`mail`)

Shows how many unread mails you have. Its card is a mail program for one account.

## Add your account

Mail from Microsoft can't be used, as it doesn't allow passwords. Gmail, Fastmail and iCloud need an app password. Create it on their website first. Google only gives app passwords to accounts with 2-step verification.

**1. Write your servers** in `~/.config/aerc/accounts.conf`. This is the settings file of the mail program aerc. Only the first account in it is used.

```ini
[Personal]
source   = imaps://ada%40example.org@imap.example.org
outgoing = smtps://ada%40example.org@smtp.example.org
from     = Ada Made-up <ada@example.org>
```

For Gmail, the servers are `imap.gmail.com` and `smtp.gmail.com`. `%40` stands for the @ in your user name. If your server uses STARTTLS, write `imap://` and `smtp://` instead. The connection is always encrypted.

**2. Save your password** in the keyring:

```sh
secret-tool store --label="ostrobar mail" service ostrobar-mail account ada@example.org
```

Write your own address, the same as in your user name above. Type the password when it asks.

**3. Click the pill** to open your mail.

If there is no password in the keyring, the pill runs the command in `source-cred-cmd` in the same file when you click **Unlock**. If that fails in a background service, a notification tells you.

## Use it

- **Rest the cursor on the pill** to see the newest unread mails.
- **Click the pill** to open your mail.
- **If you see a lock**, your keyring is locked. Click it to unlock.

**Search:** with Gmail, you search all your mail and can use Gmail's own search words, such as `from:anna has:attachment`. With other servers, you search the
open folder.

**Pictures** from the internet are hidden, because loading them tells the sender that you have opened the mail. You can show them once, or always for that sender.
Pictures that are only there to track you are never loaded.

**Attachments:** click to save and open one, or right-click to only save it. They go to your downloads folder. You can send up to 25 MB in a mail. Attachments aren't
included when you forward a mail.

**Drafts:** if you close the card while you write, the mail is saved in your Drafts folder. The next time you open the card, you can continue, leave the mail in
Drafts or discard it. You can also open it from Drafts later. It is removed when you send the mail, and goes to the trash if you discard it. A draft from another mail program isn't changed. You get a new one if you continue on it here.

**Answer from the notification** about a new mail. If the answer would go to any other address than the sender's, it isn't sent at once. You can check it in the card first.

**Links** that say one address but lead to another show where they really go.

## Shortcuts

| Key | What it does |
|---|---|
| `c` or `n` | New mail |
| `r` | Reply |
| Shift+R | Reply to all |
| `f` | Forward |
| `a` or `e` | Archive |
| Delete or `#` | Move to the trash. In the trash, you are asked if you want to delete the mail for good |
| `u` | Mark as read or unread |
| `s` | Add or remove a star |
| `j`, `k` | The next or previous mail |
| `o` | Open the first link in the paragraph |
| `/` or Ctrl+F | Search |
| Shift+U | Show only unread mail |
| F5 | Check for new mail |
| F11 or `z` | Full screen |
| Ctrl+Enter | Send the mail you are writing. You are asked first if it has no subject |

While you write, Esc asks whether to save the mail as a draft. With **Don't ask again**, your answer is used from then on. You can change it in ⚙.

You can [change the shortcuts](../../docs/reference/keys.md). There are also [commands](../../docs/reference/commands.md#the-pills).

## When the password isn't accepted

Many servers lock an account after too many wrong passwords. So the pill sends yours seldom when something is wrong, and all its connections share the same count and pauses.

| What happens | How often your password is sent |
|---|---|
| Everything works | Twice at the start: one connection does what you ask for, and one waits for new mail. Once more when one of them has been lost |
| You send a mail | Once each time, to the server that sends mail |
| The server refuses the password at the first login, or when you click **Unlock** | Once. Then not until you click **Unlock** |
| The server starts to refuse it later | At most 8 times in about two hours, whatever you click. Then not until you click **Unlock** |
| The server is busy, or hangs up during the login | After 1, 2, 4, 8, 16 and 32 minutes, and then once an hour |
| The server can't be reached | Never |
| Anything else goes wrong | At most 3 times in half a minute and 60 times in an hour, unless you click **Unlock** or **Try again** |

**Unlock** and **Try again** end a pause at once. So does a network that comes back, or a computer that wakes up. That happens at most once an hour, and never within 30 seconds of the last try.

If new mail hasn't come in after three tries, the pill shows a warning. When it stops trying, a notification tells you. If the pill runs as a background service, run `ostrobar mail unlock`
to try again.

## Use another mail program

You can get notifications about new mail without having the pill on the bar. Add it as a
[background service](../../docs/how-to/pills-together.md#share-without-showing-the-pill). Your mail then opens in the program you choose with `client`.

## Together with other pills

Turn these on under ⚙ → **Pills**. [More about sharing](../../docs/how-to/pills-together.md).

| Name | What you get |
|---|---|
| `mail.compose` | You can send a place, a link, a text or an event from another pill to put it in a new mail |
| `mail.ownNotifications` | New mail isn't added to the notification list, since you already see it in the mail pill. It still pops up |

## Settings

Change this under ⚙ → **Pills**. In `config.json`, write `{ "mail": { "client": "thunderbird" } }` instead of `"mail"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `client` | `"aerc"` | The mail program used when the pill isn't on the bar: `"aerc"`, `"thunderbird"`, or a command that takes a `mailto:` link last |
| `whenLeftUnfinished` | `"ask"` | What Esc does with a mail you are writing: `"ask"`, `"save"` (in Drafts) or `"dontSave"` |

## What it saves

It remembers addresses from your mail, to suggest them, and senders whose pictures you always show. The mail itself is only kept in memory. Your password stays in your keyring.
[More about privacy](../../docs/reference/privacy.md).

## What it needs

- `curl` and `libsecret`
- `xdg-utils`, to open attachments
- `xdg-desktop-portal`, to choose files to attach
- `aerc`, if that is your `client`
