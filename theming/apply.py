#!/usr/bin/env python3
"""Give other apps the bar's theme: fill each app's templates in this folder with the theme's
colours, write them to ~/.local/state/ostrobar/theme/ and make the app reload them.

Theme.qml runs it at start and whenever the theme changes (a switch, an edit of the theme file):

    apply.py '{"theme": "everforest/dark", "light": false, "colors": {"bg": "#2d353b", …},
               "apps": ["kitty", "hyprland", "gtk"]}'

"colors" are the theme's colours, resolved (every name in its "colors": bg, text, accent, the hues …).
"light" is the theme's "light". "apps" is config.json's "themeApps". An app whose files would come
out the same is left alone; an app that isn't in "apps" gets its files removed (and reloads), so
it's back on its own config.

In a template, {{name}} is a colour as #rrggbb, {{name:hex}} as rrggbb (Hyprland's rgba(…)) and
{{name:rgb}} as r,g,b (KDE colour schemes), {{name:dim}} darker (a fifth; on a light theme a little); {{font}}, {{monoFont}}, {{fontSize}}, {{icons}} the
theme's "desktop" (themes/base.json), {{nvim}} its nvim colour scheme, {{barFont}} the bar's font;
{{theme}} is the theme's name, {{app}} the app (where a template serves several), {{scheme}} "light" or "dark", {{adw}} adw-gtk3 or adw-gtk3-dark.
How each app picks the files up: docs/developing.md, "The apps in the theme"; adding one:
docs/how-to/add-an-app-to-the-theme.md.
"""
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "elements" / "scripts"))
import paths  # noqa: E402  (the bar's folders: elements/scripts/paths.py)

HERE = Path(__file__).resolve().parent
HOME = Path.home()
OUT = paths.state() / "theme"
CONFIG = paths.home("config")
THEMES = paths.home("data") / "themes"


def desktop(args):
    """The apps' font and icon theme, from the theme's "desktop" (themes/base.json), and the bar's
    own font: as template values."""
    d = args.get("desktop") or {}
    font, icons = d.get("font") or {}, d.get("icons") or {}
    family = font.get("family", "Sans")
    return {"font": family, "monoFont": font.get("monospace", family), "fontSize": str(font.get("size", 11)),
            "icons": icons.get("light" if args["light"] else "dark", "hicolor"),
            "barFont": args.get("barFont") or family, "nvim": d.get("nvim") or "default"}


def live():
    """This run is in your account's own home (not a test's throwaway one), or asked to act as if."""
    import pwd
    if os.environ.get("OSTROBAR_LIVE") == "1":
        return True
    try:
        return Path.home().resolve() == Path(pwd.getpwuid(os.getuid()).pw_dir).resolve()
    except (KeyError, OSError):
        return True


def run(*cmd):
    subprocess.run(cmd, check=False, capture_output=True)


def fill(template, args, **extra):
    values = {"theme": args["theme"], "scheme": "light" if args["light"] else "dark",
              "adw": "adw-gtk3" if args["light"] else "adw-gtk3-dark", **desktop(args), **extra}

    def sub(m):
        name, fmt = m.group(1), m.group(2)
        if name in values:
            return values[name]
        if name not in args["colors"]:
            raise KeyError(f"no colour {name!r}")
        c = args["colors"][name].lstrip("#").lower()
        if fmt == "rgb":
            return ",".join(str(int(c[i:i + 2], 16)) for i in (0, 2, 4))
        if fmt == "dim":    # darker, for a frame around something in this colour (a light theme: a little)
            k = 0.94 if args["light"] else 0.78
            return "#" + "".join(f"{round(int(c[i:i + 2], 16) * k):02x}" for i in (0, 2, 4))
        return c if fmt == "hex" else "#" + c
    return re.sub(r"\{\{\s*(\w+)(?::(\w+))?\s*\}\}", sub, (HERE / template).read_text())


def write(path, text):
    """Write path if it would change; True if it did."""
    if path.exists() and not path.is_symlink() and path.read_text() == text:
        return False
    if path.is_symlink():
        path.unlink()
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    return True


def remove(*paths):
    """Remove the files there are; True if any was."""
    gone = False
    for p in paths:
        if p.is_symlink() or p.is_file():
            p.unlink()
            gone = True
    return gone


def link(config, target):
    """Make config a link to target; True if it changed. A file of the user's own (not a link)
    is left alone."""
    if config.is_symlink():
        if config.readlink() == target:
            return False
        config.unlink()
    elif config.exists():
        print(f"{config}: not changed, it's a file of its own (move it away to let the theme in)",
              file=sys.stderr)
        return False
    config.parent.mkdir(parents=True, exist_ok=True)
    config.symlink_to(target)
    return True


def unlink(config, target):
    if config.is_symlink() and config.readlink() == target:
        config.unlink()


# ── kitty: kitty.conf includes the file; SIGUSR1 makes every kitty re-read its config ──

def kitty(args):
    if args is None:
        return remove(OUT / "kitty.conf")
    return write(OUT / "kitty.conf", fill("kitty.conf", args))


def reload_kitty(args):
    run("pkill", "-USR1", "-x", "kitty")


# ── Hyprland: hyprland.lua runs the file when it loads; `hyprctl eval` sets it live ──

def hyprland(args):
    if args is None:
        return remove(OUT / "hyprland.lua")
    return write(OUT / "hyprland.lua", fill("hyprland.lua", args))


def reload_hyprland(args):
    if args is None:    # back to hyprland.lua's own colours
        run("hyprctl", "reload", "config-only")
    else:
        run("hyprctl", "eval", f'dofile("{OUT / "hyprland.lua"}")')


# ── GTK ──
# GTK 3: a theme of its own, "Ostrobar" (~/.local/share/themes/Ostrobar), whose gtk.css is a link to
# gtk-3.css: adw-gtk3(-dark) with the colours on top. GTK 3 re-reads a theme when the theme's name
# changes, so open windows follow (the name goes to adw-gtk3 and back).
# GTK 4 / libadwaita: ~/.config/gtk-4.0/gtk.css, a link to gtk-4.css. libadwaita reads it only when
# an app starts, so the colours are in a block for the light and one for the dark colour scheme
# (the last light and the last dark theme): an open app that flips scheme then shows plain
# Adwaita in the other one, not this theme's colours on the wrong scheme. color-scheme
# (prefer-light / prefer-dark) flips libadwaita apps live.

GTK3_THEME = THEMES / "Ostrobar"
GTK4_CONFIG = CONFIG / "gtk-4.0/gtk.css"
# what earlier setups left: an older version of this linked gtk-3.0/gtk.css; the old GTK theme
# (Everforest-Everbar) linked gtk-4.0's gtk-dark.css and assets (libadwaita would load them over ours)
GTK_LEFTOVERS = [CONFIG / "gtk-3.0/gtk.css", CONFIG / "gtk-4.0/gtk-dark.css", CONFIG / "gtk-4.0/assets"]
INDEX = "[Desktop Entry]\nType=X-GNOME-Metatheme\nName=Ostrobar\nComment=The bar's theme on adw-gtk3, written by ostrobar/theming/apply.py\n\n[X-GNOME-Metatheme]\nGtkTheme=Ostrobar\n"


def gtk(args):
    if args is None:
        unlink(GTK4_CONFIG, OUT / "gtk-4.css")
        if GTK3_THEME.exists():
            shutil.rmtree(GTK3_THEME)
        return remove(*(OUT / f for f in ("gtk-3.css", "gtk-4.css", "gtk-4-light.css", "gtk-4-dark.css")))
    changed = False
    for left in GTK_LEFTOVERS:
        if left.is_symlink() and ("/themes/" in str(left.readlink()) or left.readlink() == OUT / "gtk-3.css"):
            left.unlink()
            changed = True
    changed |= write(OUT / "gtk-3.css", fill("gtk3.css", args))
    changed |= write(GTK3_THEME / "index.theme", INDEX)
    changed |= link(GTK3_THEME / "gtk-3.0/gtk.css", OUT / "gtk-3.css")
    scheme = "light" if args["light"] else "dark"
    changed |= write(OUT / f"gtk-4-{scheme}.css", fill("gtk4.css", args))
    parts = [OUT / f"gtk-4-{s}.css" for s in ("dark", "light")]
    changed |= write(OUT / "gtk-4.css", "\n".join(p.read_text() for p in parts if p.exists()))
    changed |= link(GTK4_CONFIG, OUT / "gtk-4.css")
    # the settings may be off even though the files aren't (set elsewhere, or a new font): check them too
    want = gtk_settings(args)
    return changed or any(gsettings_get(k) != v for k, v in want.items())


def gsettings_get(key):
    return subprocess.run(["gsettings", "get", "org.gnome.desktop.interface", key],
                          capture_output=True, text=True).stdout.strip().strip("'")


def gtk_settings(args):
    d = desktop(args)
    return {"color-scheme": "prefer-light" if args["light"] else "prefer-dark", "icon-theme": d["icons"],
            "font-name": f"{d['font']} {d['fontSize']}", "monospace-font-name": f"{d['monoFont']} {d['fontSize']}"}


def reload_gtk(args):
    light = args is not None and args["light"]
    adw = "adw-gtk3" if light else "adw-gtk3-dark"
    name = adw if args is None else "Ostrobar"
    gs = ["gsettings", "set", "org.gnome.desktop.interface"]
    want = gtk_settings(args) if args is not None else {"color-scheme": "prefer-dark"}
    for key, value in want.items():
        run(*gs, key, value)
    run(*gs, "gtk-theme", adw)
    run(*gs, "gtk-theme", name)
    for ini in (CONFIG / "gtk-3.0/settings.ini", CONFIG / "gtk-4.0/settings.ini"):
        if ini.exists():
            text = ini.read_text()
            text = re.sub(r"(?m)^gtk-theme-name=.*$", f"gtk-theme-name={name}", text)
            if args is not None:
                text = re.sub(r"(?m)^gtk-icon-theme-name=.*$", f"gtk-icon-theme-name={want['icon-theme']}", text)
                text = re.sub(r"(?m)^gtk-font-name=.*$", f"gtk-font-name={want['font-name']}", text)
            text = re.sub(r"(?m)^gtk-application-prefer-dark-theme=.*$",
                          f"gtk-application-prefer-dark-theme={0 if light else 1}", text)
            ini.write_text(text)


# ── Qt: qt6ct-kde (Qt 6) and qt5ct (Qt 5), both chosen by QT_QPA_PLATFORMTHEME=qt5ct (hyprland.lua;
# qt6ct answers to that name too). Qt 6 gets a KDE colour scheme (qt.colors), which qt6ct-kde also
# hands to KDE apps; Qt 5 a qt5ct one (qt5ct-colors.conf). Each tool's own config (qt6ct.conf,
# qt5ct.conf: style … as set in its GUI) only gets its colour scheme, icon theme and fonts set here,
# written whole into place (a rename), which their folder watchers see: open apps follow (after
# about 3 s, their timer). KDE apps keep a colour scheme they read by its path, so the Qt 6 scheme
# alternates between two names (qt-1.colors, qt-2.colors): each switch is a new path.

# (config, template, the scheme's file names, how Qt writes a font: QFont::toString of Qt 6 / Qt 5)
QT = [(CONFIG / "qt6ct/qt6ct.conf", "qt.colors", ["qt-1.colors", "qt-2.colors"], "{},{},-1,5,400,0,0,0,0,0,0,0,0,0,0,1"),
      (CONFIG / "qt5ct/qt5ct.conf", "qt5ct.conf", ["qt5ct-colors.conf"], "{},{},-1,5,50,0,0,0,0,0")]


def qt_conf(conf, sections):
    """Set keys in conf's sections ({"Appearance": {key: value}}), keeping everything else;
    written whole (a rename)."""
    lines = conf.read_text().splitlines() if conf.exists() else ["[Appearance]", "style=Fusion"]
    for name, values in sections.items():
        if f"[{name}]" not in lines:
            lines += ["", f"[{name}]"]
        start = lines.index(f"[{name}]") + 1
        end = next((i for i in range(start, len(lines)) if lines[i].startswith("[")), len(lines))
        section = [l for l in lines[start:end] if l.split("=", 1)[0] not in values]
        while section and not section[-1]:
            section.pop()
        lines[start:end] = section + [f"{k}={v}" for k, v in values.items()] + ([""] if end < len(lines) else [])
    conf.parent.mkdir(parents=True, exist_ok=True)
    tmp = conf.with_name(conf.name + ".ostrobar")
    tmp.write_text("\n".join(lines) + "\n")
    tmp.replace(conf)


def qt(args):
    if args is None:
        gone = False
        for conf, _, outs, _ in QT:
            if remove(*(OUT / o for o in outs)) and conf.exists():
                qt_conf(conf, {"Appearance": {"custom_palette": "false"}})
                gone = True
        return gone
    changed = False
    d = desktop(args)
    for conf, template, outs, font in QT:
        text = conf.read_text() if conf.exists() else ""
        # the file the config names now; a change goes to the next name
        now = next((OUT / o for o in outs if f"\ncolor_scheme_path={OUT / o}\n" in f"\n{text}"), None)
        colors = fill(template, args)
        if now is not None and now.exists() and now.read_text() == colors:
            path = now
        else:
            path = OUT / outs[(outs.index(now.name) + 1) % len(outs) if now is not None else 0]
        new = write(path, colors)
        sections = {"Appearance": {"custom_palette": "true", "color_scheme_path": str(path), "icon_theme": d["icons"]},
                    "Fonts": {"general": '"' + font.format(d["font"], d["fontSize"]) + '"',
                              "fixed": '"' + font.format(d["monoFont"], d["fontSize"]) + '"'}}
        if new or path != now or any(f"\n{k}={v}\n" not in f"\n{text}" for s in sections.values() for k, v in s.items()):
            qt_conf(conf, sections)
            changed = True
    return changed


def reload_qt(args):
    pass    # the tools see their config change by themselves


# ── Firefox-based apps (Firefox, Zen, Thunderbird): the profile's chrome/ostrobar.css, a link to <app>.css here:
# the --ob-* colours (mozilla.css) for the last dark and the last light theme, each in
# @media (prefers-color-scheme: …). The app's userChrome.css, userContent.css and user.js
# (apps/<app>/ here) are linked into the profile too, and use it. The app reads them only at start,
# but follows the system's light / dark at once (user.js), so like libadwaita an open one flips to
# the other block and shows a new theme after a restart; the autoconfig (apps/autoconfig, Firefox and Zen) also
# loads the file again whenever it changes: live. A profile appears at the app's first start: until
# then there's nothing to link (the next theme switch or bar start does it).

def mozilla_profile(base):
    """The profile the app starts with: [Install…] Default= in installs.ini, else profiles.ini's default."""
    try:
        rel = next(l.split("=", 1)[1] for l in (base / "installs.ini").read_text().splitlines() if l.startswith("Default="))
    except (OSError, StopIteration):
        rel, path = None, None
        for l in (base / "profiles.ini").read_text().splitlines() if (base / "profiles.ini").exists() else []:
            if l.startswith("Path="):
                path = l.split("=", 1)[1]
            elif l == "Default=1" and path:
                rel = path
                break
    return base / rel if rel and (base / rel).is_dir() else None


def profiles_in(*bases):
    """The first of these folders with a profiles.ini (a newer XDG place first), else the last (the
    older place, where the app makes its first profile)."""
    return next((b for b in bases if (b / "profiles.ini").exists()), bases[-1])


def mozilla(app, base, title, rules=None, like=None):
    """The files function for one Firefox-based app, its profiles in base (~/.mozilla/firefox, ~/.zen, ~/.thunderbird).
    like: a Firefox fork that takes another app's files in apps/ (LibreWolf, Floorp, Waterfox: Firefox's).
    rules: a template with the app's own CSS using the roles, put after them in the scheme's block (the
    colours come from ostrobar.css alone, so without it the app has its own look, and a scheme without a
    theme yet keeps the app's own colours). Off, the links go (ours only: a file of your own stays)."""
    mine = HERE / "apps" / (like or app)
    own = [("chrome/userChrome.css", mine / "userChrome.css"),
           ("chrome/userContent.css", mine / "userContent.css"),
           ("user.js", mine / "user.js")]
    def files(args):
        prof = mozilla_profile(base)
        link_at = prof / "chrome/ostrobar.css" if prof else None
        if args is None:
            gone = False
            if prof:
                for at, target in [("chrome/ostrobar.css", OUT / f"{app}.css")] + own:
                    gone |= (prof / at).is_symlink() and (prof / at).readlink() == target
                    unlink(prof / at, target)
            return remove(*(OUT / f"{app}{s}.css" for s in ("", "-dark", "-light"))) or gone
        if prof is None:
            if base.is_dir():   # no folder at all: not installed (or never started), nothing to say
                print(f"{app}: no {title} profile found ({base})", file=sys.stderr)
            return False
        scheme = "light" if args["light"] else "dark"
        text = fill("mozilla.css", args, app=title)
        if rules:   # only in this scheme, like the colours: the other one keeps the app's own look until it has some
            text += ('\n@-moz-document url-prefix("chrome:"), url-prefix("about:") {\n'
                     f"@media (prefers-color-scheme: {scheme}) {{\n\n{fill(rules, args)}\n}}\n}}\n")
        changed = write(OUT / f"{app}-{scheme}.css", text)
        parts = [OUT / f"{app}-{s}.css" for s in ("dark", "light")]
        changed |= write(OUT / f"{app}.css", "\n".join(p.read_text() for p in parts if p.exists()))
        changed |= link(link_at, OUT / f"{app}.css")
        for at, target in own:
            changed |= link(prof / at, target)
        return changed
    return files


def reload_mozilla(args):
    pass    # light / dark follows GTK's color-scheme (the portal); the colours at the next start (or live: autoconfig)


# ── starship: ~/.config/starship.toml (the dotfiles') with the theme's colours as its
# [palettes.ostrobar], written to starship.toml here; .bash_profile points STARSHIP_CONFIG at it when
# it's there. starship reads its config at every prompt: the next prompt has the colours. (A shell
# started before the file was there keeps ~/.config/starship.toml, Everforest.)

def starship(args):
    if args is None:
        return remove(OUT / "starship.toml")
    own = CONFIG / "starship.toml"
    base = own.read_text() if own.exists() else ""      # none of your own (a fresh install): starship's defaults
    # its own [palettes.ostrobar] out (up to the next table or the end), the theme's in
    base = re.sub(r"(?ms)^\[palettes\.ostrobar\]\n.*?(?=^\[|\Z)", "", base).rstrip() + "\n\n"
    return write(OUT / "starship.toml", base + fill("starship.toml", args))


def reload_starship(args):
    pass    # read at every prompt


# ── cava: ~/.config/cava/themes/ostrobar, a link to cava here (cava's config: theme = 'ostrobar');
# SIGUSR2 makes a running cava reload its colours.

CAVA_THEME = CONFIG / "cava/themes/ostrobar"


def cava(args):
    if args is None:
        unlink(CAVA_THEME, OUT / "cava")
        return remove(OUT / "cava")
    return write(OUT / "cava", fill("cava", args)) | link(CAVA_THEME, OUT / "cava")


def reload_cava(args):
    run("pkill", "-USR2", "-x", "cava")


# ── fastfetch: fastfetch-logo.txt here, the ostrobar pill in the theme's colours (elements/scripts/pillart.py),
# and fastfetch.jsonc, a config with it as the logo and the keys in the accent. Without a config of
# your own, ~/.config/fastfetch/config.jsonc is a link to it; with one, its "logo" can point at the
# logo file (docs/reference/theme-apps.md). Read at every run: nothing to reload.

FASTFETCH_CONFIG = CONFIG / "fastfetch/config.jsonc"
FASTFETCH_MODULES = ["title", "separator", "os", "host", "kernel", "uptime", "packages", "shell", "display",
                     "de", "wm", "wmtheme", "theme", "icons", "font", "cursor", "terminal", "terminalfont",
                     "cpu", "gpu", "memory", "swap", "disk", "localip", "battery", "poweradapter", "locale",
                     "break", "colors"]


def fastfetch(args):
    if args is None:
        unlink(FASTFETCH_CONFIG, OUT / "fastfetch.jsonc")
        return remove(OUT / "fastfetch-logo.txt", OUT / "fastfetch.jsonc")
    sys.path.insert(0, str(HERE.parent / "elements" / "scripts"))
    import pillart
    rgb = lambda k: tuple(int(args["colors"][k].lstrip("#")[i:i + 2], 16) for i in (0, 2, 4))    # noqa: E731
    sgr = lambda k: "38;2;%d;%d;%d" % rgb(k)     # noqa: E731
    logo, width = pillart.still(rgb)
    config = json.dumps({
        "$schema": "https://github.com/fastfetch-cli/fastfetch/raw/dev/doc/json_schema.json",
        "logo": {"type": "file-raw", "source": str(OUT / "fastfetch-logo.txt"), "width": width, "height": len(logo),
                 "padding": {"top": 1, "left": 2, "right": 3}},
        # a line too long for the terminal is cut at its edge, not wrapped under the pill
        "display": {"color": {"keys": sgr("accent"), "title": "1;" + sgr("highlight")}, "disableLinewrap": True},
        # fastfetch's own (fastfetch --gen-config): a config without them shows only the logo
        "modules": FASTFETCH_MODULES,
    }, indent=4)
    return (write(OUT / "fastfetch-logo.txt", "\n".join(logo) + "\n")
            | write(OUT / "fastfetch.jsonc", "// written by ostrobar (theming/apply.py), in the bar's theme\n" + config + "\n")
            | (not FASTFETCH_CONFIG.with_suffix(".json").exists() and link(FASTFETCH_CONFIG, OUT / "fastfetch.jsonc")))


def reload_fastfetch(args):
    pass    # read at every run


# ── nvim: nvim.lua here sets the theme's own colour scheme (its "desktop": { "nvim": … }, the
# plugins in ~/.config/nvim/lua/plugins/colorschemes.lua) and light or dark; init.lua runs it at
# start, and every open nvim runs it through its server socket ($XDG_RUNTIME_DIR/nvim.*.0).

def nvim(args):
    if args is None:
        return remove(OUT / "nvim.lua")
    return write(OUT / "nvim.lua", fill("nvim.lua", args))


def reload_nvim(args):
    runtime = paths.runtime()
    lua = f'dofile("{OUT / "nvim.lua"}")' if args is not None else 'vim.cmd.colorscheme("everforest")'
    for sock in runtime.glob("nvim.*.0"):
        if sock.is_socket():
            # an expression, not keys: whatever the nvim is doing (insert mode, a prompt) isn't touched
            run("nvim", "--server", str(sock), "--remote-expr", f"execute('lua {lua}')")


# ── hyprlock: hyprlock.conf sets its own $ob_* values, then sources hyprlock.conf here, which sets
# them in the theme, and the password field's words ($ob_password) in the bar's language. Read at every lock: nothing to reload. Off: the file stays, without values
# (hyprlang would complain about a source that isn't there).

def hyprlock(args):
    if args is None:
        return write(OUT / "hyprlock.conf", "# hyprlock: not in the bar's theme (config.json themeApps)\n")
    sys.path.insert(0, str(HERE.parent / "elements" / "scripts"))
    import language                                     # the field's "Password", in the bar's language
    language.use(args.get("lang") or language.current())
    try:
        locale = language.needs.parse(HERE.parent / "languages" / f"{language.current()}.json").get("locale", "")
    except (OSError, ValueError):
        locale = ""
    return write(OUT / "hyprlock.conf", fill("hyprlock.conf", args, password=language.tr("bar.password"),
                                             layout=layout_label(language.current()),
                                             date=lock_date(args.get("dateLong") or "", locale)))


# The lock screen's date in the bar's language: the bar's long date (its language's, Qt's pattern
# "dddd d MMMM yyyy") as date(1) writes it, in that language's locale: hyprlock runs the command
# every minute. Without a pattern (an older bar): the installer's English "%A, %d %B %Y". A locale
# the system hasn't got: date(1) falls back to English, as before. tests/apply_test.py.
def qt_to_strftime(fmt):
    """Qt's date pattern → strftime's: dddd %A, ddd %a, dd %d, d %-d, MMMM %B, MMM %b, MM %m, M %-m,
    yyyy %Y, yy %y; text in single quotes as it is ('' a quote); % doubled."""
    out, i = [], 0
    codes = [("dddd", "%A"), ("ddd", "%a"), ("dd", "%d"), ("d", "%-d"), ("MMMM", "%B"), ("MMM", "%b"),
             ("MM", "%m"), ("M", "%-m"), ("yyyy", "%Y"), ("yy", "%y")]
    while i < len(fmt):
        if fmt[i] == "'":
            j = fmt.find("'", i + 1)
            j = len(fmt) if j < 0 else j
            out.append(fmt[i + 1:j].replace("%", "%%") or "'"); i = j + 1
            continue
        for qt, st in codes:
            if fmt.startswith(qt, i):
                out.append(st); i += len(qt); break
        else:
            out.append("%%" if fmt[i] == "%" else fmt[i]); i += 1
    return "".join(out)


def lock_date(qt_fmt, locale):
    fmt = qt_to_strftime(qt_fmt) if qt_fmt else "%A, %d %B %Y"
    fmt = fmt.replace('"', "").replace("#", "").replace("$", "")      # (inside date +"…", in hyprlang)
    lc = f"LC_TIME={locale}.UTF-8 " if qt_fmt and re.fullmatch(r"[a-z]{2,3}_[A-Z]{2}", locale or "") else ""
    return f'{lc}date +"{fmt}"'


# The keyboard layouts' names in the bar's language, for hyprlock's label ($LAYOUT names them as
# xkbcommon does, in English: "Swedish"). hyprlock takes its own names, $LAYOUT[first,second,…], one
# per layout in order: the layouts Hyprland's main keyboard has (hyprctl devices), named by the
# language xkb's rules (evdev.xml) give them, in the bar's language from iso-codes ("Svenska"), with
# what xkb's own name adds in brackets, from xkeyboard-config's translations ("Engelska (USA)"). A
# layout with no language: xkeyboard-config's name for it. Plain "$LAYOUT" when there's nothing to
# go on. tests/apply_test.py.
EVDEV = Path("/usr/share/X11/xkb/rules/evdev.xml")
ISO639 = Path("/usr/share/iso-codes/json/iso_639-3.json")


def main_keyboard_layouts():
    """[(layout, variant), …] of Hyprland's main keyboard; [] when there's no Hyprland to ask (or
    this isn't the live desktop: a test's home asks nothing of it)."""
    if not live():
        return []
    try:
        out = subprocess.run(["hyprctl", "devices", "-j"], capture_output=True, text=True, timeout=3).stdout
        kb = next((k for k in json.loads(out).get("keyboards", []) if k.get("main")), None)
    except (OSError, ValueError, subprocess.SubprocessError):
        return []
    if not kb or not kb.get("layout"):
        return []
    codes = kb["layout"].split(",")
    variants = (kb.get("variant") or "").split(",")
    return [(c.strip(), (variants[i] if i < len(variants) else "").strip()) for i, c in enumerate(codes)]


def xkb_descriptions(rules=EVDEV):
    """{(layout, variant): (description, ISO 639-3 code or "")} from xkb's rules, variant "" for the
    layout itself (a variant without a language of its own: its layout's)."""
    import xml.etree.ElementTree as ET
    out = {}
    try:
        root = ET.parse(rules).getroot()
    except (OSError, ET.ParseError):
        return out
    for lay in root.iter("layout"):
        name, desc = lay.findtext("configItem/name"), lay.findtext("configItem/description")
        if not name or not desc:
            continue
        lang = lay.findtext("configItem/languageList/iso639Id") or ""
        out[(name, "")] = (desc, lang)
        for var in lay.iter("variant"):
            vn, vd = var.findtext("configItem/name"), var.findtext("configItem/description")
            if vn and vd:
                out[(name, vn)] = (vd, var.findtext("configItem/languageList/iso639Id") or lang)
    return out


def language_names(iso=ISO639):
    """{ISO 639-3 code: its English name} from iso-codes ({} without it)."""
    try:
        return {e["alpha_3"]: e["name"] for e in json.loads(Path(iso).read_text()).get("639-3", []) if "alpha_3" in e}
    except (OSError, ValueError):
        return {}


def layout_label(lang, layouts=None, rules=EVDEV, iso=ISO639):
    import gettext
    layouts = main_keyboard_layouts() if layouts is None else layouts
    descs = xkb_descriptions(rules) if layouts else {}
    langs = language_names(iso) if layouts else {}
    xkb = gettext.translation("xkeyboard-config", languages=[lang], fallback=True)
    iso_t = gettext.translation("iso_639-3", languages=[lang], fallback=True)
    names = []
    for code, variant in layouts:
        desc, code639 = descs.get((code, variant)) or descs.get((code, "")) or ("", "")
        if not desc:
            return "$LAYOUT"
        said = xkb.gettext(desc)
        # the language's own name ("Svenska", not xkb's "Svensk"), with what xkb's name adds in brackets
        if langs.get(code639):
            extra = said[said.index("("):] if "(" in said else ""
            name = iso_t.gettext(langs[code639])
            said = (name[:1].upper() + name[1:] + (" " + extra if extra else "")).strip()
        # (hyprlock splits the list at commas and ends it at "]"; "#" would start a comment in hyprlang)
        names.append(said.replace(",", " ·").replace("]", ")").replace("[", "(").replace("#", ""))
    return "$LAYOUT[" + ",".join(names) + "]" if names else "$LAYOUT"


def reload_hyprlock(args):
    pass    # read at every lock


# ── wallpaper: hyprpaper. config.json's "wallpaper" (Theme.qml passes it as args["wallpaperConf"]):
#   "pictures": { "everforest/dark" | "everforest" | "light" | "dark" | "default": a file or a folder }
#       your own pictures, used as they are (a folder: one of its pictures, the same one per theme);
#   then the theme's own: its file's "wallpaper" (args["themeWallpaper"]), { "url": "https://…",
#       "licence": …, "credit": … }, downloaded on first use and kept as
#       ~/.local/share/ostrobar/wallpapers/<scheme>-<variant>.<ext> (again only when its url changes);
#   none that fits: a gradient in the theme's colours, made into ~/.cache/ostrobar/wallpapers.
# An automation's "wallpaper" (config.json "automations", args["wallpaperAutomation"]) goes before all of these.
# OUT/wallpaper links to the one in use; hyprpaper.conf points there, so the right one shows from
# login. Off (themeApps "wallpaper": false): back to "pictures"."default".

CACHE = paths.cache() / "wallpapers"
PICTURES = (".png", ".jpg", ".jpeg", ".webp", ".jxl", ".bmp")
WALL_THEMES = paths.data() / "wallpapers"
WALL_MAX = 60 * 1024 * 1024         # (a picture bigger than this isn't one a theme should name)
# what a picture's first bytes are: a download that's a web page (an error, a login) is no picture
WALL_MAGIC = (b"\x89PNG", b"\xff\xd8\xff", b"RIFF", b"\xff\x0a", b"\x00\x00\x00\x0cJXL", b"BM")


def wall_theme(args):
    """The theme's own picture (its file's "wallpaper"): downloaded the first time, then the kept one."""
    w = args.get("themeWallpaper")
    url = (w.get("url") if isinstance(w, dict) else w if isinstance(w, str) else "") or ""
    if not url:
        return None
    if not url.startswith("https://"):
        print(f"wallpaper: the theme's {url!r} isn't an https:// address", file=sys.stderr)
        return None
    import urllib.parse
    ext = Path(urllib.parse.urlparse(url).path).suffix.lower()
    dest = WALL_THEMES / (args["theme"].replace("/", "-") + (ext if ext in PICTURES else ".jpg"))
    source = dest.with_name(dest.name + ".url")         # where it came from: another url → downloaded again
    if dest.is_file() and source.is_file() and source.read_text().strip() == url:
        return dest
    try:
        import urllib.request
        sys.path.insert(0, str(HERE.parent / "elements" / "scripts"))
        from identity import user_agent
        WALL_THEMES.mkdir(parents=True, exist_ok=True)
        part = dest.with_name(dest.name + ".part")
        req = urllib.request.Request(url, headers={"User-Agent": user_agent("theme")})
        with urllib.request.urlopen(req, timeout=30) as r, open(part, "wb") as f:
            size = 0
            while chunk := r.read(1 << 16):
                size += len(chunk)
                if size > WALL_MAX:
                    raise ValueError(f"over {WALL_MAX // 1048576} MiB")
                f.write(chunk)
        if not part.read_bytes()[:12].startswith(WALL_MAGIC):
            raise ValueError("not a picture")
        part.replace(dest)
        source.write_text(url + "\n")
        return dest
    except Exception as e:      # (offline, gone, not a picture: the one kept before, else the next in line)
        dest.with_name(dest.name + ".part").unlink(missing_ok=True)
        print(f"wallpaper: the theme's picture: {type(e).__name__}: {e}"[:300], file=sys.stderr)
        return dest if dest.is_file() else None


def wall_pick(path, key):
    """A picture: the file, or one in the folder (the same one for the same key)."""
    path = Path(os.path.expanduser(str(path)))
    if path.is_dir():
        files = sorted(f for f in path.iterdir() if f.suffix.lower() in PICTURES)
        if not files:
            return None
        return files[sum(map(ord, key)) % len(files)]
    return path if path.is_file() else None


def wall_screen():
    """The biggest monitor's size: what a generated wallpaper is made for."""
    try:
        mons = json.loads(subprocess.run(["hyprctl", "-j", "monitors"], capture_output=True, text=True).stdout)
        return max(int(m["width"]) for m in mons), max(int(m["height"]) for m in mons)
    except (ValueError, KeyError, TypeError):
        return 2560, 1600


def wall_make(args, conf):
    """The wallpaper for this theme: an automation's, your own, or a gradient made into the cache."""
    theme, colors = args["theme"], args["colors"]
    key = theme.replace("/", "-")
    # an automation's picture (config.json "automations": by the time, the days, the weather) comes first
    if args.get("wallpaperAutomation"):
        pic = wall_pick(args["wallpaperAutomation"], theme)
        if pic:
            return pic
        print(f"wallpaper: {args['wallpaperAutomation']} (an automation's): no picture there", file=sys.stderr)
    pictures = conf.get("pictures") or {}
    scheme_name = theme.split("/")[0]
    for k in (theme, scheme_name, "light" if args["light"] else "dark", "default"):
        if k in pictures:
            pic = wall_pick(pictures[k], theme)
            if pic:
                return pic
            print(f"wallpaper: {pictures[k]} ({k}): no picture there", file=sys.stderr)
    pic = wall_theme(args)
    if pic:
        return pic
    CACHE.mkdir(parents=True, exist_ok=True)
    # a gradient: the theme's raised background into its darkest, a soft glow of the accent
    w, h = wall_screen()
    top, bottom, glow = colors.get("bgHigh", "#343f44"), colors.get("bg", "#2d353b"), colors.get("accent", "#83c092")
    out = CACHE / f"{key}-gradient-{w}x{h}-{abs(hash_of(top + bottom + glow)):x}.jpg"
    if not out.exists() and shutil.which("magick"):      # (no ImageMagick: no gradient, hyprpaper's own)
        run("magick", "-size", f"{w}x{h}", "-define", "gradient:angle=135", f"gradient:{top}-{bottom}",
            "(", "-size", f"{w}x{h}", f"radial-gradient:{glow}44-{glow}00", ")", "-compose", "over", "-composite",
            "-attenuate", "0.15", "+noise", "Gaussian", "-quality", "92", str(out))
    return out if out.exists() else None


def hash_of(text):
    """A stable short hash (Python's hash() changes per run)."""
    import hashlib
    return int(hashlib.sha1(text.encode()).hexdigest()[:10], 16)


def wall_tidy(keep):
    """Keep the cache small: the 40 newest, and the one in use."""
    files = sorted(CACHE.glob("*.jpg"), key=lambda f: f.stat().st_mtime, reverse=True)
    for f in files[40:]:
        if f != keep:
            f.unlink(missing_ok=True)


WALL_LINK = OUT / "wallpaper"
CURRENT = {}        # this run's args (main), for the off case, which gets None


def wallpaper(args):
    if not shutil.which("hyprpaper"):
        return False                # (none to show it: themeApps "wallpaper" on, its packages not installed)
    conf = (args or CURRENT).get("wallpaperConf") or {}
    if args is None:
        pic = wall_pick((conf.get("pictures") or {}).get("default", ""), "default") if conf else None
    else:
        pic = wall_make(args, conf)
    if pic is None:
        return False
    pic = Path(pic).resolve()
    changed = not (WALL_LINK.is_symlink() and WALL_LINK.readlink() == pic)
    if changed:
        WALL_LINK.unlink(missing_ok=True)
        WALL_LINK.symlink_to(pic)
    if pic.parent == CACHE:
        os.utime(pic)          # in use: newest, so tidying keeps it
        wall_tidy(pic)
    # hyprpaper may show another one (it started from its own config): changed if so
    active = subprocess.run(["hyprctl", "hyprpaper", "listactive"], capture_output=True, text=True).stdout
    return changed or any(line.split(": ", 1)[-1].strip() != str(pic) for line in active.splitlines() if ": " in line)


def reload_wallpaper(args):
    if WALL_LINK.is_symlink():
        run("hyprctl", "hyprpaper", "wallpaper", f",{WALL_LINK.readlink()}")


# ── yazi: a flavor, ~/.config/yazi/flavors/ostrobar.yazi, a link to yazi/ here (flavor.toml from
# yazi.toml, tmtheme.xml for code previews from yazi.tmTheme). theme.toml's [flavor] names it for
# dark and light while it's on; the [flavor] lines it had before are kept in yazi-flavor.toml here
# and put back when it's off. yazi reads its theme at start: new windows have the colours.

YAZI_FLAVOR = CONFIG / "yazi/flavors/ostrobar.yazi"
YAZI_THEME = CONFIG / "yazi/theme.toml"
YAZI_KEPT = OUT / "yazi-flavor.toml"


def yazi_flavor_lines(text):
    """theme.toml's [flavor] table (up to the next table), and the text without it."""
    m = re.search(r"(?ms)^\[flavor\]\n.*?(?=^\[|\Z)", text)
    return (m.group(0), text[:m.start()] + text[m.end():]) if m else ("", text)


def yazi(args):
    text = YAZI_THEME.read_text() if YAZI_THEME.exists() else ""
    flavor, rest = yazi_flavor_lines(text)
    if args is None:
        unlink(YAZI_FLAVOR, OUT / "yazi")
        gone = remove(OUT / "yazi/flavor.toml", OUT / "yazi/tmtheme.xml")
        if YAZI_KEPT.exists():
            kept = YAZI_KEPT.read_text()
            if '"ostrobar"' in flavor:
                rest = rest.lstrip("\n")
                YAZI_THEME.write_text(kept.rstrip() + "\n" + ("\n" + rest if rest else "") if kept.strip() else rest)
            YAZI_KEPT.unlink()
            gone = True
        return gone
    if not (CONFIG / "yazi").is_dir():
        return False        # no yazi config: nothing to theme
    changed = write(OUT / "yazi/flavor.toml", fill("yazi.toml", args))
    changed |= write(OUT / "yazi/tmtheme.xml", fill("yazi.tmTheme", args))
    changed |= link(YAZI_FLAVOR, OUT / "yazi")
    ours = '[flavor]\ndark = "ostrobar"\nlight = "ostrobar"\n'
    if flavor.strip() != ours.strip():
        if not YAZI_KEPT.exists():
            YAZI_KEPT.write_text(flavor)
        rest = rest.lstrip("\n")
        YAZI_THEME.write_text(ours + ("\n" + rest if rest.strip() else ""))
        changed = True
    return changed


def reload_yazi(args):
    pass    # read at start


# ── Chromium and its kin (Chrome, Brave, Edge): their GTK mode (Settings → Appearance → GTK), which
# draws the browser in the GTK theme, Ostrobar's, and follows it live; light / dark from the system.
# Not a template: two prefs in each profile's Preferences, extensions.theme.system_theme (1 = GTK) and
# browser.theme.color_scheme2 (0 = the system's). The browser writes that file when it quits, so it's
# changed only while it isn't running (else at the next theme change or bar start); the values before
# are kept in <app>-before.json here and put back when it's off.

CHROMIUM_WANT = {("extensions", "theme", "system_theme"): 1, ("browser", "theme", "color_scheme2"): 0}


def chromium_kin(app, folder, process):
    """The files function for one Chromium-based browser: its profiles in ~/.config/<folder>, its
    process name (pgrep -x) to see whether it's running."""
    base, kept_file = CONFIG / folder, OUT / f"{app}-before.json"

    def profiles():
        return [d / "Preferences" for d in sorted(base.glob("*")) if (d / "Preferences").is_file()
                and (d.name == "Default" or d.name.startswith("Profile "))]

    def running():      # (a test's home: the desktop's browser isn't its own)
        return live() and subprocess.run(["pgrep", "-x", process], capture_output=True).returncode == 0

    def files(args):
        found = profiles()
        if not found or (args is None and not kept_file.exists()):
            return False
        kept = json.loads(kept_file.read_text()) if kept_file.exists() else {}
        out = []        # (file, its new prefs)
        for pref_file in found:
            prefs = json.loads(pref_file.read_text())
            before = kept.setdefault(pref_file.parent.name, {})
            new = False
            for keys, value in CHROMIUM_WANT.items():
                name = ".".join(keys)
                node = prefs
                for k in keys[:-1]:
                    node = node.setdefault(k, {})
                if args is None:
                    if name in before:
                        old = before[name]
                        if old is None:     # it wasn't there: out, and the tables it leaves empty
                            node.pop(keys[-1], None)
                            for depth in range(len(keys) - 1, 0, -1):
                                parent = prefs
                                for k in keys[:depth - 1]:
                                    parent = parent[k]
                                if parent.get(keys[depth - 1]) == {}:
                                    del parent[keys[depth - 1]]
                        else:
                            node[keys[-1]] = old
                        new = True
                elif node.get(keys[-1]) != value:
                    before.setdefault(name, node.get(keys[-1]))
                    node[keys[-1]] = value
                    new = True
            if new:
                out.append((pref_file, prefs))
        if out and running():     # only matters when something would change
            print(f"{app}: running, its prefs change once it's closed (the next theme change or bar start)",
                  file=sys.stderr)
            return False
        if out and args is not None:
            write(kept_file, json.dumps(kept))     # the values before, kept before anything changes
        for pref_file, prefs in out:
            tmp = pref_file.with_name("Preferences.ostrobar")
            tmp.write_text(json.dumps(prefs, separators=(",", ":")))
            tmp.replace(pref_file)
        if args is None:
            kept_file.unlink()
        return bool(out)
    return files


def reload_chromium(args):
    pass    # GTK mode follows the GTK theme by itself


# ── qutebrowser: config.py sources qutebrowser.py here when it's there (the install helper adds the
# lines); a running qutebrowser runs :config-source, which reads config.py again (live). Only when one
# is running: `qutebrowser <command>` with none running would open a window.

def qutebrowser(args):
    if args is None:
        return remove(OUT / "qutebrowser.py")
    return write(OUT / "qutebrowser.py", fill("qutebrowser.py", args))


def reload_qutebrowser(args):
    if subprocess.run(["pgrep", "-x", "qutebrowser"], capture_output=True).returncode == 0:
        # off: --clear first, so the colours it had go too (config.py, autoconfig.yml read again)
        run("qutebrowser", ":config-source" + (" --clear" if args is None else ""))


# ── mpv: mpv.conf here (the OSD), which ~/.config/mpv/mpv.conf includes, and two
# script-opts, linked into ~/.config/mpv/script-opts: osc.conf (the on-screen controller) and
# console.conf (the console and menus). Read at start. Off: mpv.conf stays, empty (the include would
# complain), the links go.

MPV_OPTS = {"osc.conf": "mpv-osc.conf", "console.conf": "mpv-console.conf"}


def mpv(args):
    opts = CONFIG / "mpv/script-opts"
    if args is None:
        for name in MPV_OPTS:
            unlink(opts / name, OUT / f"mpv-{name}")
        gone = remove(*(OUT / f"mpv-{name}" for name in MPV_OPTS))
        return write(OUT / "mpv.conf", "# mpv: not in the bar's theme (config.json themeApps)\n") | gone
    changed = write(OUT / "mpv.conf", fill("mpv.conf", args))
    for name, template in MPV_OPTS.items():
        changed |= write(OUT / f"mpv-{name}", fill(template, args))
        changed |= link(opts / name, OUT / f"mpv-{name}")
    return changed


def reload_mpv(args):
    pass    # read at start


# ── swayimg: swayimg.lua here, which ~/.config/swayimg/init.lua runs if it's
# there (pcall(dofile, …)). Read at start: new windows have the colours.

def swayimg(args):
    if args is None:
        return remove(OUT / "swayimg.lua")
    return write(OUT / "swayimg.lua", fill("swayimg.lua", args))


def reload_swayimg(args):
    pass    # read at start


# ── Snaps (a libadwaita picture viewer): ~/.config/snaps/style.css, a link to snaps.css here, which
# Snaps reads again whenever it changes: GTK 4's colours (gtk4.css) for this theme only, so open
# windows follow a switch at once (gtk.css reaches them only at start). A style.css of your own is
# left alone. Off: the link and the file go.

SNAPS_STYLE = CONFIG / "snaps/style.css"


def snaps(args):
    if args is None:
        unlink(SNAPS_STYLE, OUT / "snaps.css")
        return remove(OUT / "snaps.css")
    if not shutil.which("snaps"):
        return False        # not installed: nothing to theme
    text = "/* Snaps in the bar's theme: written by ostrobar/theming/apply.py, read by Snaps live */\n"
    changed = write(OUT / "snaps.css", text + fill("gtk4.css", args))
    return link(SNAPS_STYLE, OUT / "snaps.css") | changed


def reload_snaps(args):
    pass    # Snaps watches the file


# ── hyprtoolkit (Hyprland's own windows: hyprpolkitagent's password box, the "not responding" dialog):
# ~/.config/hypr/hyprtoolkit.conf, a link to hyprtoolkit.conf here. A running program watches the link
# itself, not the file behind it, so a change puts a new link in its place (renamed over the old one:
# there's always one to read). A hyprtoolkit.conf of your own is left alone. Off: the link and the file go.

HYPRTOOLKIT_CONF = CONFIG / "hypr/hyprtoolkit.conf"


def hyprtoolkit(args):
    if args is None:
        unlink(HYPRTOOLKIT_CONF, OUT / "hyprtoolkit.conf")
        return remove(OUT / "hyprtoolkit.conf")
    changed = write(OUT / "hyprtoolkit.conf", fill("hyprtoolkit.conf", args))
    linked = link(HYPRTOOLKIT_CONF, OUT / "hyprtoolkit.conf")
    if changed and not linked and HYPRTOOLKIT_CONF.is_symlink():
        new = HYPRTOOLKIT_CONF.with_name(".hyprtoolkit.conf.new")
        new.unlink(missing_ok=True)
        new.symlink_to(OUT / "hyprtoolkit.conf")
        new.replace(HYPRTOOLKIT_CONF)
    return changed | linked


def reload_hyprtoolkit(args):
    pass    # the new link is what it notices


# ── the cursor: an installed black-and-white cursor theme (Bibata-Modern-Classic, else Adwaita)
# recoloured, its body in config.json's "cursorColor" (a colour of the theme, the accent unless set,
# or #rrggbb) and its outline in "cursorOutline" (the same kinds, the text colour unless set); a coloured part (Bibata's spinner) in the
# theme's nearest hue. The theme's file can give both ("cursor": { "color", "outline" }; Theme.qml
# passes yours over them) or name an installed cursor theme ("cursor": { "theme": "Bibata-Modern-Ice" },
# args["themeCursor"]); config.json's "cursorTheme" (args["cursorTheme"]) goes before it. A named
# one is used as it is: icons/ostrobar-cursor inherits it, nothing is coloured. Made into icons/ostrobar-cursor-<colours> (one a theme, the
# old ones tidied away), and icons/ostrobar-cursor, which inherits it: hyprland.lua's
# XCURSOR_THEME names that one, so the cursor is right from login. A switch tells Hyprland
# (hyprctl setcursor) and GTK (its cursor-theme) the new name: at once. The cursor before ours is
# kept in cursor-before here and put back when it's off.

ICONS = paths.home("data") / "icons"
CURSOR = "ostrobar-cursor"
CURSOR_SOURCES = ("Bibata-Modern-Classic", "Adwaita")
CURSOR_BEFORE = OUT / "cursor-before"
CURSOR_SET = paths.runtime() / "ostrobar-cursor-set"
# where each hue sits on the colour wheel (degrees): a coloured pixel takes the theme's nearest
HUES = {"red": 0, "orange": 30, "yellow": 55, "green": 120, "aqua": 165, "blue": 210, "purple": 285}


def cursor_dirs():
    return [ICONS, HOME / ".icons"] + [Path(d) / "icons" for d in
                                       (os.environ.get("XDG_DATA_DIRS") or "/usr/local/share:/usr/share").split(":") if d]


def cursor_find(name):
    """An installed cursor theme's folder by its name, or None."""
    for d in cursor_dirs():
        if name and "/" not in name and (d / name / "cursors").is_dir():
            return d / name
    return None


def cursor_source():
    for name in CURSOR_SOURCES:
        if (found := cursor_find(name)):
            return found
    return None


def cursor_themes():
    """The installed cursor themes' names (not ours), sorted: what ⚙ offers."""
    names = set()
    for d in cursor_dirs():
        if d.is_dir():
            names |= {t.name for t in d.iterdir() if (t / "cursors").is_dir() and not t.name.startswith(CURSOR)}
    return sorted(names, key=str.lower)


def cursor_recolour(fill, line, hues):
    """A pixel (ARGB, alpha premultiplied, as XCursor keeps them) → the same in the theme's colours:
    grey from black (the body: fill) to white (the outline: line); a coloured one towards its hue."""
    import colorsys
    rgb = lambda c: tuple(int(c.lstrip("#")[i:i + 2], 16) for i in (0, 2, 4))
    fill, line = rgb(fill), rgb(line)
    wheel = [(deg, rgb(c)) for name, deg in HUES.items() if (c := hues.get(name))]
    cache = {}

    def one(px):
        a = px >> 24
        if a == 0:
            return 0
        r, g, b = (min(255, ((px >> s) & 255) * 255 // a) for s in (16, 8, 0))
        h, l, s = colorsys.rgb_to_hls(r / 255, g / 255, b / 255)
        out = [line[k] * l + fill[k] * (1 - l) for k in range(3)]
        if s > 0.15 and wheel:              # (a clearly coloured one all in its hue, a faint one partly)
            deg, k = h * 360, min(1, (s - 0.15) / 0.25)
            hue = min(wheel, key=lambda w: min(abs(w[0] - deg), 360 - abs(w[0] - deg)))[1]
            out = [hue[i] * k + out[i] * (1 - k) for i in range(3)]
        r, g, b = (round(v * a / 255) for v in out)
        return (a << 24) | (r << 16) | (g << 8) | b

    def get(px):
        v = cache.get(px)
        if v is None:
            v = cache[px] = one(px)
        return v
    return get


def cursor_make(source, dest, recolour):
    """Every cursor file of source, recoloured, into dest/cursors (its links kept as links)."""
    import array
    import struct
    tmp = dest.with_name(dest.name + ".part")
    shutil.rmtree(tmp, ignore_errors=True)
    (tmp / "cursors").mkdir(parents=True)
    for f in (source / "cursors").iterdir():
        if f.is_symlink():
            (tmp / "cursors" / f.name).symlink_to(f.readlink())
            continue
        data = bytearray(f.read_bytes())
        if data[:4] != b"Xcur":
            continue
        for i in range(struct.unpack_from("<I", data, 12)[0]):
            kind, _, pos = struct.unpack_from("<III", data, 16 + 12 * i)
            if kind != 0xfffd0002:          # an image (the rest: comments)
                continue
            w, h = struct.unpack_from("<II", data, pos + 16)
            start, end = pos + 36, pos + 36 + 4 * w * h
            px = array.array("I")
            px.frombytes(bytes(data[start:end]))
            data[start:end] = array.array("I", map(recolour, px)).tobytes()
        (tmp / "cursors" / f.name).write_bytes(data)
    (tmp / "index.theme").write_text(f"[Icon Theme]\nName={dest.name}\nComment=ostrobar's theme over {source.name}\n")
    shutil.rmtree(dest, ignore_errors=True)
    tmp.rename(dest)


def cursor_size():
    try:
        return int(gsettings_get("cursor-size") or os.environ.get("XCURSOR_SIZE") or 24)
    except ValueError:
        return 24


def cursor(args):
    stable = ICONS / CURSOR
    if args is None:
        gone = stable.exists()
        for d in ICONS.glob(CURSOR + "*"):
            shutil.rmtree(d, ignore_errors=True)
        return gone
    # a cursor theme named (yours, else the theme's): as it is
    named = args.get("cursorTheme") or (args.get("themeCursor") or {}).get("theme") or ""
    if named and not cursor_find(named):
        print(f"cursor: no cursor theme {named!r} installed: the theme's colours instead", file=sys.stderr)
        named = ""
    if named:
        changed = write(stable / "index.theme", f"[Icon Theme]\nName={CURSOR}\nComment=ostrobar's cursor: the one chosen\nInherits={named}\n")
        for old in ICONS.glob(CURSOR + "-*"):
            shutil.rmtree(old, ignore_errors=True)
        return cursor_settle(named, changed)
    source = cursor_source()
    if source is None:
        return False                        # no cursor theme to colour
    c = args["colors"]
    def colour(key, default, fallback):     # a colour of the theme by name, or #rrggbb
        want = args.get(key) or default
        return want if re.fullmatch(r"#[0-9a-fA-F]{6}", want) else c.get(want) or c.get(default, fallback)
    fill = colour("cursorColor", "accent", "#888888")
    line = colour("cursorOutline", "text", "#ffffff")
    made = ICONS / f"{CURSOR}-{abs(hash_of(f'{source}|{fill}|{line}|' + json.dumps(c, sort_keys=True))):x}"
    changed = False
    if not (made / "index.theme").exists():
        cursor_make(source, made, cursor_recolour(fill, line, c))
        changed = True
    for old in ICONS.glob(CURSOR + "-*"):
        if old != made:
            shutil.rmtree(old, ignore_errors=True)
    stable.mkdir(parents=True, exist_ok=True)
    changed |= write(stable / "index.theme", f"[Icon Theme]\nName={CURSOR}\nComment=ostrobar's cursor: the one made for the theme in use\nInherits={made.name}\n")
    return cursor_settle(made.name, changed)


def cursor_settle(name, changed):
    """Changed too when Hyprland runs another cursor than this one; the cursor before ours kept once."""
    # Hyprland started with another cursor (hyprland.lua without the line, or before it): set ours
    # at the bar's start too, not only at a switch
    # (CURSOR_SET, in the runtime folder: emptied at logout, so once a login)
    if live() and os.environ.get("XCURSOR_THEME") not in (CURSOR, name) and \
            not (CURSOR_SET.exists() and CURSOR_SET.read_text() == name):
        changed = True
    if not CURSOR_BEFORE.exists():
        before = gsettings_get("cursor-theme") if live() else ""     # (a test's home: not the desktop's)
        write(CURSOR_BEFORE, before if before and not before.startswith(CURSOR) else os.environ.get("XCURSOR_THEME", "Adwaita"))
    return changed


def reload_cursor(args):
    if args is None:
        name = CURSOR_BEFORE.read_text().strip() if CURSOR_BEFORE.exists() else "Adwaita"
        CURSOR_BEFORE.unlink(missing_ok=True)
    else:
        name = (ICONS / CURSOR / "index.theme").read_text().split("Inherits=", 1)[-1].strip()
    run("hyprctl", "setcursor", name, str(cursor_size()))
    if args is None:
        CURSOR_SET.unlink(missing_ok=True)
    else:
        CURSOR_SET.write_text(name)
    run("gsettings", "set", "org.gnome.desktop.interface", "cursor-theme", name)


# app → (write its files from args, or remove them with None: True if anything changed; reload)
# ── sddm: ostrobar's login screen (theming/apps/sddm, installed with sudo by its install.sh). SDDM
# reads its theme's theme.conf.user, a link to /var/lib/ostrobar-sddm/theme.conf.user, which is
# yours: the theme's colours, the bar's font and corners, the words in the bar's language, and the
# wallpaper (a copy there: SDDM can't read your home). Read at its next start: nothing to reload.
# Not installed (no such folder): nothing to do. Off: the file emptied, the theme's own defaults.

SDDM_STATE = Path("/var/lib/ostrobar-sddm")


def sddm(args):
    conf = SDDM_STATE / "theme.conf.user"
    # (the login screen is the machine's, not a home's: a test's throwaway home leaves it alone)
    if not live() or not conf.exists() or not os.access(conf, os.W_OK):
        return False
    if args is None:
        for old in SDDM_STATE.glob("background.*"):
            old.unlink()
        return write(conf, "")
    sys.path.insert(0, str(HERE.parent / "elements" / "scripts"))
    import language                                     # elements/scripts/language.py: the bar's words
    language.use(args.get("lang") or language.current())
    try:
        locale = language.needs.parse(HERE.parent / "languages" / f"{language.current()}.json").get("locale", "")
    except (OSError, ValueError):
        locale = ""
    # the wallpaper: a copy of the one in use (the same name while it's the same picture)
    background = ""
    if WALL_LINK.is_symlink() and WALL_LINK.resolve().is_file():
        pic = WALL_LINK.resolve()
        dest = SDDM_STATE / f"background-{abs(hash_of(str(pic) + str(pic.stat().st_mtime))):x}{pic.suffix.lower()}"
        if not dest.exists():
            for old in SDDM_STATE.glob("background*"):
                old.unlink()
            shutil.copyfile(pic, dest)
            dest.chmod(0o644)
        background = str(dest)
    colors, look = args["colors"], args.get("look") or {}
    keys = ("bg", "bgRaised", "bgHigh", "border", "text", "textDim", "accent", "textOnAccent", "error", "warning")
    lines = ["# written by the bar (theming/apply.py) at each theme change: its theme " + args["theme"], "[General]"]
    lines += [f"{k}={colors[k]}" for k in keys if k in colors]
    lines += [f"font={args.get('barFont') or desktop(args)['font']}", f"radius={look.get('radius', 5)}",
              f"cardRadius={look.get('cardRadius', 12)}", f"opacity={look.get('opacity', 1)}",
              f"background={background}", f"locale={locale}",
              f"textPassword={language.tr('bar.password')}", f"textLogin={language.tr('bar.log_in')}",
              f"textFailed={language.tr('bar.wrong_password')}", f"textCaps={language.tr('bar.caps_lock_is_on')}",
              f"textSuspend={language.tr('bar.suspend')}", f"textReboot={language.tr('bar.restart')}", f"textShutdown={language.tr('bar.shut_down')}"]
    # the keyboard layout the login screen types with (the system's X11 one; SDDM's own reading of it
    # can say "us" when it isn't)
    x11 = re.search(r"X11 Layout:\s*(\S+)", subprocess.run(["localectl", "status"], capture_output=True, text=True).stdout
                    if shutil.which("localectl") else "")
    lines += [f"layout={x11[1] if x11 and x11[1] != '(unset)' else ''}"]
    # config.json "loginScreen": { "welcome": … }: left out, the default in the bar's language; "" none
    welcome = (args.get("loginScreen") or {}).get("welcome")
    lines += [f"welcome={language.tr('bar.welcome_buddy') if welcome is None else str(welcome).replace(chr(10), ' ')}"]
    return write(conf, "\n".join(lines) + "\n")


def reload_sddm(args):
    pass    # read at its next start


APPS = {
    "kitty": (kitty, reload_kitty),
    "hyprland": (hyprland, reload_hyprland),
    "gtk": (gtk, reload_gtk),
    "qt": (qt, reload_qt),
    "firefox": (mozilla("firefox", profiles_in(CONFIG / "mozilla/firefox", HOME / ".mozilla/firefox"), "Firefox",
                        "firefox.css"), reload_mozilla),
    "librewolf": (mozilla("librewolf", profiles_in(CONFIG / "librewolf/librewolf", HOME / ".librewolf"), "LibreWolf",
                          "firefox.css", like="firefox"), reload_mozilla),
    "floorp": (mozilla("floorp", profiles_in(CONFIG / "floorp", HOME / ".floorp"), "Floorp",
                       "firefox.css", like="firefox"), reload_mozilla),
    "waterfox": (mozilla("waterfox", profiles_in(CONFIG / "waterfox", HOME / ".waterfox"), "Waterfox",
                         "firefox.css", like="firefox"), reload_mozilla),
    # newer Zen keeps its profiles in ~/.config/zen (as Firefox does), older in ~/.zen
    "zen": (mozilla("zen", profiles_in(CONFIG / "zen", HOME / ".zen"), "Zen", "zen.css"), reload_mozilla),
    "yazi": (yazi, reload_yazi),
    "chromium": (chromium_kin("chromium", "chromium", "chromium"), reload_chromium),
    "chrome": (chromium_kin("chrome", "google-chrome", "chrome"), reload_chromium),
    "brave": (chromium_kin("brave", "BraveSoftware/Brave-Browser", "brave"), reload_chromium),
    "edge": (chromium_kin("edge", "microsoft-edge", "msedge"), reload_chromium),
    "mpv": (mpv, reload_mpv),
    "qutebrowser": (qutebrowser, reload_qutebrowser),
    "swayimg": (swayimg, reload_swayimg),
    "snaps": (snaps, reload_snaps),
    "hyprtoolkit": (hyprtoolkit, reload_hyprtoolkit),
    "cursor": (cursor, reload_cursor),
    "thunderbird": (mozilla("thunderbird", profiles_in(CONFIG / "thunderbird", HOME / ".thunderbird"), "Thunderbird",
                            "thunderbird.css"), reload_mozilla),
    "starship": (starship, reload_starship),
    "cava": (cava, reload_cava),
    "fastfetch": (fastfetch, reload_fastfetch),
    "nvim": (nvim, reload_nvim),
    "hyprlock": (hyprlock, reload_hyprlock),
    "wallpaper": (wallpaper, reload_wallpaper),
    "sddm": (sddm, reload_sddm),        # after the wallpaper: it takes the one just chosen
}


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    if sys.argv[1] == "cursors":            # (⚙: the cursor themes you can choose)
        print(json.dumps(cursor_themes()))
        return
    args = json.loads(sys.argv[1])
    CURRENT.update(args)
    args.setdefault("light", False)
    # "apps": config.json's themeApps, { "kitty": true, "nvim": false, … }: an app it doesn't name
    # follows the theme (a list names the ones that do)
    apps = args.get("apps", {})
    wanted = list(apps) if isinstance(apps, list) else [a for a in APPS if apps.get(a, True) is not False]
    for unknown in set(apps) - set(APPS):
        print(f"{unknown}: not an app this can theme ({', '.join(APPS)})", file=sys.stderr)
    OUT.mkdir(parents=True, exist_ok=True)
    # A run in another home than your account's own (a test's throwaway one) writes its files there
    # but leaves the programs running on your desktop alone: hyprctl, kitty and the rest reach the
    # live session whatever HOME says (a test once turned the real wallpaper into its own gradient).
    # OSTROBAR_LIVE=1 lets such a run reload them anyway.
    if not live():
        reload_all = {app: (files, lambda a: None) for app, (files, _) in APPS.items()}
    else:
        reload_all = APPS
    # one app's trouble (on or off, writing or reloading) doesn't keep the others from theirs
    for app, (files, reload) in reload_all.items():
        try:
            if app not in wanted:
                if files(None):
                    reload(None)
                    print(f"{app}: back to its own colours")
                continue
            if files(args):
                reload(args)
                print(f"{app}: {args['theme']}")
        except KeyError as e:
            print(f"{app}: {e.args[0]}", file=sys.stderr)
        except Exception as e:
            print(f"{app}: {type(e).__name__}: {e}", file=sys.stderr)


if __name__ == "__main__":
    main()
