// Firefox prefs for the bar's theme (linked into the profile by theming/apply.py; applied at every start).
user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);   // read chrome/userChrome.css
// light or dark like the system (the bar's theme sets GTK's color-scheme), the browser and the pages
user_pref("browser.theme.toolbar-theme", 2);
user_pref("browser.theme.content-theme", 2);
// as a number this would override the system: a string, which Firefox can't read as one, makes it follow
user_pref("ui.systemUsesDarkTheme", "");
