#!/usr/bin/env python3
"""What ostrobar needs that isn't installed, and reading its config (the defaults with yours over
them). The bar's code imports it; you run it as commands/check.py:

    commands/check.py          the pills in config.json's "bar" (and "monitors", "modes"), the themeApps that are
                            on (a browser or Thunderbird only when it's there: themeAppsIfThere),
                            what the automations use, the theme's fonts
    commands/check.py --all    every pill in pills/, whether it's on the bar or not

Packages come from each pill's pills/<name>/<Name>Config.json "dependencies" and from
dependencies.json (the bar, themeApps, automations); they're Arch package names, checked with
`pacman -T` (a package that provides another counts). Fonts are checked by family with fc-list.
Prints what's missing and how to install it; exit 1 if anything is.
"""
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parents[2]         # the bar's folder
sys.path.insert(0, str(Path(__file__).resolve().parent))
import ostrobar  # noqa: E402  (its JSON reader: loads)

# The config comes in two files (docs/reference/config.md): the bar's defaults, shipped and
# never written, and yours over them, with only what you change. Yours is ~/.config/ostrobar/config.json,
# or config.json in the bar's folder when you put one there (and there's none in ~/.config).
DEFAULT_CONFIG = HERE / "config.default.json"
XDG_CONFIG = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "ostrobar" / "config.json"
LAYOUTS = ("bar", "monitors")                       # replaced as a whole, never merged


def user_config_path():
    """Your config file: the one in ~/.config, else one in the bar's folder, else (not there yet)
    the one in ~/.config."""
    if XDG_CONFIG.exists() or not (HERE / "config.json").exists():
        return XDG_CONFIG
    return HERE / "config.json"


def merge(defaults, own):
    """Yours over the defaults: a value you set replaces the default's; an object ("look",
    "themeApps", "wallpaper", …) is merged key by key, except the bar's rows ("bar", "monitors")."""
    out = dict(defaults)
    for k, v in own.items():
        d = out.get(k)
        out[k] = {**d, **v} if isinstance(d, dict) and isinstance(v, dict) and k not in LAYOUTS else v
    return out


def load_config():
    """The config the bar uses: the defaults with yours over them."""
    own = user_config_path()
    return merge(parse(DEFAULT_CONFIG), parse(own) if own.exists() else {})


def parse(path):
    """JSON with // comments (the bar's files)."""
    return loads(path.read_text())


loads = ostrobar.loads                  # the bar's JSON: // comments, trailing commas (elements/scripts)


def secret_service():
    """a Secret Service (a keyring: GNOME Keyring, KeePassXC …) running or startable, and secret-tool
    to use it (the setups keep passwords there)"""
    if not shutil.which("busctl") or not shutil.which("secret-tool"):
        return False
    for method in ("ListNames", "ListActivatableNames"):
        r = subprocess.run(["busctl", "--user", "call", "org.freedesktop.DBus", "/org/freedesktop/DBus",
                            "org.freedesktop.DBus", method], capture_output=True, text=True)
        if '"org.freedesktop.secrets"' in r.stdout:
            return True
    return False

def pill_config(name):
    """A pill's <Name>Config.json (the folder name with a capital first letter)."""
    files = list((HERE / "pills" / name).glob("*Config.json"))
    return parse(files[0]) if files else {}


def names_in(node, pills):
    """Every pill named anywhere in a bar layout: strings, and keys with a pill's settings. A key
    whose value is a list is a box's name ({ "clock": ["calendar", "clock"] }), not a pill."""
    found = set()
    if isinstance(node, str):
        if node in pills:
            found.add(node)
    elif isinstance(node, list):
        for x in node:
            found |= names_in(x, pills)
    elif isinstance(node, dict):
        for k, v in node.items():
            if isinstance(v, list):
                found |= names_in(v, pills)
            elif k in pills:
                found.add(k)
            else:
                found |= names_in(v, pills)     # "bar"'s rows, "monitors"
    return found


def pill_names():
    """Every pill in pills/ (not the templates)."""
    return sorted(p.name for p in (HERE / "pills").iterdir()
                  if p.is_dir() and not p.name.startswith("_") and p.name not in ("example", "pythonExample"))


def catalog():
    """pills/catalog.json (devtools/catalog.py): every pill the bar has, there or not (an install holds
    only the ones its config uses)."""
    try:
        return parse(HERE / "pills" / "catalog.json")
    except (OSError, ValueError):
        return {}


def known_pills():
    """Every pill there is: the folders here and the catalog's (not the templates)."""
    cat = catalog()
    return sorted(set(pill_names()) | {n for n, e in cat.items() if not e.get("template")})


def used_pills(config, everything=False):
    """The pills the bar uses: on the bar ("bar", "monitors" and the modes' bars) or kept for their
    services ("services"), downloaded or not (a slim install holds only some: the catalog knows the
    rest), or every pill there is (everything: the folders here)."""
    pills = set(pill_names()) if everything else set(known_pills())
    return sorted(pills if everything else names_in(layouts(config) + [service_entries(config)], pills))


def layouts(config):
    """Every bar layout in a config: "bar", "monitors" and the modes' bars."""
    modes = config.get("modes")
    mode_bars = [m.get("bar") for m in modes.values() if isinstance(m, dict)] if isinstance(modes, dict) else []
    return [config.get("bar"), config.get("monitors"), mode_bars]


def service_entries(config):
    """config.json "services": the pills kept for their services without them on the bar."""
    s = config.get("services")
    return s if isinstance(s, list) else []


def services_for(config, names):
    """config.json "services" holding these pills: the entries there kept as they were (with their
    settings), the new ones by name, the rest out (a pill put on the bar leaves it: it gives them there)."""
    def name(e):
        return e if isinstance(e, str) else next(iter(e), "") if isinstance(e, dict) else ""
    kept = [e for e in service_entries(config) if name(e) in names]
    return kept + [p for p in names if p not in {name(e) for e in kept}]


def service_pills(config):
    """The names in "services" (only those, not the ones on the bar)."""
    return sorted(names_in(service_entries(config), set(known_pills())))


def service_of(name):
    """What a pill gives kept without it on the bar ({ backends, gives }), or {}: its <Name>Config.json
    "service", or the catalog's (not downloaded)."""
    return pill_config(name).get("service") or catalog().get(name, {}).get("service") or {}


def extras_of(name):
    """What a pill gives others, opt-in ({ "weather.now": "what you get, in a sentence" }), or {}: its
    <Name>Config.json "extras", or the catalog's (not downloaded)."""
    return pill_config(name).get("extras") or catalog().get(name, {}).get("extras") or {}


def needed(config, used, own=None):
    """package → who needs it: the bar, the pills, the themeApps that are on, the theme's fonts,
    the automations, the language (its "packages"). A themeApp counts only when your own config (own: its text's dict; None reads your file)
    turns it on: the defaults' true means "when it's there", it installs nothing."""
    deps = parse(HERE / "dependencies.json")
    if own is None:
        path = user_config_path()
        own = parse(path) if path.exists() else {}
    need = {}
    def want(pkgs, who):
        for p in pkgs:
            need.setdefault(p, []).append(who)

    want(deps.get("bar", []), "the bar")
    for name in used:
        want(pill_config(name).get("dependencies", []), f"pill {name}")
    apps = own.get("themeApps", {})
    if_there = set(deps.get("themeAppsIfThere", []))
    for app, pkgs in deps.get("themeApps", {}).items():
        on = app in apps if isinstance(apps, list) else apps.get(app) is True
        if on and app not in if_there:
            want(pkgs, f"themeApps {app}")
    fonts = deps.get("fonts", {})
    families = {}                       # package → the theme's families in it (Hurmit Nerd Font and … Mono: one)
    for family in sorted(fonts_of(config)):
        for p in fonts.get(family, []):
            families.setdefault(p, []).append(family)
    for p, fams in families.items():
        want([p], f"the theme's font{'s' if len(fams) > 1 else ''} ({', '.join(fams)})")
    # the language's own needs (languages/<code>.json "packages": a font with its script)
    code = os.environ.get("OSTROBAR_LANG") or config.get("language") or os.environ.get("LANG", "").split("_")[0].split(".")[0]
    lang_file = HERE / "languages" / f"{code}.json"
    if re.fullmatch(r"[A-Za-z][A-Za-z_-]*", code or "") and lang_file.exists():
        want(parse(lang_file).get("packages", []), f"language {code}")
    automations = config.get("automations", [])
    for key, pkgs in deps.get("automations", {}).items():
        if any(isinstance(a, dict) and key in a for a in automations):
            want(pkgs, f"automations {key}")
    return need


def missing_packages(need):
    """The ones of need that aren't installed (pacman -T); None without pacman."""
    if not shutil.which("pacman"):
        return None
    out = subprocess.run(["pacman", "-T", *need], capture_output=True, text=True).stdout.split()
    return {p: need[p] for p in out}


# The packages the installer put there, and for whom: {package: [who, …]} ("pill weather", "the bar").
# Only these may be offered for removal when the pills that wanted them go (elements/scripts/pillset.py
# --tidy); a package you had before is never in it.
PACKAGE_LOG = Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state") / "ostrobar" / "packages.json"


def installed_by_us():
    try:
        return json.loads(PACKAGE_LOG.read_text())
    except (OSError, ValueError):
        return {}


def installed_by_us_pills():
    """The pills the log names."""
    return sorted({w[5:] for who in installed_by_us().values() for w in who if w.startswith("pill ")})


def log_installed(missing):
    """After an install: the ones of missing (package → who) that are there now go into the log."""
    if not missing or not shutil.which("pacman"):
        return
    still = set(subprocess.run(["pacman", "-T", *missing], capture_output=True, text=True).stdout.split())
    log = installed_by_us()
    for p, who in missing.items():
        if p not in still:
            log[p] = sorted(set(log.get(p, [])) | set(who))
    PACKAGE_LOG.parent.mkdir(parents=True, exist_ok=True)
    PACKAGE_LOG.write_text(json.dumps(log, indent=1, ensure_ascii=False))


def repo_and_aur(pkgs):
    """Split package names into the ones in the repos and the rest (the AUR)."""
    repo, aur = [], []
    for p in sorted(pkgs):
        (repo if subprocess.run(["pacman", "-Si", p], capture_output=True).returncode == 0 else aur).append(p)
    return repo, aur


def fonts_of(config):
    """The theme's fonts (themes/base.json and the current theme's "font" / "desktop")."""
    fonts = set()
    theme_name = config.get("theme", "everforest/dark")
    for f in (HERE / "themes/base.json", HERE / "themes" / f"{theme_name}.json"):
        if f.exists():
            t = parse(f)
            fonts.add((t.get("font") or {}).get("family"))
            d = (t.get("desktop") or {}).get("font") or {}
            fonts |= {d.get("family"), d.get("monospace")}
    fonts.discard(None)
    return fonts


def missing_fonts(fonts):
    installed = subprocess.run(["fc-list", ":", "family"], capture_output=True, text=True).stdout if shutil.which("fc-list") else ""
    families = {x.strip() for line in installed.splitlines() for x in line.split(",")}
    return sorted(f for f in fonts if families and f not in families)


def main():
    config = load_config()
    everything = "--all" in sys.argv
    used = used_pills(config, everything)
    need = needed(config, used)
    missing = missing_packages(need)
    if missing is None:
        print("No pacman here: the package names are Arch's; check these by hand:", ", ".join(sorted(need)))
        missing = {}
    fonts = fonts_of(config)
    lacking_fonts = missing_fonts(fonts)

    print(f"Checked {len(need)} packages for the bar, {len(used)} pills ({'all' if everything else 'on the bar'}), "
          f"the themeApps that are on and the automations; {len(fonts)} fonts.")
    if not missing and not lacking_fonts:
        print("Nothing missing.")
        return 0
    if missing:
        print("\nMissing packages:")
        for p, who in sorted(missing.items()):
            print(f"  {p:24} for {', '.join(who)}")
        repo, aur = repo_and_aur(missing)
        if repo:
            print(f"\n  sudo pacman -S {' '.join(repo)}")
        if aur:
            print(f"  from the AUR (e.g. yay -S): {' '.join(aur)}")
    if lacking_fonts:
        print("\nMissing fonts (by family, fc-list):")
        for f in lacking_fonts:
            print(f"  {f}")
    return 1


if __name__ == "__main__":
    sys.exit(main())
