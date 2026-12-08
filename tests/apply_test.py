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
apply.desktop = lambda a: {"font": "Sans", "monoFont": "Mono", "fontSize": "11"}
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


def run(home, args, apps, path=None):
    env = {**os.environ, "HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config"),
           "XDG_STATE_HOME": str(home / ".local/state")}
    if path is not None:
        env["PATH"] = path
    r = subprocess.run([sys.executable, "-c", RUNNER, str(HERE / "theming"), json.dumps(args), json.dumps(apps)],
                       capture_output=True, text=True, env=env)
    if r.returncode:
        raise SystemExit(f"apply.py failed:\n{r.stderr}")
    return json.loads(r.stdout), r.stderr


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

    throwaway_home_test()
    print(f"\n{'all passed' if not bad else f'{bad} failed'}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
