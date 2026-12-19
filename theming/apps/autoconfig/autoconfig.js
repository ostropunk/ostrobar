// Installed as defaults/pref/ostrobar-autoconfig.js in the browser's folder (see ostrobar.cfg): makes
// the browser run ostrobar.cfg from its folder at start. Only root can change either file.
pref("general.config.filename", "ostrobar.cfg");
pref("general.config.obscure_value", 0);
// ostrobar.cfg needs the browser's own services (the style sheet service, a timer), which the sandbox hides
pref("general.config.sandbox_enabled", false);
