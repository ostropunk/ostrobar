// Settings that Zen needs to follow the bar's theme. The bar links this file into the profile, and Zen reads it at every start.
user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);   // makes it read chrome/userChrome.css
// Makes the browser and the pages light or dark as the system is. The bar's theme sets that with GTK's color-scheme.
user_pref("browser.theme.toolbar-theme", 2);
user_pref("browser.theme.content-theme", 2);
// A number in ui.systemUsesDarkTheme (0 for light, 1 for dark) would be used instead of the system's setting, and an older version of
// this file set it to 1. The setting has no default, so a string replaces the saved number. Zen can't read a string as a number,
// so it follows the system.
user_pref("ui.systemUsesDarkTheme", "");
