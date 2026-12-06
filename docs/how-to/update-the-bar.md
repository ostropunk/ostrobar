# Update the bar

ostrobar is a git clone of its repository (`~/.config/quickshell/ostrobar`), and an update is the newer
version of it. Your own files (`~/.config/ostrobar/`: your config, themes and pills) are outside it,
so an update never touches them.

## When the bar tells you

About two minutes after the bar starts, and then every 12 hours, it asks the repository it came from
whether there's a newer version. When there is, a notification says so, with the headlines of what's
new in it:

1. To read more first, click **What's new**: a window shows those changes in full, with links to
   the guides about them. Esc closes it; Enter, or its **Update**, updates.
2. Click **Update** in the notification.
3. The bar puts the new version in and starts again a moment later. Your notifications and settings
   stay.
4. Once it's back, a notification "ostrobar was updated" lists what came in; its **What's new** opens
   the same window. You get this one after a `git pull` by hand too.

Each new version is told once while the bar runs. Closing the notification leaves it for later: the
next time the bar starts (a login, a restart) it tells you again, and you can always update yourself
(below).

If the update doesn't go through, a notification says why, and the bar stays on the version it had.

## Check now, or update yourself

- `ostrobar barUpdates check`: looks now and tells what it found (up to date, an update, or why it
  couldn't look).
- `ostrobar barUpdates update`: puts an update in now, as **Update** in the notification does.
- `ostrobar barUpdates news`: the **What's new** window: of the update waiting, or else of the last
  one that came in.
- By hand, in a terminal: `git -C ~/.config/quickshell/ostrobar pull --ff-only`. The bar starts
  again by itself once its files change.

## When it doesn't update by itself

The bar only moves forward to the new version. It leaves the folder alone when you changed files in
it or made commits of your own there: then the notification says to update by hand, and the merge is
yours. Its **What's new** still shows what the new version brings. It does nothing on a copy that isn't a git clone, or one that follows no branch.

## Turn it off

Put `"checkUpdates": false` in your `config.json`. The bar then never asks; update with `git pull`
when you like.

Each check is a `git fetch` from the repository's server (GitHub, for most): the server sees your
computer's address, as with any download. Nothing else is sent.
