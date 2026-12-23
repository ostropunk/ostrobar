// Makes the browser run ostrobar.cfg when it starts. This file is installed as defaults/pref/ostrobar-autoconfig.js in the
// browser's folder, and ostrobar.cfg in the folder itself. Only root can change them.
pref("general.config.filename", "ostrobar.cfg");
pref("general.config.obscure_value", 0);
// ostrobar.cfg needs the browser's own services for style sheets and timers. They aren't available in the sandbox.
pref("general.config.sandbox_enabled", false);
