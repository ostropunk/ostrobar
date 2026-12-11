# Put your apps in the theme

The apps that can follow the theme, and what each needs: [the themed apps](../reference/theme-apps.md).

1. Run the install helper for them: `./install.sh --apps` (choose from all), or name one:
   `./install.sh --apps qutebrowser`. It switches it on in your config, adds the line to the app's
   own config, and has the bar write the theme's files again.
2. Some need a restart of the app, or (Qt) a new login: see "When it changes" in the table.
3. **Firefox and Zen, live**: `sudo theming/apps/autoconfig/install.sh` (the helper offers it).
   Start the browser once first, so it has a profile.

**An app installed later** is noticed by the bar, which asks in a notification: **Set up** does
step 1 for you.

**In ⚙ All settings → Apps in the theme**, each installed one is on or off. Switching on one that
isn't set up yet first says what will happen (the line, in which file; the login screen: sudo), and
**Set up** then does step 1 for it in a terminal.

**Turn one off**: there, or `"themeApps": { "nvim": false }` in your config; it's back on its own colours.

`./install.sh --undo` takes the lines out again.
