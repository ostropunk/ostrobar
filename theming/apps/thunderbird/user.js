// Settings that Thunderbird needs to follow the bar's theme. The bar links this file into the profile, and Thunderbird reads it at every start.
user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);   // makes it read chrome/userChrome.css
// Makes Thunderbird light or dark as the system is. The bar's theme sets that with GTK's color-scheme. A number here would be used
// instead, but Thunderbird can't read a string as a number.
user_pref("ui.systemUsesDarkTheme", "");
