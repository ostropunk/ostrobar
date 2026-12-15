#!/usr/bin/env python3
"""The apps that follow the theme are the same everywhere they're listed: what themes them (theming/apply.py
APPS), what the installer knows of them (commands/install.py THEME_APPS), their packages (dependencies.json),
the defaults (config.default.json) and the documentation (docs/reference/theme-apps.md). One left out of a
list follows the theme but isn't offered, or shows in ⚙ by its bare name.
Also: the browsers with the live autoconfig, in install.py, put-in.sh and the pacman hook; and every title is
a name or a text there is.
    python3 tests/themeapps_test.py      (exit 1 on a difference)
"""
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT / d) for d in ("commands", "theming", "elements/scripts")]
os.environ["LANG"] = "C"
import apply  # noqa: E402
import install  # noqa: E402
import needs  # noqa: E402

bad = 0


def same(what, got, want):
    global bad
    lacks, more = sorted(set(want) - set(got)), sorted(set(got) - set(want))
    ok = not lacks and not more
    bad += not ok
    print(("ok   " if ok else "FAIL ") + what + ("" if not lacks else f"; lacks {lacks}") + ("" if not more else f"; only there: {more}"))


deps = needs.parse(ROOT / "dependencies.json")
same("commands/install.py THEME_APPS", install.THEME_APPS, apply.APPS)
same("dependencies.json themeApps", deps["themeApps"], apply.APPS)
same("config.default.json themeApps", needs.parse(ROOT / "config.default.json")["themeApps"], apply.APPS)
table = (ROOT / "docs/reference/theme-apps.md").read_text().split("\n## ")[0]
same("docs/reference/theme-apps.md", {n for line in table.splitlines() if line.startswith("| ") and not line.startswith("| App")
                                      for n in re.findall(r"`([\w-]+)`", line.split(" | ")[1])}, apply.APPS)
same("dependencies.json themeAppsIfThere: apps there are", set(deps["themeAppsIfThere"]) - set(apply.APPS), [])

folders = {app: str(d) for app, (d, _) in install.AUTOCONFIG_BROWSERS.items()}
put_in = re.search(r"^for b in (.*); do$", (ROOT / "theming/apps/autoconfig/put-in.sh").read_text(), re.M)[1].split()
same("autoconfig/put-in.sh: the browsers' folders", put_in, folders.values())
hook = re.findall(r"^Target = (.+)$", (ROOT / "theming/apps/autoconfig/ostrobar-autoconfig.hook").read_text(), re.M)
same("the pacman hook: the browsers' packages", hook, [p for app in folders for p in deps["themeApps"][app]])

english = needs.parse(ROOT / "languages/en.json")["text"]
same("titles that are keys: texts there are", [a.title[4:] for a in install.THEME_APPS.values()
                                             if a.title.startswith("bar.") and a.title[4:] not in english], [])
same("a line to add: its files and what to look for", [n for n, a in install.THEME_APPS.items()
                                                     if (a.how == "line") != bool(a.files and a.marker)], [])
print("all passed" if not bad else f"{bad} failed")
sys.exit(1 if bad else 0)
