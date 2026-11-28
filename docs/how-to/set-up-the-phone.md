# Connect your phone

The phone pill uses KDE Connect.

1. Install the KDE Connect app on the phone, and have it on the same network as the computer.
2. Run the set-up (the install helper does this when you choose the phone pill):
   ```sh
   python3 ~/.config/quickshell/ostrobar/pills/phone/scripts/setup.py
   ```
   It pairs the phone (accept on the phone) and picks it.
3. For SMS: give the app the SMS permission on the phone (and Contacts, for names).
4. Put `"phone"` on the bar if it isn't there.

More than one phone: `{ "phone": { "device": "<id>" } }`, an id from `kdeconnect-cli -l`.
