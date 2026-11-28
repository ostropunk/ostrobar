# Set up the calendar

The calendar pill shows your calendars through khal, synced by vdirsyncer.

1. Run the set-up (the install helper does this when you choose the calendar pill):
   ```sh
   python3 ~/.config/quickshell/ostrobar/pills/calendar/scripts/setup.py
   ```
2. Choose where your calendars come from:
   - **an online calendar (CalDAV)**: Nextcloud, Fastmail, iCloud, mailbox.org, Posteo …. Give the
     address and your user name; the password is tried, then kept in your keyring, never in a file.
   - **Google**: Google wants your own OAuth client; the set-up shows the steps, then Google asks you
     in the browser.
   - **only this computer**: a calendar folder, no syncing.
3. It makes khal's config if you have none (an existing one is only checked for dates as
   YYYY-MM-DD, which the pill needs), syncs once, and starts `vdirsyncer.timer` (every 15 minutes).
4. Put `"calendar"` on the bar if it isn't there. New events go in `defaultCalendar`
   ([its settings](../../pills/calendar/README.md#settings)).

`--status` tells you whether it's set up; `--dry-run` only shows what it would do.
