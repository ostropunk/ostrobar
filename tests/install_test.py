#!/usr/bin/env python3
"""Tests for how commands/install.py keeps your config following what's installed, in a scratch home
with made-up programs on PATH and a stand-in pacman (yours are never touched):
    python3 tests/install_test.py      (exit 1 on a failure)

- --apps --status --tidy: the first time takes what's there as known (and tidies); a program that
  appears is a new app; one that goes is taken out of themeApps; --apps-off turns one off and it's
  asked about no more; a pill whose package goes is asked about, --pills-keep quiets it until the
  package is back, --pills-off takes it off the bar, comments and all else as they were
- --pills-remove takes a pill off the bar and out of the background services, whatever the reason
- theming/apps/autoconfig/put-in.sh leaves a browser with an autoconfig of its own (LibreWolf) alone
- the accessibility step: Hyprland's config (Orca at login and on Super+Alt+S, $TERMINAL, zoom keys,
  a large cursor, no animations, squeekboard), the terminal on Super+Return, the GNOME settings (a
  stand-in gsettings), Chromium's flag; a second run changes nothing; --undo takes it all back;
  the needs set up already are found again (--access --status too); the packages they take
- Super+B for the keyboard on the bar: added once, a Super+B of your own left alone
- a Mac's top row (/etc/modprobe.d/hid_apple.conf, stand-ins): a file of yours copied first, --undo
  puts it back or takes ours out, one changed since is left alone
- the clipboard history step: cliphist's watchers into hyprland.lua, the history in RAM (db-path in the
  runtime folder), an old history on disk moved there and its disk copy gone; a second run changes
  nothing; a db-path of your own elsewhere is left alone
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

# Run from a git hook, git's own variables point every git command (the scratch clone's too) at the
# repository being committed: its index was emptied that way. The test's git commands find their
# repositories themselves.
for _k in subprocess.run(["git", "rev-parse", "--local-env-vars"], capture_output=True, text=True).stdout.split():
    os.environ.pop(_k, None)

HERE = Path(__file__).resolve().parents[1]
CONFIG = """// test
{
    "themeApps": {
        "kitty": true, "brave": false,
        "edge": false
    },
    "bar": {
        "left": [
            "workspaces",
            // cava's bars
            { "music": ["musicClient", "cava", "music"] }
        ],
        "center": ["clock"],
        "right": ["power"]
    },
    "theme": "nord/dark"
}
"""
bad = 0


def check(name, ok, detail=""):
    global bad
    print(f"{'ok  ' if ok else 'FAIL'} {name}" + (f": {detail}" if detail and not ok else ""))
    bad += not ok


def main():
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        fakebin = home / "bin"
        fakebin.mkdir()
        for tool in ("python3", "sh", "bash"):
            (fakebin / tool).symlink_to(shutil.which(tool))
        # pacman -T: the packages named in $FAKE_MISSING are missing
        (fakebin / "pacman").write_text('#!/bin/sh\n[ "$1" = -T ] || exit 0\nshift\nfor p; do case " $FAKE_MISSING " in *" $p "*) echo "$p";; esac; done\n')
        (fakebin / "pacman").chmod(0o755)

        def have(*cmds, gone=()):
            for c in cmds:
                (fakebin / c).write_text("#!/bin/sh\n")
                (fakebin / c).chmod(0o755)
            for c in gone:
                (fakebin / c).unlink()

        cfg = home / ".config/ostrobar/config.json"
        cfg.parent.mkdir(parents=True)
        cfg.write_text(CONFIG)
        state = home / ".local/state/ostrobar/apps.json"

        def install(*args, missing=""):
            env = {"HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config"),
                   "XDG_STATE_HOME": str(home / ".local/state"), "PATH": str(fakebin), "FAKE_MISSING": missing}
            r = subprocess.run([shutil.which("python3"), str(HERE / "commands/install.py"), *args],
                               capture_output=True, text=True, env=env)
            if r.returncode:
                raise SystemExit(f"install.py {' '.join(args)} failed:\n{r.stdout}\n{r.stderr}")
            return r.stdout

        def status(missing=""):
            return json.loads(install("--apps", "--status", "--tidy", missing=missing))

        def theme_apps():
            import importlib.util
            spec = importlib.util.spec_from_file_location("check", HERE / "elements/scripts/needs.py")
            check_mod = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(check_mod)
            return check_mod.loads(cfg.read_text()).get("themeApps", {})

        have("kitty", "cava")
        s = status()
        check("first time: nothing asked", s["new"] == [] and s["pills"] == [], s)
        check("first time: brave and edge (not installed) tidied away", sorted(s["gone"]) == ["Brave", "Edge"], s)
        check("  only those entries changed", theme_apps() == {"kitty": True}
              and "// cava's bars" in cfg.read_text() and '"kitty": true' in cfg.read_text(), cfg.read_text())
        check("first time: kitty and cava known", {"kitty", "cava"} <= set(json.loads(state.read_text())["known"]))

        have("qutebrowser")
        s = status()
        check("qutebrowser installed: asked about", [a["app"] for a in s["new"]] == ["qutebrowser"], s)
        check("  needs a line in its config", s["new"] and s["new"][0]["line"] is True)
        install("--apps-off", "qutebrowser")
        check("--apps-off: qutebrowser false in themeApps", theme_apps().get("qutebrowser") is False, theme_apps())
        check("  asked about no more", status()["new"] == [])

        have(gone=["kitty"])
        s = status()
        check("kitty removed: said", s["gone"] == ["kitty"], s)
        check("  and out of themeApps", "kitty" not in theme_apps(), theme_apps())
        have("kitty")
        s = status()
        check("kitty back: asked about again", [a["app"] for a in s["new"]] == ["kitty"], s)

        s = status(missing="cava")
        check("cava's package gone: the cava pill asked about", s["pills"] == [{"pill": "cava", "packages": ["cava"]}], s)
        install("--pills-keep", "cava", missing="cava")
        check("--pills-keep: asked no more", status(missing="cava")["pills"] == [])
        status()
        check("  the package back: forgotten", json.loads(state.read_text()).get("keepPills") == {})
        install("--pills-off", "cava", missing="cava")
        text = cfg.read_text()
        check("--pills-off: cava off the bar, the rest as it was",
              '{ "music": ["musicClient", "music"] }' in text and "// cava's bars" in text and '"right": ["power"]' in text, text)
        out = install("--pills-off", "music")
        check("--pills-off for a pill with its packages: nothing done", "Nothing to take off" in out
              and '"musicClient", "music"' in cfg.read_text(), out)
        # --pills-remove (the bell's "Take the pill off the bar": another notification daemon kept):
        # whatever the reason, off the bar and out of the background services
        text = cfg.read_text().replace('"right": ["power"]', '"right": ["notification", "power"]')
        cfg.write_text(text.replace('"theme"', '"services": ["notification", "clock"],\n    "theme"'))
        install("--pills-remove", "notification")
        text = cfg.read_text()
        check("--pills-remove: off the bar and out of the services, the rest as it was",
              '"right": ["power"]' in text and '"notification"' not in text and '"clock"' in text
              and "// cava's bars" in text, text)

        # ── put-in.sh: one autoconfig per browser ──
        root = home / "browsers"
        for b, own in (("ff", ""), ("lw", 'pref("general.config.filename", "librewolf.cfg");\n')):
            (root / b / "defaults/pref").mkdir(parents=True)
            (root / b / "defaults/pref/local-settings.js").write_text(own)
        (root / "lib").mkdir()
        for f in ("autoconfig.js", "ostrobar.cfg"):
            (root / "lib" / f).write_text("")
        script = (HERE / "theming/apps/autoconfig/put-in.sh").read_text()
        script = (script.replace("lib=/usr/local/share/ostrobar-autoconfig", f"lib={root}/lib")
                  .replace("for b in /usr/lib/firefox /opt/zen-browser-bin /usr/lib/floorp /opt/waterfox; do",
                           f"for b in {root}/ff {root}/lw; do")
                  .replace(" -o root -g root", ""))
        r = subprocess.run(["sh", "-c", script], capture_output=True, text=True)
        check("put-in.sh: into a browser without an autoconfig", (root / "ff/ostrobar.cfg").exists(), r.stderr)
        check("put-in.sh: not into LibreWolf (its own)", not (root / "lw/ostrobar.cfg").exists() and "left alone" in r.stderr)

        # a question alone (--list, --status without --apps / --access) changes nothing: it once fell
        # through to a whole install run, with real changes; so does what only goes with another
        # (--tidy, --row / --monitor / --mode without --pills-add)
        before = cfg.read_text()
        for q in (["--list"], ["--status"], ["--tidy"], ["--row", "right"], ["--monitor", "DP-1"], ["--mode", "game"]):
            env = {"HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config"),
                   "XDG_STATE_HOME": str(home / ".local/state"), "PATH": str(fakebin)}
            r = subprocess.run([shutil.which("python3"), str(HERE / "commands/install.py"), *q],
                               capture_output=True, text=True, env=env, stdin=subprocess.DEVNULL, timeout=60)
            check(f"{q[0]} alone: says what it goes with, changes nothing",
                  r.returncode == 2 and cfg.read_text() == before and not (home / ".local/state/ostrobar/installer").exists()
                  and not (home / ".local/bin/ostrobar").exists(), (r.returncode, r.stdout[-300:]))

        # --access by itself (⚙ opens it in a terminal) runs to its end: a local "needs" once hid the
        # module and it stopped at the packages
        r = subprocess.run([shutil.which("python3"), str(HERE / "commands/install.py"), "--dry-run", "--access"],
                           capture_output=True, text=True, env=env, input="\n" * 40, timeout=60)
        check("--access alone: runs to its end", r.returncode == 0 and "Traceback" not in r.stderr, r.stderr[-400:])

    slim_test()
    clipboard_test()
    input_method_test()
    accessibility_test()
    bar_binds_test()
    default_bar_test()
    mac_keys_test()
    print(f"\n{'all passed' if not bad else f'{bad} failed'}")
    return 1 if bad else 0


def slim_test():
    """A slim install: install.sh's core list is install.py's; the folders for a config (its bar's and its
    modes' pills); then a real one, cloned from this repository's last commit as install.sh clones it:
    only the core there, a pill fetched, --docs and --no-docs, --full."""
    sys.path.insert(0, str(HERE / "commands"))
    sys.path.insert(0, str(HERE / "elements" / "scripts"))
    import re
    import install
    sh = re.search(r"^CORE_DIRS=\((.*)\)$", (HERE / "install.sh").read_text(), re.M)
    check("slim: install.sh's core folders are install.py's", sh and sh.group(1).split() == install.CORE_DIRS,
          sh and sh.group(1))
    folders = install.slim_folders({"bar": {"left": ["weather", {"clock": ["calendar", "clock"]}]},
                                    "modes": {"game": {"bar": {"right": ["capture"]}}}}, ["docs"])
    check("slim: the folders for a config", all(f"pills/{n}" in folders for n in ("weather", "calendar", "clock", "capture"))
          and "pills/mail" not in folders and "docs" in folders and "tests" not in folders, folders)

    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        clone = tmp / "ostrobar"
        env = {**os.environ, "HOME": str(tmp), "XDG_CONFIG_HOME": str(tmp / ".config"), "XDG_STATE_HOME": str(tmp / "state"),
               "GIT_CONFIG_NOSYSTEM": "1"}
        def git(*a, cwd=None):
            return subprocess.run(["git", *a], cwd=cwd, env=env, capture_output=True, text=True)
        r = git("clone", "-q", "--sparse", "--no-local", str(HERE), str(clone))
        r = r if r.returncode else git("-C", str(clone), "sparse-checkout", "set", "--cone", *install.CORE_DIRS)
        if r.returncode:
            check("slim: a sparse clone", False, r.stderr)
            return
        pills = sorted(p.name for p in (clone / "pills").iterdir())
        check("slim: only the core's pills (and the catalog)", pills == ["catalog.json", "configCheck", "settings"], pills)
        check("slim: no docs, tests or devtools", not any((clone / d).exists() for d in ("docs", "tests", "devtools")))
        def helper(code):
            return subprocess.run(["python3", "-c", "import sys; sys.path[:0] = [sys.argv[1] + '/commands', sys.argv[1] + '/elements/scripts']\n"
                                   "import install; install.ask = lambda *a, **k: True\n" + code, str(clone)],
                                  env=env, capture_output=True, text=True, stdin=subprocess.DEVNULL)
        r = helper("import needs; print(' '.join(needs.used_pills(needs.load_config())))")
        check("slim: the default bar's pills are known before they're there (the installer pre-ticks them)",
              all(n in r.stdout.split() for n in ("weather", "clock", "workspaces", "music")), r.stdout + r.stderr)
        r = helper("print(install.fetch_pills(['weather'], False))")
        check("slim: a chosen pill fetched", (clone / "pills/weather/WeatherPill.qml").exists() and r.stdout.strip().endswith("[]"),
              r.stdout + r.stderr)
        check("slim: the import list made for it", "import qs.pills.weather" in (clone / "pillset/Imports.qml").read_text()
              if (clone / "pillset/Imports.qml").exists() else False)
        helper("install.extras(['docs'], [], False)")
        check("slim: --docs", (clone / "docs/guide.md").exists() or (clone / "docs").is_dir())
        helper("install.extras([], ['docs'], False)")
        check("slim: --no-docs", not (clone / "docs").exists() and (clone / "pills/weather").is_dir())
        r = subprocess.run(["python3", "-I", str(clone / "elements/scripts/pillset.py"), "--tidy", "--dry-run"],
                           env=env, capture_output=True, text=True)
        check("slim: the bar's tidy-up sees a slim install", '"slim": true' in r.stdout, r.stdout + r.stderr)
        helper("install.make_full(False)")
        check("slim: --full: every folder again", (clone / "pills/mail").is_dir() and (clone / "docs").is_dir())


GSETTINGS = r'''#!/bin/sh
# a stand-in gsettings: "schema key value" lines in $GSETTINGS_STORE
s="$GSETTINGS_STORE"
case "$1" in
  get) v=$(grep "^$2 $3 " "$s") || exit 1; printf '%s\n' "${v#"$2 $3 "}" ;;
  set) grep -v "^$2 $3 " "$s" > "$s.new"; printf '%s %s %s\n' "$2" "$3" "$4" >> "$s.new"; mv "$s.new" "$s" ;;
esac
'''


def accessibility_test():
    """install.accessibility in a scratch home, every question answered yes; gsettings a stand-in that
    keeps its values in a file."""
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        bin_ = home / "bin"
        bin_.mkdir()
        for tool in ("sh", "grep", "mv"):
            (bin_ / tool).symlink_to(shutil.which(tool))
        store = home / "gsettings"
        start = ("org.gnome.desktop.interface cursor-size 24\norg.gnome.desktop.interface enable-animations true\n"
                 "org.gnome.desktop.interface text-scaling-factor 1.0\norg.gnome.desktop.interface toolkit-accessibility false\n"
                 "org.gnome.desktop.a11y.applications screen-reader-enabled false\n"
                 "org.gnome.desktop.a11y.applications screen-keyboard-enabled false\n"
                 "org.gnome.desktop.a11y.interface high-contrast false\n")
        store.write_text(start)
        (bin_ / "gsettings").write_text(GSETTINGS)
        (bin_ / "chromium").write_text("#!/bin/sh\n")
        for b in ("gsettings", "chromium"):
            (bin_ / b).chmod(0o755)
        hypr = home / ".config/hypr/hyprland.lua"
        hypr.parent.mkdir(parents=True)
        mine = ('local terminal = "kitty"\nlocal mainMod = "SUPER"\nhl.env("XCURSOR_SIZE", "24")\n'
                'hl.env("HYPRCURSOR_SIZE", "24")\nhl.env("TERMINAL", "kgx")\n')
        hypr.write_text(mine)
        env = {"HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config"), "XDG_STATE_HOME": str(home / ".local/state"),
               "PATH": str(bin_), "GSETTINGS_STORE": str(store)}
        needs = ["screenReader", "zoom", "largeText", "highContrast", "reduceMotion", "bigCursor", "osk"]
        code = ("import sys, json; sys.path.insert(0, %r); import install; install.ask = lambda *a, **k: True; "
                "access = {'needs': %r, 'terminal': 'gnome-terminal', 'browser': False}; install.accessibility(access, False); "
                "print('PKGS', json.dumps(sorted(install.a11y_packages(access)))); "
                "print('ON', json.dumps(sorted(install.a11y_on({'theme': 'highcontrast/dark', 'look': {'scale': 125}, "
                "'reduceMotion': True}, open(%r).read()))))") % (str(HERE / "commands"), needs, str(hypr))

        def run(c=code):
            r = subprocess.run([sys.executable, "-I", "-c", c], capture_output=True, text=True, env=env)
            if r.returncode:
                raise SystemExit(f"accessibility failed:\n{r.stdout}\n{r.stderr}")
            return r.stdout

        out = run()
        lua = hypr.read_text()
        check("a11y: Orca at login, on Super+Alt+S", 'hl.exec_cmd("orca")' in lua and 'mainMod .. " + ALT + S"' in lua, lua)
        check("a11y: $TERMINAL a terminal Orca reads (GNOME Console's line replaced)",
              'hl.env("TERMINAL", "gnome-terminal")' in lua and '"kgx")' not in lua.split("was")[0], lua)
        check("a11y: Super+Return opens it", 'local terminal = "gnome-terminal"' in lua and 'local terminal = "kitty"' not in lua, lua)
        check("a11y: the zoom keys", lua.count("zoom_factor") >= 3 and '" + ALT + 8"' in lua, lua)
        check("a11y: a large cursor (the lines there changed)", 'hl.env("XCURSOR_SIZE", "48")' in lua
              and 'hl.env("HYPRCURSOR_SIZE", "48")' in lua and '"24"' not in lua, lua)
        check("a11y: no animations; squeekboard at login", "animations = { enabled = false }" in lua
              and 'exec_cmd("squeekboard")' in lua, lua)
        g = store.read_text()
        check("a11y: the GNOME settings", all(s in g for s in (
            "screen-reader-enabled true", "toolkit-accessibility true", "screen-keyboard-enabled true",
            "text-scaling-factor 1.25", "high-contrast true", "enable-animations false", "cursor-size 48")), g)
        flags = home / ".config/chromium-flags.conf"
        check("a11y: Chromium's flag", flags.exists() and "--force-renderer-accessibility" in flags.read_text())
        pkgs = json.loads(out.split("PKGS ", 1)[1].splitlines()[0])
        check("a11y: the packages", pkgs == sorted(["orca", "speech-dispatcher", "espeak-ng", "at-spi2-core", "squeekboard",
                                                    "gnome-terminal", "espeakup"]), pkgs)
        on = json.loads(out.split("ON ", 1)[1].splitlines()[0])
        check("a11y: what's set up is found again", on == sorted(needs), on)
        r = subprocess.run([sys.executable, str(HERE / "commands/install.py"), "--access", "--status"],
                           capture_output=True, text=True, env=env)
        st = json.loads(r.stdout or "{}")
        r2 = subprocess.run([sys.executable, "-I", "-c", "import sys; sys.path.insert(0, %r); import install; "
                             "install.answer = lambda q: print('PROMPT', q) or ''; "
                             "print(install.choose_many([('a', 'A', ''), ('b', 'B b', '')], ['b'], keys=False, question='Q?', "
                             "short={'b': 'B'}))" % str(HERE / "commands")], capture_output=True, text=True, env=env)
        check("a11y: the prompt line says the question and what's chosen", "PROMPT Q? Chosen: B. Numbers" in r2.stdout, r2.stdout + r2.stderr)
        check("a11y: --access --status (the settings' list)", st.get("on") == ["bigCursor", "osk", "screenReader", "zoom"]
              and st.get("hyprland") is True, r.stdout + r.stderr)
        out = run()
        check("a11y: a second run changes nothing", hypr.read_text() == lua and store.read_text() == g
              and flags.read_text().count("accessibility") == 1, out)
        undo = ("import sys; sys.path.insert(0, %r); import install; install.ask = lambda *a, **k: True; "
                "install.answer = lambda *a: ''; install.undo()") % str(HERE / "commands")
        out = run(undo)
        check("a11y: --undo takes it all back", hypr.read_text() == mine and not flags.exists()
              and sorted(store.read_text().splitlines()) == sorted(start.splitlines()), out + hypr.read_text() + store.read_text())


def bar_binds_test():
    """install.bar_binds: the line that loads the bar's Hyprland binds added to hyprland.lua (asked); a
    bind of the bar's there (Super+B) moved over (its line commented out, asked, yes by default), a
    key there that runs something else (playerctl) only when you say yes; the binds file then has
    both; a second run changes nothing."""
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        hypr = home / ".config/hypr/hyprland.lua"
        hypr.parent.mkdir(parents=True)
        start = ('local mainMod = "SUPER"\n'
                 'hl.bind(mainMod .. " + B", hl.dsp.exec_cmd("qs -p ~/.config/quickshell/ostrobar ipc call bar nav"))\n'
                 'hl.bind("XF86AudioPlay", hl.dsp.exec_cmd("playerctl play-pause"), { locked = true })\n')
        hypr.write_text(start)
        env = {"HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config"), "XDG_STATE_HOME": str(home / ".local/state"),
               "PATH": "/nonexistent"}

        def step(answer):
            code = ("import sys; sys.path.insert(0, %r); import install, keys; install.ask = %s; "
                    "keys.path().exists() or keys.write(keys.synced('', 'arrows', {'music'})); "
                    "install.bar_binds(False)") % (str(HERE / "commands"), answer)
            r = subprocess.run([sys.executable, "-I", "-c", code], capture_output=True, text=True, env=env)
            if r.returncode:
                raise SystemExit(f"bar_binds failed:\n{r.stdout}\n{r.stderr}")
            return r.stdout

        binds = home / ".local/state/ostrobar/keys/hyprland.lua"
        step("lambda q, default=True: default")             # (each question as its default)
        lua = hypr.read_text()
        check("bar binds: the line that loads them", 'pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/keys/hyprland.lua")' in lua, lua)
        check("bar binds: Super+B of the bar's moved (commented out)", '-- hl.bind(mainMod .. " + B"' in lua, lua)
        check("bar binds: …playerctl's key kept (no by default)", '\nhl.bind("XF86AudioPlay", hl.dsp.exec_cmd("playerctl' in lua, lua)
        written = binds.read_text() if binds.exists() else ""
        check("bar binds: the file binds Super+B, not the kept key", 'hl.bind("SUPER + B"' in written and "XF86AudioPlay" not in written, written)
        check("bar binds: keys.json kept Super+B's key (mirrored)", '"bar.nav": ["Super+b"]' in (home / ".config/ostrobar/keys.json").read_text())
        step("lambda q, default=True: True")
        lua = hypr.read_text()
        written = binds.read_text()
        check("bar binds: yes to playerctl's key: moved, the bar binds it", '-- hl.bind("XF86AudioPlay"' in lua and "XF86AudioPlay" in written, lua + written)
        out = step("lambda q, default=True: True")
        check("bar binds: a second run changes nothing", hypr.read_text() == lua and "✓" in out, out)


def default_bar_test():
    """install.layout_for: every pill of the default bar chosen, nothing on the bar yet → exactly
    config.default.json's bar (where a new pill goes is read from there: a copy once drifted)."""
    sys.path.insert(0, str(HERE / "commands"))
    import install
    sys.path.insert(0, str(HERE / "elements" / "scripts"))
    import needs
    want = {r: v for r, v in needs.loads(needs.DEFAULT_CONFIG.read_text())["bar"].items() if r in ("left", "center", "right")}
    got = install.layout_for(None, install.names_in(want, install.PILLS))
    check("the default bar: every pill chosen gives config.default.json's bar", got == want, json.dumps(got))


def mac_keys_test():
    """install.mac_fn_keys with stand-ins for /etc/modprobe.d/hid_apple.conf and hid_apple's fnmode, and
    a sudo that runs the command as you: a file of yours there is copied first, --undo puts it back
    (none there: --undo takes ours out); one changed since is left alone."""
    for mine in ("options hid_apple swap_opt_cmd=1\n", None):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            conf, param, fake = home / "etc/hid_apple.conf", home / "sys/fnmode", home / "bin"
            for d in (conf.parent, param.parent, fake):
                d.mkdir(parents=True)
            param.write_text("1\n")
            if mine is not None:
                conf.write_text(mine)
            (fake / "sudo").write_text('#!/bin/sh\nexec "$@"\n')
            (fake / "sudo").chmod(0o755)
            env = {"HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config"), "XDG_STATE_HOME": str(home / ".local/state"),
                   "PATH": f"{fake}:/usr/bin:/bin"}
            pre = ("import sys; from pathlib import Path; sys.path.insert(0, %r); import install; "
                   "install.ask = lambda *a, **k: True; install.answer = lambda *a: ''; "
                   "install.apple_keyboard = lambda: True; install.HID_CONF = Path(%r); install.HID_PARAM = Path(%r); "
                   ) % (str(HERE / "commands"), str(conf), str(param))
            what = "yours there" if mine else "none there"

            def go(code):
                r = subprocess.run([sys.executable, "-I", "-c", pre + code], capture_output=True, text=True, env=env)
                if r.returncode:
                    raise SystemExit(f"mac_fn_keys failed:\n{r.stdout}\n{r.stderr}")
                return r.stdout

            go("install.mac_fn_keys(False)")
            check(f"mac keys ({what}): written", "fnmode=2" in conf.read_text() and param.read_text().strip() == "2", conf.read_text())
            out = go("install.undo()")
            check(f"mac keys ({what}): --undo puts it back", conf.read_text() == mine if mine else not conf.exists(), out)
            if mine:
                time.sleep(1.1)         # (a run's folder is named by its second)
                go("install.mac_fn_keys(False)")
                conf.write_text("options hid_apple fnmode=1\n")      # changed since
                go("install.undo()")
                check("mac keys: one changed since is left alone", conf.read_text() == "options hid_apple fnmode=1\n")


def input_method_test():
    """install.input_method in a scratch home: fcitx5 there, hyprland.lua without it → the env lines and
    fcitx5 at login added (asked: yes); a second run sees it set up; no fcitx5 → nothing asked."""
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        bin_ = home / "bin"
        bin_.mkdir()
        hypr = home / ".config/hypr/hyprland.lua"
        hypr.parent.mkdir(parents=True)
        hypr.write_text("-- mine\n")
        env = {"HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config"), "XDG_STATE_HOME": str(home / ".local/state"),
               "PATH": str(bin_)}
        code = ("import sys; sys.path.insert(0, %r); import install; install.ask = lambda *a, **k: True; "
                "install.input_method(False)") % str(HERE / "commands")

        def step():
            r = subprocess.run([sys.executable, "-I", "-c", code], capture_output=True, text=True, env=env)
            if r.returncode:
                raise SystemExit(f"input_method failed:\n{r.stdout}\n{r.stderr}")
            return r.stdout

        step()
        check("input method: nothing without one installed", hypr.read_text() == "-- mine\n")
        (bin_ / "fcitx5").write_text("#!/bin/sh\n")
        (bin_ / "fcitx5").chmod(0o755)
        step()
        lua = hypr.read_text()
        check("input method: QT_IM_MODULES, XMODIFIERS, fcitx5 at login",
              'hl.env("QT_IM_MODULES", "wayland;fcitx")' in lua and '"@im=fcitx"' in lua and 'exec_cmd("fcitx5 -d")' in lua)
        out = step()
        check("input method: a second run changes nothing", hypr.read_text() == lua and "✓" in out, out)


def clipboard_test():
    """install.clipboard_history in a scratch home, every question answered yes; no Hyprland session
    (HYPRLAND_INSTANCE_SIGNATURE unset), so nothing is started."""
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        bin_ = home / "bin"
        bin_.mkdir()
        (bin_ / "cliphist").write_text("#!/bin/sh\n")
        (bin_ / "cliphist").chmod(0o755)
        for tool in ("shred", "pgrep"):
            if shutil.which(tool):
                (bin_ / tool).symlink_to(shutil.which(tool))
        hypr = home / ".config/hypr/hyprland.lua"
        hypr.parent.mkdir(parents=True)
        hypr.write_text("-- mine\n")
        old = home / ".cache/cliphist/db"
        old.parent.mkdir(parents=True)
        old.write_bytes(b"history")
        runtime = home / "run"
        runtime.mkdir()
        env = {"HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config"), "XDG_STATE_HOME": str(home / ".local/state"),
               "XDG_CACHE_HOME": str(home / ".cache"), "XDG_RUNTIME_DIR": str(runtime), "PATH": str(bin_)}
        code = ("import sys; sys.path.insert(0, %r); import install; install.ask = lambda *a, **k: True; "
                "install.clipboard_history(['launcher'], False)") % str(HERE / "commands")

        def step():
            r = subprocess.run([sys.executable, "-I", "-c", code], capture_output=True, text=True, env=env)
            if r.returncode:
                raise SystemExit(f"clipboard_history failed:\n{r.stdout}\n{r.stderr}")
            return r.stdout

        step()
        lua = hypr.read_text()
        conf = home / ".config/cliphist/config"
        check("clipboard: the watchers into hyprland.lua", lua.startswith("-- mine\n") and lua.count("cliphist store") == 2)
        check("clipboard: db-path in the runtime folder", conf.exists() and f"db-path {runtime}/cliphist/db" in conf.read_text())
        check("clipboard: the old history moved into RAM, gone from disk",
              (runtime / "cliphist/db").read_bytes() == b"history" and not old.exists())
        out = step()
        check("clipboard: a second run changes nothing", hypr.read_text() == lua and conf.read_text().count("db-path") == 1
              and out.count("✓") == 2, out)
        conf.write_text("db-path /somewhere/else/db\n")
        step()
        check("clipboard: a db-path of your own is left alone", conf.read_text() == "db-path /somewhere/else/db\n")


if __name__ == "__main__":
    sys.exit(main())
