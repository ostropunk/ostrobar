# phone

The phone's battery, through KDE Connect. It's faint while the phone can't be reached.

Its card:

- rings the phone, sends it files or what you've copied, and opens KDE Connect;
- shows its SMS conversations. Choose one to read and answer it, or write to a number. What you've begun to write is kept until the bar closes, also when it couldn't be sent.

Other pills can send it places, links, text, events and pictures, and the clock an alarm, once `"phone.send"` is turned on and while the phone can be
reached.

The phone needs the KDE Connect app, paired with this computer and on the same network: `kdeconnect-app` pairs them. SMS needs the app's permission for them, and names need the
one for contacts.

SMS are read from the phone while the card is open, and never saved here.

Settings: [PhoneConfig.json](PhoneConfig.json). Commands: [commands.md](../../docs/reference/commands.md).
