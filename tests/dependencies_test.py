#!/usr/bin/env python3
"""The programs the code runs are in the package lists, so the install helper and
`commands/check.py` see them (an alarm with no sound package rang silently; the bar ran notify-send,
jq and wl-copy with none of them listed).

A program run in a pill's folder needs its package in that pill's <Name>Config.json "dependencies"
or in the bar's (dependencies.json "bar"); run anywhere else (elements/, shell.qml, Bar.qml), in the
bar's or, for what an automation sets, the automations' (dependencies.json "automations"). Left out: systemd's programs
(every Arch system has them); a line that first asks whether the program is there (`shutil.which`,
`command -v`); the keyring's secret-tool, which elements/scripts/needs.py checks as a keyring of its
own; install.sh, which runs before anything is installed. Comments and Python docstrings too.
    python3 tests/dependencies_test.py      (exit 1 on a find)
"""
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "elements" / "scripts"))
import needs  # noqa: E402

# a program (or a file it plays) → the Arch package with it
PROGRAMS = {
    "notify-send": "libnotify", "wl-copy": "wl-clipboard", "wl-paste": "wl-clipboard", "jq": "jq",
    "git": "git", "xdg-open": "xdg-utils", "pw-play": "pipewire", "pw-cat": "pipewire",
    "alarm-clock-elapsed.oga": "sound-theme-freedesktop", "gdbus": "glib2",
    "grim": "grim", "slurp": "slurp", "hyprshot": "hyprshot", "hyprpicker": "hyprpicker",
    "cliphist": "cliphist", "playerctl": "playerctl", "brightnessctl": "brightnessctl",
    "nmcli": "networkmanager", "bluetoothctl": "bluez-utils", "khal": "khal", "vdirsyncer": "vdirsyncer",
    "kdeconnect-cli": "kdeconnect", "wpctl": "wireplumber", "pactl": "libpulse", "curl": "curl",
    "gpu-screen-recorder": "gpu-screen-recorder", "hyprsunset": "hyprsunset", "hyprpaper": "hyprpaper",
}
SKIP_DIRS = {"tests", "docs", "devtools", "commands", "node_modules", "hardware"}
ASKS_FIRST = re.compile(r"shutil\.which\(|command -v")


def code_lines(path):
    script = path.suffix in (".py", ".sh")
    in_doc = False
    for n, line in enumerate(path.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
        s = line.strip()
        if path.suffix == ".py" and s.count('"""') == 1:
            in_doc = not in_doc
            continue
        if in_doc or s.startswith("//") or s.startswith("*") or (script and s.startswith("#")):
            continue
        yield n, re.sub(r"\s#\s.*$" if script else r"\s//\s.*$", "", line)


def main():
    deps = needs.parse(ROOT / "dependencies.json")
    bar = deps["bar"]
    automations = {pkg for pkgs in deps["automations"].values() for pkg in pkgs}
    bad = []
    for top, dirs, names in os.walk(ROOT):
        dirs[:] = [d for d in dirs if not d.startswith(".") and d not in SKIP_DIRS]
        for name in names:
            path = Path(top) / name
            if path.suffix not in (".qml", ".js", ".py", ".sh") or path == ROOT / "install.sh":
                continue
            rel = path.relative_to(ROOT).as_posix()
            pill = re.match(r"pills/([^/]+)/", rel)
            listed = set(bar) | (set(needs.pill_config(pill.group(1)).get("dependencies", [])) if pill else automations)
            where = f"pills/{pill.group(1)}'s Config.json or dependencies.json \"bar\"" if pill else 'dependencies.json "bar"'
            for n, line in code_lines(path):
                if ASKS_FIRST.search(line):
                    continue
                for prog, pkg in PROGRAMS.items():
                    if pkg not in listed and re.search(r"(?<![\w.-])" + re.escape(prog) + r"(?![\w-])", line):
                        bad.append(f"{rel}:{n}: runs {prog}: put {pkg} in {where}")
    for b in bad:
        print("FAIL", b)
    print("the programs run are listed: " + ("ok" if not bad else f"{len(bad)} not"))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
