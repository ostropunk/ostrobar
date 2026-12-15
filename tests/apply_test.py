#!/usr/bin/env python3
"""Tests for theming/apply.py's browsers and qutebrowser, on made-up profiles in a scratch home (your
own are never touched):  python3 tests/apply_test.py   (exit 1 on a failure).

- Firefox and its forks (LibreWolf, Floorp, Waterfox): the profile gets its links (ostrobar.css,
  userChrome.css, userContent.css, user.js, Firefox's files for the forks), ostrobar.css has the
  colours and the rules per scheme, the window rules on #main-window; off takes the links out.
- Zen: its rules per scheme too (theming/zen.css), nothing for a scheme without a theme.
- Chromium, Chrome, Brave, Edge: GTK mode set in each profile's Preferences, and off puts the file
  back exactly as it was.
- A browser that isn't there: nothing happens, nothing is said.
- qutebrowser: the file runs as Python, and every setting it makes is a colour (or a known string).
- Snaps: style.css a link to the bar's, only with Snaps installed; off takes it out; your own is kept.
- hyprtoolkit: hyprtoolkit.conf a link to the bar's, every {{…}} filled; a change puts a new link there
  (running programs watch the link); off takes it out; your own is kept.
- The cursor: a made-up black-and-white cursor theme recoloured (black → accent or cursorColor,
  white → text, red → the theme's red, alpha kept), links kept; ostrobar-cursor inherits it; a new theme replaces it;
  off takes both out; no source theme: nothing.
- The cursor named (config "cursorTheme", else the theme's "cursor": { "theme" }): ostrobar-cursor
  inherits it as it is, nothing coloured; one not installed: the coloured one, and it's said;
  `apply.py cursors` lists the installed ones, not ours.
- The theme's wallpaper (its "wallpaper" url, downloads made up): downloaded once under the
  theme's name, not again; yours first; another url downloads again; a web page or an http://
  address is no picture.
- hyprlock: the password field's words in the bar's language.
- A throwaway home (a test's): nothing on the live desktop reloads, the login screen's files untouched.
"""
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parents[1]
COLORS = {"bg": "#2d353b", "bgRaised": "#343f44", "bgHigh": "#3d484d", "border": "#475258", "bgSelect": "#4f585e",
          "text": "#d3c6aa", "textSoft": "#c5b9a0", "textDim": "#9da9a0", "textFaint": "#859289", "accent": "#a7c080",
          "highlight": "#83c092", "textOnAccent": "#2d353b", "error": "#e67e80", "warning": "#dbbc7f", "success": "#a7c080"}

RUNNER = r'''
import json, sys
sys.path.insert(0, sys.argv[1])
import apply
apply.desktop = lambda a: {"font": "Sans", "monoFont": "Mono", "fontSize": "11", "barFont": a.get("barFont") or "Sans", "icons": "Papirus"}
args = json.loads(sys.argv[2])
out = {}
for app in json.loads(sys.argv[3]):
    files, _ = apply.APPS[app]
    out[app] = files(None if args is None else args)
print(json.dumps(out))
'''

bad = 0


def check(name, ok, detail=""):
    global bad
    print(f"{'ok  ' if ok else 'FAIL'} {name}" + (f": {detail}" if detail and not ok else ""))
    bad += not ok


def run(home, args, apps, path=None, **more):
    env = {**os.environ, "HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config"),
           "XDG_STATE_HOME": str(home / ".local/state"), **more}
    if path is not None:
        env["PATH"] = path
    r = subprocess.run([sys.executable, "-c", RUNNER, str(HERE / "theming"), json.dumps(args), json.dumps(apps)],
                       capture_output=True, text=True, env=env)
    if r.returncode:
        raise SystemExit(f"apply.py failed:\n{r.stderr}")
    return json.loads(r.stdout), r.stderr


def xcursor(pixels):
    """A one-image XCursor file, 2 rows high, pixels ARGB premultiplied."""
    import struct
    w = len(pixels) // 2
    head = struct.pack("<4sIII", b"Xcur", 16, 0x10000, 1) + struct.pack("<III", 0xfffd0002, 24, 28)
    image = struct.pack("<9I", 36, 0xfffd0002, 24, 1, w, 2, 0, 0, 0) + struct.pack(f"<{len(pixels)}I", *pixels)
    return head + image


def pixels_of(path):
    import struct
    data = path.read_bytes()
    w = struct.unpack_from("<I", data, 28 + 16)[0]
    return list(struct.unpack_from(f"<{2 * w}I", data, 28 + 36))


def cursor_test():
    colors = {**COLORS, "red": "#e67e80", "green": "#a7c080", "blue": "#7fbbb3", "yellow": "#dbbc7f"}
    dark = {"theme": "everforest/dark", "light": False, "colors": colors}
    with tempfile.TemporaryDirectory() as tmp:
        home, none = Path(tmp) / "home", Path(tmp) / "none"
        icons = home / ".local/share/icons"
        env = {"XDG_DATA_DIRS": str(none), "XDG_DATA_HOME": str(home / ".local/share")}
        done, _ = run(home, dark, ["cursor"], **env)
        check("cursor: no cursor theme to colour, nothing made", done["cursor"] is False and not icons.exists())
        src = icons / "Bibata-Modern-Classic/cursors"
        src.mkdir(parents=True)
        # black (the body), white (the outline), red (a spinner), half-transparent black, transparent, grey
        (src / "left_ptr").write_bytes(xcursor([0xff000000, 0xffffffff, 0xffff0000, 0x80000000, 0, 0xff808080]))
        (src / "default").symlink_to("left_ptr")
        done, _ = run(home, dark, ["cursor"], **env)
        made = sorted(icons.glob("ostrobar-cursor-*"))
        stable = icons / "ostrobar-cursor/index.theme"
        check("cursor: one theme made, ostrobar-cursor inherits it", done["cursor"] and len(made) == 1 and stable.exists()
              and f"Inherits={made[0].name}" in stable.read_text())
        px = pixels_of(made[0] / "cursors/left_ptr") if made else [0] * 6
        check("cursor: black → accent, white → text, red → the red, half alpha kept",
              px[:3] == [0xffa7c080, 0xffd3c6aa, 0xffe67e80] and px[3] >> 24 == 0x80 and px[4] == 0,
              " ".join(f"{p:08x}" for p in px))
        check("cursor: a link stays a link", bool(made) and (made[0] / "cursors/default").is_symlink())
        done, _ = run(home, dark, ["cursor"], **env)
        check("cursor: the same theme again changes nothing", done["cursor"] is False)
        done, _ = run(home, {**dark, "cursorColor": "red"}, ["cursor"], **env)
        red = sorted(icons.glob("ostrobar-cursor-*"))
        check("cursor: cursorColor \"red\": the body in the theme's red", done["cursor"] and len(red) == 1
              and pixels_of(red[0] / "cursors/left_ptr")[0] == 0xffe67e80)
        done, _ = run(home, {**dark, "cursorColor": "#123456"}, ["cursor"], **env)
        own = sorted(icons.glob("ostrobar-cursor-*"))
        check("cursor: cursorColor \"#123456\": that colour", own and pixels_of(own[0] / "cursors/left_ptr")[0] == 0xff123456)
        done, _ = run(home, {**dark, "cursorColor": "#123456", "cursorOutline": "#000000"}, ["cursor"], **env)
        dark_edge = sorted(icons.glob("ostrobar-cursor-*"))
        px = pixels_of(dark_edge[0] / "cursors/left_ptr") if dark_edge else [0] * 6
        check("cursor: cursorOutline \"#000000\": white → black, the body kept", done["cursor"] and px[:2] == [0xff123456, 0xff000000],
              " ".join(f"{p:08x}" for p in px[:2]))
        light = {**dark, "colors": {**colors, "accent": "#8da101", "bg": "#fdf6e3"}}
        done, _ = run(home, light, ["cursor"], **env)
        again = sorted(icons.glob("ostrobar-cursor-*"))
        check("cursor: another theme: a new one, the old one gone", done["cursor"] and len(again) == 1 and again != made
              and pixels_of(again[0] / "cursors/left_ptr")[0] == 0xff8da101)
        (icons / "Phinger/cursors").mkdir(parents=True)
        done, _ = run(home, {**dark, "cursorTheme": "Phinger"}, ["cursor"], **env)
        check("cursor: cursorTheme: ostrobar-cursor inherits it as it is, none coloured", done["cursor"]
              and "Inherits=Phinger\n" in stable.read_text() and not list(icons.glob("ostrobar-cursor-*")))
        done, _ = run(home, {**dark, "themeCursor": {"theme": "Phinger"}}, ["cursor"], **env)
        check("cursor: the theme's cursor theme: the same, nothing to change", done["cursor"] is False
              and "Inherits=Phinger\n" in stable.read_text())
        done, said = run(home, {**dark, "cursorTheme": "Nope", "themeCursor": {"theme": "Phinger"}}, ["cursor"], **env)
        check("cursor: one not installed: the coloured one, and it's said", done["cursor"]
              and len(list(icons.glob("ostrobar-cursor-*"))) == 1 and "'Nope'" in said)
        listed = subprocess.run([sys.executable, str(HERE / "theming/apply.py"), "cursors"], capture_output=True, text=True,
                                env={**os.environ, "HOME": str(home), **env}).stdout
        check("cursor: `apply.py cursors` lists the installed ones, not ours", json.loads(listed or "[]") == ["Bibata-Modern-Classic", "Phinger"], listed)
        run(home, None, ["cursor"], **env)
        check("cursor off: both gone, the source left",
              not list(icons.glob("ostrobar-cursor*")) and (src / "left_ptr").exists())


WALL_RUNNER = r'''
import io, json, sys
sys.path.insert(0, sys.argv[1])
import urllib.request
import apply
calls = []
def fake(req, timeout=None):
    url = req.full_url
    calls.append(url)
    body = b"<html>not found</html>" if "html" in url else b"\x89PNG\r\n\x1a\n" + url.encode() + b"\0" * 64
    return io.BytesIO(body)
urllib.request.urlopen = fake
apply.wall_screen = lambda: (64, 40)
args, conf = json.loads(sys.argv[2]), json.loads(sys.argv[3])
pic = apply.wall_make(args, conf)
print(json.dumps({"pic": str(pic) if pic else "", "calls": calls}))
'''


def wallpaper_test():
    dark = {"theme": "everforest/dark", "light": False, "colors": COLORS}
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp) / "home"
        kept = home / ".local/share/ostrobar/wallpapers"
        env = {**os.environ, "HOME": str(home), "XDG_DATA_HOME": str(home / ".local/share"),
               "XDG_CACHE_HOME": str(home / ".cache"), "XDG_STATE_HOME": str(home / ".local/state")}

        def wall(args, conf=None):
            r = subprocess.run([sys.executable, "-c", WALL_RUNNER, str(HERE / "theming"), json.dumps(args), json.dumps(conf or {})],
                               capture_output=True, text=True, env=env)
            if r.returncode:
                raise SystemExit(f"wall_make failed:\n{r.stderr}")
            return json.loads(r.stdout), r.stderr
        url = "https://example.org/pictures/jack-pine.png"
        got, _ = wall({**dark, "themeWallpaper": {"url": url, "licence": "Public domain"}})
        mine = kept / "everforest-dark.png"
        check("wallpaper: the theme's picture downloaded, kept under the theme's name", got["pic"] == str(mine)
              and got["calls"] == [url] and mine.read_bytes().startswith(b"\x89PNG"), json.dumps(got))
        got, _ = wall({**dark, "themeWallpaper": {"url": url}})
        check("wallpaper: the theme's picture again: the kept one, nothing downloaded", got["pic"] == str(mine) and got["calls"] == [])
        own = Path(tmp) / "mine.jpg"
        own.write_bytes(b"\xff\xd8\xff")
        got, _ = wall({**dark, "themeWallpaper": {"url": url}}, {"pictures": {"default": str(own)}})
        check("wallpaper: yours goes first, nothing downloaded", got["pic"] == str(own) and got["calls"] == [])
        other = "https://example.org/pictures/autumn.png"
        got, _ = wall({**dark, "themeWallpaper": {"url": other}})
        check("wallpaper: the theme names another picture: downloaded again", got["calls"] == [other]
              and other.encode() in mine.read_bytes())
        got, said = wall({**dark, "theme": "nord/dark", "themeWallpaper": {"url": "https://example.org/html/page.png"}})
        check("wallpaper: a web page is no picture: not kept, said", not (kept / "nord-dark.png").exists()
              and not list(kept.glob("*.part")) and "not a picture" in said and got["pic"] != str(kept / "nord-dark.png"))
        got, said = wall({**dark, "theme": "nord/light", "themeWallpaper": "http://example.org/a.png"})
        check("wallpaper: an http:// address: not asked", got["calls"] == [] and "https://" in said)


def throwaway_home_test():
    """apply.py run in a throwaway home (a test's) writes its files there but makes no program on the
    live desktop reload: hyprctl, kitty and the rest reach the real session whatever HOME says (a test
    once turned the real wallpaper into its own gradient). Stand-ins on PATH note any call."""
    with tempfile.TemporaryDirectory() as tmp:
        home, fake = Path(tmp) / "home", Path(tmp) / "bin"
        fake.mkdir(parents=True)
        calls = Path(tmp) / "calls"
        for tool in ("hyprctl", "hyprpaper", "pkill", "killall", "kitty", "gsettings", "dconf", "qs", "nvim", "makoctl"):
            (fake / tool).write_text(f'#!/bin/sh\necho "{tool} $*" >> {calls}\n')
            (fake / tool).chmod(0o755)
        env = {**os.environ, "HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config"),
               "XDG_STATE_HOME": str(home / ".local/state"), "PATH": f"{fake}:{os.environ.get('PATH', '')}"}
        env.pop("OSTROBAR_LIVE", None)
        args = {"theme": "test/dark", "light": False, "colors": COLORS, "apps": {"wallpaper": True, "kitty": True},
                "wallpaperConf": {}}
        r = subprocess.run([sys.executable, str(HERE / "theming/apply.py"), json.dumps(args)], env=env,
                           capture_output=True, text=True)
        made = (home / ".local/state/ostrobar/theme").is_dir()
        said = calls.read_text().splitlines() if calls.exists() else []
        reloads = [c for c in said if not c.startswith(("hyprctl hyprpaper listactive", "hyprctl -j"))]   # (reading is fine)
        check("a throwaway home: its files written there", made, r.stderr)
        check("a throwaway home: nothing on the live desktop told to reload", not reloads, "; ".join(reloads))
    # the login screen's files (/var/lib/ostrobar-sddm, here a stand-in) aren't written from one either
    with tempfile.TemporaryDirectory() as tmp:
        home, state = Path(tmp) / "home", Path(tmp) / "sddm"
        state.mkdir()
        (state / "theme.conf.user").write_text("[General]\nkept=1\n")
        (state / "background-1.png").write_bytes(b"png")
        env = {**os.environ, "HOME": str(home)}
        env.pop("OSTROBAR_LIVE", None)
        code = ("import sys; from pathlib import Path; sys.path.insert(0, sys.argv[1]); import apply; "
                "apply.SDDM_STATE = Path(sys.argv[2]); print(apply.sddm(None))")
        r = subprocess.run([sys.executable, "-c", code, str(HERE / "theming"), str(state)], env=env, capture_output=True, text=True)
        check("a throwaway home: the login screen's theme left alone",
              r.stdout.strip() == "False" and (state / "theme.conf.user").read_text() == "[General]\nkept=1\n"
              and (state / "background-1.png").exists(), r.stdout + r.stderr)


def one_app_fails_test():
    """apply.main: an app whose theming fails, turned on or off, in its files or its reload, leaves
    the others to theirs (stand-ins for APPS; a scratch home)."""
    code = r'''
import json, sys
sys.path.insert(0, sys.argv[1])
import apply
done = []
def boom(a): raise OSError("broken")
def ok(name): return (lambda a: done.append((name, a is not None)) or True), (lambda a: None)
apply.APPS = {"badoff": (boom, lambda a: None), "badreload": (lambda a: True, boom),
              "goodon": ok("goodon"), "goodoff": ok("goodoff")}
sys.argv = ["apply.py", json.dumps({"theme": "t/dark", "colors": {}, "apps": {"badoff": False, "goodoff": False}})]
apply.main()
print("DONE", json.dumps(sorted(done)))
'''
    with tempfile.TemporaryDirectory() as tmp:
        env = {**os.environ, "HOME": tmp, "XDG_CONFIG_HOME": tmp + "/.config", "XDG_STATE_HOME": tmp + "/.local/state"}
        env["OSTROBAR_LIVE"] = "1"         # (the reloads too: every app here is a stand-in)
        r = subprocess.run([sys.executable, "-c", code, str(HERE / "theming")], capture_output=True, text=True, env=env)
        got = json.loads(r.stdout.split("DONE ", 1)[1]) if "DONE " in r.stdout else None
        check("one app failing (off, or its reload) leaves the others to theirs",
              got == [["goodoff", False], ["goodon", True]], r.stdout + r.stderr)


def hyprlock_test():
    """hyprlock: the theme's file sets the password field's words in the bar's language, and the
    installer's hyprlock.conf uses them (its own English first, the theme's file over it)."""
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        conf = home / ".local/state/ostrobar/theme/hyprlock.conf"
        words = {}
        for lang in ("sv", "en", "ja"):
            run(home, {"theme": "test/dark", "light": False, "colors": COLORS, "lang": lang}, ["hyprlock"])
            words[lang] = re.findall(r"^\$ob_password = (.*)$", conf.read_text(), re.M)
        check("hyprlock: the password field's words in the bar's language", words == {"sv": ["Lösenord"], "en": ["Password"], "ja": ["パスワード"]}, words)
        # the keyboard layout's name in the bar's language ($LAYOUT[…]: xkbcommon's is English)
        sys.path.insert(0, str(HERE / "theming")); import apply as A
        rules = home / "evdev.xml"
        rules.write_text("<xkbConfigRegistry><layoutList>"
                         "<layout><configItem><name>se</name><description>Swedish</description><languageList><iso639Id>swe</iso639Id></languageList></configItem>"
                         "<variantList><variant><configItem><name>nodeadkeys</name><description>Swedish (no dead keys)</description></configItem></variant></variantList></layout>"
                         "<layout><configItem><name>us</name><description>English (US, intl., with dead keys)</description><languageList><iso639Id>eng</iso639Id></languageList></configItem></layout>"
                         "<layout><configItem><name>xx</name><description>Some layout</description></configItem></layout>"
                         "</layoutList></xkbConfigRegistry>")
        iso = home / "iso.json"
        iso.write_text(json.dumps({"639-3": [{"alpha_3": "swe", "name": "Swedish"}, {"alpha_3": "eng", "name": "English"}]}))
        L = lambda lang, lays: A.layout_label(lang, lays, rules, iso)
        en = L("en", [("se", ""), ("us", "")])
        check("hyprlock: the layouts named by their language, in order; xkb's brackets kept, commas out of hyprlock's list",
              en == "$LAYOUT[Swedish,English (US · intl. · with dead keys)]", en)
        check("hyprlock: a variant: its language and what the variant adds", L("en", [("se", "nodeadkeys")]) == "$LAYOUT[Swedish (no dead keys)]", L("en", [("se", "nodeadkeys")]))
        check("hyprlock: a layout with no language: xkb's name for it", L("en", [("xx", "")]) == "$LAYOUT[Some layout]", L("en", [("xx", "")]))
        check("hyprlock: a layout xkb doesn't know → $LAYOUT as it is", L("en", [("zz", "")]) == "$LAYOUT")
        check("hyprlock: no layouts to ask about → $LAYOUT", L("sv", []) == "$LAYOUT")
        import gettext
        if gettext.translation("iso_639-3", languages=["sv"], fallback=True).gettext("Swedish") == "Svenska":
            got = L("sv", [("se", "")])     # (iso-codes' Swedish there: the language's own name, not xkb's "Svensk")
            check("hyprlock: in Swedish the Swedish layout says Svenska", got == "$LAYOUT[Svenska]", got)
        # the date: the bar's long date pattern (Qt's) as date(1)'s, in the language's locale
        check("hyprlock: Qt's Swedish long date as date(1)'s", A.qt_to_strftime("dddd d MMMM yyyy") == "%A %-d %B %Y", A.qt_to_strftime("dddd d MMMM yyyy"))
        check("hyprlock: German's dots, quoted text, short forms", A.qt_to_strftime("dddd, d. MMMM yyyy 'um' dd/MM/yy") == "%A, %-d. %B %Y um %d/%m/%y", A.qt_to_strftime("dddd, d. MMMM yyyy 'um' dd/MM/yy"))
        check("hyprlock: the date command in the language's locale", A.lock_date("dddd d MMMM yyyy", "sv_SE") == 'LC_TIME=sv_SE.UTF-8 date +"%A %-d %B %Y"', A.lock_date("dddd d MMMM yyyy", "sv_SE"))
        check("hyprlock: no pattern (an older bar) → the English one, no locale", A.lock_date("", "sv_SE") == 'date +"%A, %d %B %Y"')
        check("hyprlock: a locale that isn't one → no LC_TIME", A.lock_date("d MMMM", "sv; rm -rf") == 'date +"%-d %B"')
        mine = (HERE / "theming/apps/hyprlock/hyprlock.conf").read_text()
        check("hyprlock.conf (the installer's): the date label runs $ob_date, set before the theme's file",
              "cmd[update:60000] $ob_date" in mine and mine.index("$ob_date =") < mine.index("source ="))
        check("hyprlock.conf (the installer's): the layout's label says $ob_layout, set before the theme's file",
              "text = $ob_layout" in mine and mine.index("$ob_layout =") < mine.index("source ="))
        check("hyprlock.conf (the installer's): its field says $ob_password, set before the theme's file",
              "placeholder_text = $ob_password" in mine and mine.index("$ob_password =") < mine.index("source ="))


def profile(base, name="t.default"):
    (base / name).mkdir(parents=True)
    (base / "profiles.ini").write_text(f"[Profile0]\nName=t\nIsRelative=1\nPath={name}\nDefault=1\n")
    return base / name


def main():
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        out = home / ".local/state/ostrobar/theme"
        dark = {"theme": "test/dark", "light": False, "colors": COLORS}
        light = {"theme": "test/light", "light": True, "colors": COLORS}

        # ── Firefox and its forks ──
        forks = {"firefox": home / ".mozilla/firefox", "librewolf": home / ".librewolf",
                 "floorp": home / ".floorp", "waterfox": home / ".waterfox"}
        profs = {app: profile(base) for app, base in forks.items()}
        done, err = run(home, dark, list(forks))
        for app, prof in profs.items():
            links = {f: (prof / f).readlink() if (prof / f).is_symlink() else None
                     for f in ("chrome/ostrobar.css", "chrome/userChrome.css", "chrome/userContent.css", "user.js")}
            check(f"{app}: themed", done[app] is True)
            check(f"{app}: ostrobar.css links to {app}.css", links["chrome/ostrobar.css"] == out / f"{app}.css")
            check(f"{app}: takes Firefox's files", all(links[f] and "apps/firefox/" in str(links[f])
                                                       for f in ("chrome/userChrome.css", "chrome/userContent.css", "user.js")))
        css = (out / "firefox.css").read_text()
        check("firefox.css: the dark scheme's colours and rules", "prefers-color-scheme: dark" in css and "--ob-bg: #2d353b" in css)
        check("firefox.css: no light block yet (no light theme seen)", "prefers-color-scheme: light" not in css)
        check("firefox.css: window rules on #main-window only", "#main-window {" in css and ":root {\n    /* the tab strip" not in css)
        check("userChrome.css imports in a layer", 'layer(at-start)' in (HERE / "theming/apps/firefox/userChrome.css").read_text())
        run(home, light, ["firefox"])
        css = (out / "firefox.css").read_text()
        check("firefox.css: both schemes after a light theme", css.count("prefers-color-scheme") >= 4)
        done, _ = run(home, None, list(forks))
        check("off: every link taken out", not any((p / f).is_symlink() for p in profs.values()
                                                   for f in ("chrome/ostrobar.css", "chrome/userChrome.css", "user.js")))

        # ── Zen: rules per scheme ──
        zen = profile(home / ".zen")
        run(home, dark, ["zen"])
        css = (out / "zen.css").read_text()
        check("zen.css: rules inside the dark block", "--zen-colors-primary" in css and "prefers-color-scheme: light" not in css)
        check("zen userChrome.css: only the import", (HERE / "theming/apps/zen/userChrome.css").read_text().count("{") == 0)
        run(home, None, ["zen"])
        check("zen off: links gone", not (zen / "chrome/ostrobar.css").is_symlink())
        # newer Zen: its profiles in ~/.config/zen (taken over ~/.zen when it has a profiles.ini)
        zen_xdg = profile(home / ".config/zen")
        run(home, dark, ["zen"])
        check("zen in ~/.config/zen: linked there", (zen_xdg / "chrome/ostrobar.css").is_symlink()
              and not (zen / "chrome/ostrobar.css").is_symlink())
        run(home, None, ["zen"])

        # ── Chromium and its kin ──
        kin = {"chromium": "chromium", "chrome": "google-chrome", "brave": "BraveSoftware/Brave-Browser",
               "edge": "microsoft-edge"}
        before = {}
        for app, folder in kin.items():
            p = home / ".config" / folder / "Default/Preferences"
            p.parent.mkdir(parents=True)
            text = json.dumps({"browser": {"other": 1}, "extensions": {"theme": {"system_theme": 0}}, "x": [1, 2]})
            p.write_text(text)
            before[app] = (p, text)
        done, _ = run(home, dark, list(kin))
        for app, (p, text) in before.items():
            prefs = json.loads(p.read_text())
            check(f"{app}: GTK mode", prefs["extensions"]["theme"]["system_theme"] == 1
                  and prefs["browser"]["theme"]["color_scheme2"] == 0, json.dumps(prefs))
        run(home, None, list(kin))
        for app, (p, text) in before.items():
            check(f"{app}: off puts its Preferences back", json.loads(p.read_text()) == json.loads(text))

        # ── not installed: quiet ──
        empty = Path(tmp) / "empty"
        empty.mkdir()
        done, err = run(empty, dark, ["librewolf", "brave", "waterfox", "qutebrowser"][:3])
        check("browsers not there: nothing changed, nothing said", not any(done.values()) and not err.strip(), err)

        # ── qutebrowser ──
        run(home, dark, ["qutebrowser"])
        q = (out / "qutebrowser.py").read_text()
        got = {}

        class C:
            def __init__(self, path=""):
                object.__setattr__(self, "_p", path)

            def __getattr__(self, k):
                return C(self._p + k + ".")

            def __setattr__(self, k, v):
                got[self._p + k] = v
        exec(compile(q, "qutebrowser.py", "exec"), {"c": C(), "config": None})
        odd = {k: v for k, v in got.items() if k.startswith("colors.") and not re.fullmatch(r"#[0-9a-f]{6}|none|dark|light", str(v))
               and k != "colors.prompts.border"}
        check(f"qutebrowser: {len(got)} settings, each a colour", len(got) > 80 and not odd, json.dumps(odd))
        check("qutebrowser: the scheme for web pages", got.get("colors.webpage.preferred_color_scheme") == "dark")

        # ── Snaps: a link to snaps.css, only when it's installed; one of your own left alone ──
        style = home / ".config/snaps/style.css"
        done, _ = run(home, dark, ["snaps"], path="/nonexistent")
        check("snaps not installed: nothing made", not done["snaps"] and not style.exists() and not style.is_symlink())
        fake = Path(tmp) / "bin"
        fake.mkdir()
        (fake / "snaps").write_text("#!/bin/sh\n")
        (fake / "snaps").chmod(0o755)
        done, _ = run(home, dark, ["snaps"], path=str(fake))
        css = (out / "snaps.css").read_text() if (out / "snaps.css").exists() else ""
        check("snaps: style.css links to snaps.css", done["snaps"] and style.is_symlink() and style.readlink() == out / "snaps.css")
        check("snaps.css: libadwaita's colours for this theme", "--window-bg-color: #2d353b" in css and css.count("prefers-color-scheme") == 1)
        done, _ = run(home, dark, ["snaps"], path=str(fake))
        check("snaps: the same theme again changes nothing", done["snaps"] is False)
        run(home, None, ["snaps"], path=str(fake))
        check("snaps off: the link and the file gone", not style.is_symlink() and not (out / "snaps.css").exists())
        style.write_text("/* mine */")
        run(home, dark, ["snaps"], path=str(fake))
        check("snaps: a style.css of your own left alone", not style.is_symlink() and style.read_text() == "/* mine */")

        # ── hyprtoolkit: a link, a new one at every change (a program watches the link itself) ──
        conf = home / ".config/hypr/hyprtoolkit.conf"
        done, _ = run(home, dark, ["hyprtoolkit"])
        text = conf.read_text() if conf.exists() else ""
        check("hyprtoolkit: its config links to the bar's", done["hyprtoolkit"] and conf.is_symlink()
              and conf.readlink() == out / "hyprtoolkit.conf")
        check("hyprtoolkit: the theme's colours", "background = rgba(2d353bff)" in text and "{{" not in text.split("\n", 4)[-1])
        before = conf.lstat().st_ino
        done, _ = run(home, dark, ["hyprtoolkit"])
        check("hyprtoolkit: the same theme again changes nothing", done["hyprtoolkit"] is False and conf.lstat().st_ino == before)
        held = conf.with_name("held")       # (a second name for the old link, so its inode isn't used again)
        os.link(conf, held, follow_symlinks=False)
        other = {**dark, "colors": {**dark["colors"], "bg": "#101010"}}
        done, _ = run(home, other, ["hyprtoolkit"])
        check("hyprtoolkit: a change puts a new link there", done["hyprtoolkit"] and conf.is_symlink()
              and conf.lstat().st_ino != before and "rgba(101010ff)" in conf.read_text())
        run(home, None, ["hyprtoolkit"])
        check("hyprtoolkit off: the link and the file gone", not conf.is_symlink() and not (out / "hyprtoolkit.conf").exists())
        conf.write_text("# mine")
        run(home, dark, ["hyprtoolkit"])
        check("hyprtoolkit: a config of your own left alone", not conf.is_symlink() and conf.read_text() == "# mine")

    cursor_test()
    wallpaper_test()
    throwaway_home_test()
    one_app_fails_test()
    hyprlock_test()
    print(f"\n{'all passed' if not bad else f'{bad} failed'}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
