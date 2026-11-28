// Zen prefs for the bar's theme (linked into the profile by theming/apply.py; applied at every start).
user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);   // read chrome/userChrome.css
// light or dark like the system (the bar's theme sets GTK's color-scheme), the browser and the pages
user_pref("browser.theme.toolbar-theme", 2);
user_pref("browser.theme.content-theme", 2);
// ui.systemUsesDarkTheme as a number overrides the system (0 light, 1 dark; an older version of
// this file set 1). It has no default, so a string replaces the saved number, and Zen, which reads
// it as a number, finds none: it follows the system.
user_pref("ui.systemUsesDarkTheme", "");
