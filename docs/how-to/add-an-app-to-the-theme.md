# Add an app to the theme

Each app that follows the theme has a template in `theming/` and a few lines in
`theming/apply.py`. When the theme changes, `apply.py` fills the templates with the theme's colours,
writes the result to `~/.local/state/ostrobar/theme/`, and tells the app to reload. The app's own
config includes (or links to) the written file.


What a template can use: [theme files](../reference/theme-files.md#the-apps-templates).

To add an app:

1. A template in `theming/`, the app's own config format with `{{…}}` where the colours go:
   ```
   # theming/foo.conf
   background = {{bg}}
   foreground = {{text}}
   accent     = {{accent}}
   ```
2. Two functions in `apply.py`, and the app in `APPS` at the bottom:
   ```python
   def foo(args):
       if args is None:                       # the app was turned off: remove what we wrote
           return remove(OUT / "foo.conf")
       return write(OUT / "foo.conf", fill("foo.conf", args))   # True if it changed

   def reload_foo(args):
       run("pkill", "-USR1", "-x", "foo")     # however the app reloads; pass if it reads at start

   APPS = { …, "foo": (foo, reload_foo) }
   ```
   `link(config, target)` puts a link in the app's config folder (and leaves a real file of the
   user's alone).
3. The app's config includes `~/.local/state/ostrobar/theme/foo.conf`.
4. `"foo": ["foo"]` (its package) in `dependencies.json`'s `themeApps`, and a row in the table in
   `docs/reference/theme-apps.md`.
5. `"foo": true` in `config.default.json`'s `themeApps`, and a row in `THEME_APPS` in
   `commands/install.py`: its program, its name, and whether it needs a line in its own config (the
   comment above the table says how). `python3 tests/themeapps_test.py` says which list lacks it.

How each existing app does it is in [developing.md](../explanation/architecture.md#the-apps-in-the-theme).
