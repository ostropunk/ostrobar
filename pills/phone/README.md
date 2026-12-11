# phone

Your phone through KDE Connect, with its battery.

## Using it

- **Hover or click**: ring it, send it files or the clipboard, read and answer SMS, write a new one.
- **From other pills** (their Send to… rows, while the phone is reachable): a place opens in the
  phone's map, a link in its browser, a text is shared, an event comes as a file its calendar
  app adds, and pictures (a screenshot, or Snaps' Send To…) are saved there.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `device` | `""` | a device id from `kdeconnect-cli -l`; "" = the first paired phone |

In your `config.json`: `{ "phone": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `phone ring` | ring it |
| `phone status` | reachable, battery |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `kdeconnect`, `python`, `python-gobject`, `python-jeepney`, `systemd`, `xdg-desktop-portal`, `xdg-desktop-portal-gtk`.

Set-up: `python3 pills/phone/scripts/setup.py` (the install helper runs it when you choose the pill).

`python3 commands/check.py` says what's missing.
<!-- /generated -->

The KDE Connect app on the phone, paired, on the same network; for SMS the app's SMS permission (and Contacts, for names).

## How it works

KDE Connect over D-Bus (`busctl`). `Phone.qml` reads reachable / battery every 20 s (opening the card while it's away searches again: `kdeconnect-cli --refresh`). Ring = `findmyphone.ring`, a ping (a `notification` through Share: the clock's alarm) = `ping.sendPing`, files = `share.shareUrls`, clipboard = `clipboard.sendClipboard`. SMS through `scripts/phone.py` (jeepney): `threads`, `thread <id>` (requestConversation, then the conversationUpdated signals until conversationLoaded), `reply`, `send` (the message on stdin: a command line anyone on the computer can read); only while the card is open, nothing kept; and `event`: an event another pill sends (Share, `text/calendar`) goes to the phone as a `.ics` file (`share.shareUrl`), written to the runtime dir (gone at logout). A panel under the bar at its box (a card's top row would run under the next box).
