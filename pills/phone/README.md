# Phone (`phone`)

Shows your phone's battery. You can also send things to the phone, make it ring, and read and write SMS. The pill is faint when the phone can't be
reached.

## Connect your phone

1. Install the app KDE Connect on your phone.
2. Connect the phone to the same network as the computer.
3. Run `ostrobar setup --pill phone` and follow the instructions.

For SMS, let the app read your messages. For names instead of numbers, also let it read your contacts.

## Use it

Click the pill to:

- make the phone ring, so that you can find it
- send files, or what you have copied. A notification says when the files are being sent, or that it didn't work
- read your SMS, answer them, or write a new one
- open KDE Connect

Your SMS are read from the phone while the card is open, and are never saved on the computer. A message you have started to write is kept until the bar closes.

## Together with other pills

With `phone.send` turned on, you can send places, routes, links, text, events and pictures from other pills to the phone, and alarms can ring there.
A route opens in Google Maps, which finds its own way between the start and the end. An event is sent with its title, time, place and reminder, and nothing else. Some calendar apps, such as Etar, use their own reminder
instead.

What you send opens at once if KDE Connect is open on the phone. Otherwise you get a notification to tap. Files, and so events, always come as a
notification.
[More about sharing](../../docs/how-to/pills-together.md).

## Settings

Change this under ⚙ → **Pills**, or in `config.json`.

| Setting | Default | What it does |
|---|---|---|
| `device` | `""` | Which phone to use, if you have several. `kdeconnect-cli -l` shows their IDs. `""` is the first one that is paired |

## What it needs

- `kdeconnect`
- `libnotify`
- `xdg-desktop-portal`, to choose files
