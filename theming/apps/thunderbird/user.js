// Thunderbird prefs for the bar's theme (linked into the profile by theming/apply.py; applied at every start).
user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);   // read chrome/userChrome.css
// light or dark like the system (the bar's theme sets GTK's color-scheme); as a number it would override
user_pref("ui.systemUsesDarkTheme", "");
