#!/usr/bin/env python3
"""ostrobar's install helper: run it in a terminal from the ostrobar folder. ./install.sh runs it
after checking the base (Arch, the window manager, Quickshell, Python, an AUR helper).

    python3 commands/install.py              choose, then it asks before every change
    python3 commands/install.py --dry-run    the same questions, but nothing is changed: it shows what
                                          it would write and run
    python3 commands/install.py --apps [APP …]  only the apps that follow the theme: the ones named
                                          (e.g. qutebrowser, installed later), or a choice of them all
    python3 commands/install.py --access     only the accessibility aids (⚙ All settings → Accessibility)
    python3 commands/install.py --pills-add PILL … [--row left|center|right]
                                          a pill onto the bar: fetched if this install doesn't hold it,
                                          its packages, its set-up (⚙ All settings → Pills → Add)
    python3 commands/install.py --services-add PILL …   a pill's services kept without it on the bar
                                          (config.json "services"): fetched, its packages, its set-up;
                                          --services-off PILL … stops keeping them

Step by step:
  0. accessibility aids (asked first, default no): what you need, then the bar's settings for it
     (step 3), its packages (step 4) and the rest (step 7: Hyprland's config, the GNOME settings)
  1. the pills you want on the bar (the ones on it now are chosen); then the services of pills not on
     it that you keep anyway (config.json "services": the alarms an event is sent to, the weather
     for the automations …), explained there
  2. the apps that follow the bar's theme, the theme, the language, cards on hover, the vim keys (h / j / k / l)
  3. your config (~/.config/ostrobar/config.json): what changes, then written (a copy of the old
     one goes to ~/.local/state/ostrobar/); your other settings and comments stay as they are.
     It holds only what you choose; the rest comes from the bar's config.default.json
  4. the packages the bar, the pills and the apps need (pacman, and yay or paru for the AUR)
  5. the folder linked to ~/.config/quickshell/ostrobar, if it isn't there already
  6. each chosen pill's own setup (e.g. mail: the account and its password), the pill's "setup"
     script in its <Name>Config.json
  7. commands/check.py's check; the apps that follow the theme hooked up to it (a line in kitty.conf,
     hyprland.lua, hyprpaper.conf, cava's config …, each shown and asked; a hyprlock.conf when you
     have none); the Firefox-based browsers and Thunderbird (when they follow the theme): a profile
     there yet, and the autoconfig for the browsers' live colours (installed with sudo, when you say so); another
     notification daemon (only one can run, and the bar is one);
     another bar (waybar …) running, started as a service or from Hyprland's config (commented out
     there when you say so);
     starting the bar at every login (a line at the end of Hyprland's config, when you say so)

Every change to a file of yours (other than your ostrobar config, which keeps copies of its own) is
recorded with a copy from before, in ~/.local/state/ostrobar/installer/<time>/;

    python3 commands/install.py --undo       (or ./install.sh --undo) takes one run's changes back

Before step 1: if your config can't be read, where the mistake is, and the choice of the last
version that worked, the defaults, or fixing it by hand.

A pill that's taken off the bar stays in pills/: it costs nothing there and can be put back by
running this again.
"""
import argparse
import datetime as dt
import json
import os
import re
import shutil
import subprocess
import sys
import unicodedata
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "elements" / "scripts"))   # the shared code
import needs  # noqa: E402
import configtext
import keys  # noqa: E402  (your keys file: elements/scripts/keys.py)
from needs import HERE, parse, pill_config, pill_names, names_in
from configtext import STATE, inline, set_key
from language import current as current_language, pill_config_text, reply, texts, tr, use as use_language

TARGET = Path.home() / ".config/quickshell/ostrobar"
TTY = sys.stdout.isatty()

# Where a pill goes when it's put on the bar and isn't there yet: the default bar, config.default.json's
# own (a copy here drifted from it)
DEFAULT_BAR = {r: v for r, v in needs.loads(needs.DEFAULT_CONFIG.read_text())["bar"].items()
               if r in ("left", "center", "right")}


# ───────────────────────── asking ─────────────────────────
def bold(s):
    return f"\033[1m{s}\033[0m" if TTY else s


def dim(s):
    return f"\033[2m{s}\033[0m" if TTY else s


def heading(n, text):
    print(f"\n{bold(f'{n}. {text}')}")


def answer(prompt):
    try:
        return input(prompt).strip()
    except EOFError:            # no more input (piped): the default
        print()
        return ""


def ask(question, default=True):
    hint = tr("bar.hint_yes") if default else tr("bar.hint_no")
    while True:
        a = answer(f"{question} {hint} ").lower()
        if not a:
            return default
        if reply(a) is not None:
            return reply(a)


def choose_many(items, chosen, keys=True, question=None, short=None):
    """items: [(key, label, note)]; chosen: the keys on now. Numbers switch one on or off. keys=False:
    the key isn't shown (it's only the code's name), the label is. question: said again on the prompt
    line, with what's chosen (short: key → its short name), since a screen reader reads that line
    when the terminal gets the focus, and "[x]" / "[ ]" are easy to miss by ear."""
    chosen = set(chosen)
    while True:
        width = max(len(k) for k, _, _ in items)
        for i, (key, label, note) in enumerate(items, 1):
            mark = "[x]" if key in chosen else "[ ]"
            if keys:
                print(f"  {i:2}  {mark} {key:{width}}  {dim(label)}{('  ' + note) if note else ''}")
            else:
                print(f"  {i:2}  {mark} {label}{('  ' + dim(note)) if note else ''}")
        lead = ""
        if question:
            names = [(short or {}).get(k, k) for k, _, _ in items if k in chosen]
            lead = question + " " + (tr("bar.chosen", names=", ".join(names)) if names else tr("bar.none_chosen")) + " "
        a = answer(lead + tr("bar.numbers_to_switch_on_or_off")).lower()
        if not a:
            return [k for k, _, _ in items if k in chosen]
        if a == "a":
            chosen = {k for k, _, _ in items}
        elif a == "n":
            chosen = set()
        else:
            for part in a.replace(",", " ").split():
                if part.isdigit() and 1 <= int(part) <= len(items):
                    k = items[int(part) - 1][0]
                    chosen ^= {k}
                else:
                    print("  " + tr("bar.not_a_number_in_the_list", part=part))
        print()


def choose_one(items, current, question=None):
    """items: [(key, label)]; Enter keeps current. question: said again on the prompt line (a screen
    reader reads that line)."""
    for i, (key, label) in enumerate(items, 1):
        mark = "→" if key == current else " "
        print(f"  {i:2} {mark} {key}{('  ' + dim(label)) if label else ''}")
    while True:
        a = answer((question + " " if question else "") + tr("bar.a_number_enter_keep", current=current))
        if not a:
            return current
        if a.isdigit() and 1 <= int(a) <= len(items):
            return items[int(a) - 1][0]


# ───────────────────────── config.json as text ─────────────────────────
def rows_text(rows, indent=4):
    pad = " " * indent
    parts = []
    for name, items in rows.items():
        if isinstance(items, list):
            body = ",\n".join(f"{pad}        {inline(x)}" for x in items)
            parts.append(f'{pad}    {json.dumps(name)}: [\n{body}\n{pad}    ]' if items else f'{pad}    {json.dumps(name)}: []')
        else:
            parts.append(f"{pad}    {json.dumps(name)}: {inline(items)}")
    return "{\n" + ",\n".join(parts) + f"\n{pad}}}"


def apps_text(apps):
    keys = list(apps)
    lines = [", ".join(f"{json.dumps(k)}: {json.dumps(apps[k])}" for k in keys[i:i + 5]) for i in range(0, len(keys), 5)]
    return "{\n        " + ",\n        ".join(lines) + "\n    }"


# ───────────────────────── the bar's layout ─────────────────────────
PILLS = set(needs.known_pills())       # every pill there is, downloaded or not


def keep_only(item, keep):
    """A row item with only the pills in keep; None if nothing is left."""
    if isinstance(item, str):
        return item if item in keep or item not in PILLS else None
    if isinstance(item, dict):
        out, content = {}, False
        for k, v in item.items():
            if isinstance(v, list):                         # a box
                inner = [y for y in (keep_only(x, keep) for x in v) if y is not None]
                if inner:
                    out[k], content = inner, True
            elif k in PILLS:                                # a pill with settings
                if k in keep:
                    out[k], content = v, True
            else:                                           # a box's option ("grow")
                out[k] = v
        return out if content else None
    return item


def layout_for(bar, chosen):
    """The bar's rows with only the chosen pills; the chosen ones not on it go where the default
    bar has them."""
    chosen = set(chosen)
    rows = {r: [y for y in (keep_only(x, chosen) for x in (bar or {}).get(r, [])) if y is not None]
            for r in ("left", "center", "right")}
    for r, items in (bar or {}).items():
        if r not in rows:
            rows[r] = items
    for row, defaults in DEFAULT_BAR.items():
        for n, d in enumerate(defaults):
            placed = names_in(rows, PILLS)
            new = keep_only(d, chosen - placed)
            if new is None:
                continue
            box = next((k for k, v in new.items() if isinstance(v, list)), None) if isinstance(new, dict) else None
            same = next((x for x in rows[row] if box and isinstance(x, dict) and isinstance(x.get(box), list)), None)
            if same is not None:                            # the box is there: the pills join it
                for item in new[box]:
                    order = next(x for x in d[box] if names_in(x, PILLS) == names_in(item, PILLS))
                    after = set().union(*(names_in(x, PILLS) for x in d[box][d[box].index(order) + 1:]))
                    at = next((i for i, x in enumerate(same[box]) if names_in(x, PILLS) & after), len(same[box]))
                    same[box].insert(at, item)
                continue
            # before the first item that comes after it in the default bar
            later = set().union(*(names_in(x, PILLS) for x in defaults[n + 1:])) if n + 1 < len(defaults) else set()
            at = next((i for i, x in enumerate(rows[row]) if names_in(x, PILLS) & later), len(rows[row]))
            rows[row].insert(at, new)
    # a pill of your own (not in the default bar): in the right row, before ⚙ and ⏻
    for name in sorted(chosen - names_in(rows, PILLS)):
        right = rows.setdefault("right", [])
        at = next((i for i, x in enumerate(right) if names_in(x, PILLS) & {"settings", "power"}), len(right))
        right.insert(at, name)
    return rows


# ───────────────────────── the steps ─────────────────────────
def describe(name, translate=True):
    """The first line of the pill's <Name>Config.json comment: 'MailPill: unread count; …', in the
    bar's language (translate=False: the English, for devtools/language-check.py)."""
    files = list((HERE / "pills" / name).glob("*Config.json"))
    if files:
        lines = files[0].read_text().splitlines()
        comment = " ".join(l.strip().lstrip("/ ") for l in lines[:next((i for i, l in enumerate(lines)
                                                                       if not l.strip().startswith("//")), len(lines))])
        text = comment.split(": ", 1)[-1] + " "
        text = text[:text.index(". ") + 1] if ". " in text else text.strip()
    else:                               # not downloaded (a slim install): the catalog has its line
        text = needs.catalog().get(name, {}).get("about", "")
    if not translate:
        return text
    text = pill_config_text(name, "about", text)     # in the bar's language (the pill's languages/)
    return fit(text, 78)


def columns(text):
    """how wide text is in a terminal: Japanese, Chinese, Korean characters take two columns"""
    return sum(2 if unicodedata.east_asian_width(c) in "WF" else 1 for c in text)


def fit(text, width):
    """text cut to width columns, at a word where there are spaces, with " …" """
    if columns(text) <= width:
        return text
    out = ""
    for c in text:
        if columns(out + c) > width - 2:
            break
        out += c
    cut = out.rsplit(" ", 1)[0] if " " in out and len(out.rsplit(" ", 1)[0]) > len(out) // 2 else out
    return cut.rstrip() + " …"


def run(cmd, dry):
    print(f"  $ {' '.join(cmd)}")
    if dry:
        return True
    return subprocess.run(cmd).returncode == 0


def step_pills(config):
    heading(1, tr("bar.the_pills_on_the_bar"))
    if configtext.config_path().exists():
        print(tr("bar.chosen_the_ones_on_your_bar") + "\n")
    else:
        print(tr("bar.chosen_the_default_bar_taken_off") + "\n")
    on = needs.used_pills(config)
    # a pill the bar places by itself ("byTheBar": the load check's ⚠) isn't a choice
    cat = needs.catalog()
    return choose_many([(p, describe(p), "") for p in needs.known_pills()
                        if not (pill_config(p) or cat.get(p, {})).get("byTheBar")], on)


def step_services(config, chosen):
    """Pills not on the bar that can still work for it: kept for their services (config.json
    "services"). → the names chosen."""
    offer = [p for p in needs.known_pills() if p not in chosen and needs.service_of(p).get("gives")]
    if not offer:
        return []
    print("\n" + bold(tr("bar.background_services_only")))
    print(tr("bar.a_pill_is_also_what_it") + "\n")  # noqa: E501
    on = [p for p in needs.service_pills(config) if p in offer]
    return choose_many([(p, pill_config_text(p, "gives", needs.service_of(p)["gives"]), "") for p in offer], on,
                       question=tr("bar.which_pills_do_you_add_as"))


services_entries = needs.services_for


def step_extras(config, pills):
    """What the pills give each other, the automations and you (config.json "extras"): opt-in, each its own
    switch. Chosen at first: what's on now; a config without "extras" yet (a new one, or from before
    they were opt-in): all of them. → { name: True / False } for the extras offered."""
    offer = [(name, said, p) for p in pills for name, said in needs.extras_of(p).items()]
    if not offer:
        return {}
    print("\n" + bold(tr("bar.extras")))
    print(tr("bar.pills_can_also_work_together_the") + "\n")  # noqa: E501
    now = configtext.loads(configtext.read()).get("extras")      # yours (the merged config always has one)
    on = [n for n, _, _ in offer] if not isinstance(now, dict) else [n for n, _, _ in offer if now.get(n) is True]
    # (said again on the prompt line by their numbers in the list: their names are only the code's)
    chosen = choose_many([(n, pill_config_text(p, "extra." + n, said), "(" + p + ")") for n, said, p in offer], on, keys=False,
                         question=tr("bar.which_extras_do_you_turn_on"),
                         short={n: str(i) for i, (n, _, _) in enumerate(offer, 1)})
    return {n: n in chosen for n, _, _ in offer}


def extras_text(config, extras):
    """config.json's "extras" with these set (only the ones on are written; the rest stay as they are)."""
    now = dict(config.get("extras") or {}) if isinstance(config.get("extras"), dict) else {}
    for n, on in extras.items():
        if on:
            now[n] = True
        else:
            now.pop(n, None)
    return inline(now)


# ───────────────────────── a slim install: only the pills it uses ─────────────────────────
# A clone made by install.sh holds only the core and the pills its config uses (a sparse checkout,
# fetched as needed: git clone --filter=blob:none). Without the docs and the developer's files unless
# asked for (--docs, --dev). A full clone (git clone, a developer's) is left whole.
CORE_DIRS = ["commands", "elements", "languages", "LICENSES", "pillset", "themes", "theming",
             "pills/configCheck", "pills/settings"]
EXTRAS = {"docs": ["docs"], "dev": ["docs", "tests", "devtools"]}


def git(*args, check=False):
    return subprocess.run(["git", "-C", str(HERE), *args], capture_output=True, text=True, check=check)


def sparse_set():
    """The folders this slim install holds (git sparse-checkout list), or None for a full one."""
    if not sparse():
        return None
    return [d.rstrip("/") for d in git("sparse-checkout", "list").stdout.split()]


def fetch_pills(names, dry):
    """A slim install: these pills' folders fetched (needs the network). → the ones that couldn't be."""
    absent = [n for n in names if not (HERE / "pills" / n).is_dir()]
    if not absent or not sparse():
        return []
    print(tr("bar.downloading", pills=", ".join(absent)))
    if run(["git", "-C", str(HERE), "sparse-checkout", "add", *[f"pills/{n}" for n in absent]], dry):
        if not dry:
            subprocess.run(["python3", "-I", str(HERE / "elements/scripts/pillset.py")], capture_output=True)
        return []
    print(bold(tr("bar.couldn_t_download_it_is_the")))
    return absent


def slim_folders(config, extras=()):
    """The folders a slim install of this config holds: the core, the pills its layouts use and the
    ones kept for their services ("services"), extras."""
    used = needs.used_pills(config)
    out = CORE_DIRS + [f"pills/{n}" for n in sorted(used) if f"pills/{n}" not in CORE_DIRS]
    for e in extras:
        out += [d for d in EXTRAS[e] if d not in out]
    return out


def make_slim(dry, docs=False, dev=False):
    """--slim: this full clone becomes a slim one (git takes the other folders away; --full brings them back)."""
    if sparse():
        print(tr("bar.this_install_is_slim_already"))
        return 0
    if git("status", "--porcelain", "--untracked-files=no").stdout.strip():
        print(bold(tr("bar.files_here_have_changes_of_your")))
        return 1
    folders = slim_folders(configtext.merged(configtext.read()), [e for e, on in (("docs", docs), ("dev", dev)) if on])
    print(tr("bar.kept_the_core_and_the_pills", pills=", ".join(f[6:] for f in folders if f.startswith("pills/"))))
    if not (dry or ask(tr("bar.take_every_other_pill_s_folder"))):
        return 0
    if run(["git", "-C", str(HERE), "sparse-checkout", "set", "--cone", *folders], dry):
        print(tr("bar.slim_all_of_it_again", full="./install.sh --full"))
    return 0


def make_full(dry):
    """--full: every folder again (git sparse-checkout disable)."""
    if not sparse():
        print(tr("bar.this_install_holds_everything_already"))
        return 0
    if run(["git", "-C", str(HERE), "sparse-checkout", "disable"], dry) and not dry:
        subprocess.run(["python3", "-I", str(HERE / "elements/scripts/pillset.py")], capture_output=True)
    return 0


def extras(add, remove, dry):
    """--docs / --dev (and --no-docs / --no-dev): those folders into a slim install, or out again."""
    have = sparse_set()
    if have is None:
        print(tr("bar.this_install_holds_everything_already"))
        return 0
    want = list(have)
    for e in add:
        want += [d for d in EXTRAS[e] if d not in want]
    for e in remove:
        keep = {d for k in add for d in EXTRAS[k]}
        want = [d for d in want if d not in EXTRAS[e] or d in keep]
    if want == have:
        print(tr("bar.nothing_to_change"))
        return 0
    run(["git", "-C", str(HERE), "sparse-checkout", "set", "--cone", *want], dry)
    return 0


# terminals: one of these is enough (else kitty is chosen for you)
TERMINALS = ("kitty", "foot", "alacritty", "wezterm", "ghostty", "konsole", "gnome-terminal", "xterm", "st")


# off in the bar's defaults (config.default.json) but ticked here unless your own config turns them off
TICKED_HERE = ("cursor",)


def choose_apps(config, own):
    """Which apps follow the theme: { app: True/False } for every one dependencies.json knows.
    own: the themeApps of your own config (not merged with the defaults)."""
    print(tr("bar.they_take_the_bar_s_colours") + "\n")
    deps = parse(HERE / "dependencies.json").get("themeApps", {})
    apps = config.get("themeApps", {})
    missing = needs.missing_packages({p: [] for ps in deps.values() for p in ps}) or {}
    items, on = [], []
    for app, pkgs in deps.items():
        installed = not any(p in missing for p in pkgs)
        items.append((app, ", ".join(pkgs), "" if installed else tr("bar.not_installed_choosing_it_installs_it")))
        if installed and (apps.get(app, True) is not False or (app in TICKED_HERE and own.get(app) is not False)):
            on.append(app)
    # no terminal at all (a clean system): kitty, the one the bar and Hyprland's example config open
    if "kitty" in deps and "kitty" not in on and not any(shutil.which(x) for x in TERMINALS):
        on.append("kitty")
    chosen = set(choose_many(items, on))
    return {app: app in chosen for app in deps}


def step_look(config, access, chosen, own):
    heading(2, tr("bar.the_apps_that_follow_the_theme"))
    theme_apps = choose_apps(config, own)

    print("\n" + (tr("bar.the_pill_switches_them_later_too", bold=bold(tr("bar.the_theme"))) if "settings" in chosen
                  else bold(tr("bar.the_theme")) + ":"))
    themes = sorted(f"{p.parent.name}/{p.stem}" for p in (HERE / "themes").glob("*/*.json"))
    current = config.get("theme", "everforest/dark")
    if "highContrast" in access["needs"] and not current.startswith("highcontrast/"):
        current = "highcontrast/light" if current.endswith("/light") else "highcontrast/dark"
    theme = choose_one([(t, "") for t in themes], current)

    print(f"\n{bold(tr('bar.the_language'))}:")
    langs = sorted(p.stem for p in (HERE / "languages").glob("*.json"))
    lang = choose_one([(l, "") for l in langs], configtext.loads(configtext.read()).get("language") or current_language())
    use_language(lang)                      # the rest of the way in it (and the pills' setups)

    print(f"\n{bold(tr('bar.the_cards'))}: " + tr("bar.a_pill_s_card_opens_on"))
    hover = ask(tr("bar.open_the_cards_on_hover_as"), default=config.get("hoverPeek") is not False)

    print(f"\n{bold(tr('bar.the_keyboard_on_the_bar'))}: " + tr("bar.super_b_then_the_arrows_enter"))
    vim = ask(tr("bar.h_j_k_l_as_the"), default=config.get("keyboardVim") is True)
    return theme_apps, theme, lang, vim, hover


def own_folder(dry):
    """Your settings in a folder of their own, ~/.config/ostrobar (config.json; your own themes/ and pills/
    there too), apart from the bar's: your dotfiles can keep it (GNU stow, a git repository) and back it
    up. Made at once when there's none (an empty config: the bar's defaults); a config.json still in the
    bar's folder (from before) is offered to move there."""
    own, old = needs.XDG_CONFIG, HERE / "config.json"
    if not own.exists() and old.exists():
        print(tr("bar.your_config_is_still_in_the", home_path=home_path(old)))
        if ask(tr("bar.move_it_to_a_folder_of", home_path=home_path(own))):
            if not dry:
                own.parent.mkdir(parents=True, exist_ok=True)
                shutil.move(str(old), str(own))
    if not own.exists():
        if not dry:
            own.parent.mkdir(parents=True, exist_ok=True)
            own.write_text(configtext.NEW_FILE)
        print(tr("bar.your_settings_have_a_folder_of", home_path=home_path(own.parent)))
    print(tr("bar.to_back_them_up_keep_in", home_path=home_path(own.parent)))


def step_config(text, config, chosen, theme_apps, theme, lang, vim, hover, access, dry, services=(), extras=None):
    heading(3, tr("bar.your_config", config_path=configtext.config_path()))
    new = text
    if extras is not None:
        want = extras_text(config, extras)
        if want != inline(config.get("extras")) or "extras" not in configtext.loads(text):
            new = set_key(new, "extras", want)
    bar = layout_for(config.get("bar"), chosen)
    if bar != config.get("bar"):
        new = set_key(new, "bar", rows_text(bar))
    entries = services_entries(config, services)
    if entries != needs.service_entries(config):
        new = set_key(new, "services", "[" + ", ".join(inline(e) for e in entries) + "]" if entries else "[]")
    if config.get("monitors"):
        # a monitor's own rows only lose pills: nothing new is put on them
        mons = {m: ({r: [y for y in (keep_only(x, set(chosen)) for x in items) if y is not None]
                     for r, items in rows.items()} if isinstance(rows, dict) else rows)
                for m, rows in config["monitors"].items()}
        if mons != config["monitors"]:
            new = set_key(new, "monitors", "{\n" + ",\n".join(
                f"        {json.dumps(m)}: {rows_text(r, 8) if isinstance(r, dict) else inline(r)}" for m, r in mons.items()) + "\n    }")
    new = with_theme_apps(new, theme_apps)
    if theme != config.get("theme"):
        new = set_key(new, "theme", json.dumps(theme))
    if hover != (config.get("hoverPeek") is not False):
        new = set_key(new, "hoverPeek", "true" if hover else "false")
    if vim != (config.get("keyboardVim") is True):
        new = set_key(new, "keyboardVim", "true" if vim else "false")
    if lang != config.get("language"):
        new = set_key(new, "language", json.dumps(lang))
    new = a11y_config(new, config, access["needs"])
    if new == text:
        print(tr("bar.nothing_to_change"))
        return text
    return configtext.write(text, new, dry, lambda q: ask("\n" + q),
                            show=lambda l: print(bold(l) if l[:3] in ("  +", "  -") and l[:5] not in ("  +++", "  ---") else l))


def step_packages(config, chosen, dry, own, access):
    heading(4, tr("bar.packages"))
    need = {**needs.needed(config, chosen, own), **a11y_packages(access)}
    missing = needs.missing_packages(need)
    if missing is None:
        print(tr("bar.no_pacman_here_the_names_are"), ", ".join(sorted(need)))
        return
    if not missing:
        print(tr("bar.all_packages_are_installed", count=len(need)))
        return
    # PipeWire coming: its JACK part with it, so pacman doesn't ask which JACK (jack2 would be the default)
    if "pipewire" in missing and needs.missing_packages({"jack": []}):
        missing["pipewire-jack"] = ["pipewire"]
    install_packages(missing, dry)


def tr_who(who):
    """needs.needed's "who needs it" in the bar's language"""
    if who.startswith("pill "):
        return tr("bar.pill", who=who[5:])
    if who.startswith("themeApps "):
        return tr("bar.themeapps", who=who[10:])
    m = re.match(r"the theme's (fonts?) \((.*)\)$", who)
    if m:
        return tr("bar.the_theme_s_fonts", m=m[2]) if m[1] == "fonts" else tr("bar.the_theme_s_font", m=m[2])
    if who.startswith("automations "):
        return tr("bar.automations_2", who=who[12:])
    if who.startswith("language "):
        return tr("bar.language", who=who[9:])
    if who == "accessibility":
        return tr("bar.accessibility_2")
    return tr("bar.the_bar") if who == "the bar" else who



def install_packages(missing, dry):
    """missing: package → who needs it. Listed, then installed when you say so (pacman, the AUR helper)."""
    for p, who in sorted(missing.items()):
        print(f"  {p:24} {dim(tr('bar.for', who=', '.join(tr_who(w) for w in who)))}")
    repo, aur = needs.repo_and_aur(missing)
    if repo and (dry or ask("\n" + tr("bar.install_the_from_the_repos_with", count=len(repo)))):
        if not run(["sudo", "pacman", "-S", "--needed", *repo], dry):
            print(bold(tr("bar.pacman_installed_nothing_an_error_or")) + " " +
                  tr("bar.the_pills_that_need_these_won"))
    if aur:
        helper = shutil.which("yay") or shutil.which("paru")
        if not helper:
            print("\n" + tr("bar.from_the_aur_with_an_aur", packages=' '.join(aur)))
        elif dry or ask("\n" + tr("bar.install_the_from_the_aur_with", count=len(aur), helper=Path(helper).name)):
            print(dim("  " + tr("bar.asks_a_few_questions_of_its", name=Path(helper).name)))
            print(dim("  " + tr("bar.the_build_recipes_remove_the_build")))
            if not run([Path(helper).name, "-S", "--needed", *aur], dry):
                print(bold(tr("bar.installed_nothing_an_error_or_you", name=Path(helper).name)) + " " +
                      tr("bar.the_pills_that_need_these_won"))
    if not dry:
        needs.log_installed(missing)         # what's there now, and for whom (removed with its pills later, if you like)


def own_config_ok(text, dry):
    """Your config as text, readable; or None when it can't be read and you'd rather fix it by hand.
    Broken: where (a missing comma pointed at the line where it's missing), then the last version
    that worked, the defaults, or stop. Your file is backed up before either is written."""
    try:
        configtext.merged(text)
        return text
    except ValueError as e:
        line, msg = getattr(e, "lineno", 0), getattr(e, "msg", str(e))
    lines = text.splitlines()
    if "',' delimiter" in msg and line > 1:      # JSON notices on the next line: point at the end of the earlier one
        prev = next((n for n in range(line - 1, 0, -1) if lines[n - 1].strip() and not lines[n - 1].strip().startswith("//")), line)
        where = tr("bar.a_comma_missing_at_the_end_2", prev=prev)
    else:
        where = tr("bar.line_2", line=line, msg=msg)
    print(f"\n{bold(tr('bar.your_config_can_t_be_read'))} ({configtext.config_path()}): {where}")
    last = STATE / "config.last-good.json"
    good = None
    if last.exists():
        try:
            good = last.read_text()
            configtext.merged(good)
        except ValueError:
            good = None
    options = ([("restore", tr("bar.go_back_to_the_last_version"))] if good and good != text else []) + [
        ("defaults", tr("bar.start_over_from_the_defaults_an")),
        ("stop", tr("bar.stop_here_and_fix_it_by"))]
    for i, (_, label) in enumerate(options, 1):
        print(f"  {i}  {label}")
    a = answer(tr("bar.which_one_1_enter", count=len(options)))
    choice = options[int(a) - 1][0] if a.isdigit() and 1 <= int(a) <= len(options) else "stop"
    if choice == "stop":
        print(tr("bar.left_as_it_is_the_mistake", where=where))
        return None
    new = good if choice == "restore" else configtext.NEW_FILE
    print(tr("bar.your_file_is_backed_up_before"))
    written = configtext.write(text, new, dry, lambda q: ask("\n" + q))
    return written if written == new else None


COMMAND = Path.home() / ".local/bin/ostrobar"
COMPLETION = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share") / "bash-completion/completions/ostrobar"


def link_command(dry):
    """`ostrobar` from anywhere: ~/.local/bin/ostrobar → commands/ostrobar (the helper, check, restart, ipc)."""
    src = HERE / "commands" / "ostrobar"
    if COMMAND.is_symlink() and COMMAND.resolve() == src.resolve():
        print(tr("bar.the_command_is_there", ostrobar="ostrobar"))
    elif COMMAND.exists() or COMMAND.is_symlink():
        print(tr("bar.is_something_else_the_command_isn", command=COMMAND, ostrobar="ostrobar", src=src))
        return
    elif dry or ask(tr("bar.link_the_command_to_run_it", ostrobar="ostrobar", command=COMMAND)):
        print(f"  $ ln -s {src} {COMMAND}")
        if not dry:
            COMMAND.parent.mkdir(parents=True, exist_ok=True)
            COMMAND.symlink_to(src)
            _record({"kind": "linked", "what": "ostrobar", "file": str(COMMAND), "target": str(src)})
    else:
        return
    if str(COMMAND.parent) not in os.environ.get("PATH", "").split(":"):
        print("  " + tr("bar.isn_t_in_your_path_add", parent=COMMAND.parent, ostrobar="ostrobar"))
    # Tab completes its commands in bash (bash-completion loads it by the command's name)
    comp, comp_src = COMPLETION, HERE / "commands" / "ostrobar.bash"
    if not (comp.exists() or comp.is_symlink()):
        print(f"  $ ln -s {comp_src} {comp}")
        if not dry:
            comp.parent.mkdir(parents=True, exist_ok=True)
            comp.symlink_to(comp_src)
            _record({"kind": "linked", "what": "ostrobar", "file": str(comp), "target": str(comp_src)})


def step_link(dry):
    heading(5, tr("bar.the_folder"))
    if TARGET.resolve() == HERE:
        print(tr("bar.is_this_folder", target=TARGET))
        return
    if TARGET.exists() or TARGET.is_symlink():
        print(tr("bar.is_something_else_move_it_away", target=TARGET))
        return
    print(tr("bar.ostrobar_is_meant_to_be_in", target=TARGET))
    print(tr("bar.next_time_this_folder_is_elsewhere"))
    if dry or ask(tr("bar.link_to_this_folder", target=TARGET, here=HERE)):
        print(f"  $ ln -s {HERE} {TARGET}")
        if not dry:
            TARGET.parent.mkdir(parents=True, exist_ok=True)
            TARGET.symlink_to(HERE)


def step_setup(chosen, dry, number=6):
    heading(number, tr("bar.setting_up_the_pills"))
    todo = [(p, pill_config(p)["setup"]) for p in chosen if pill_config(p).get("setup")]
    if not todo:
        print(tr("bar.none_of_the_chosen_pills_needs"))
        return
    env = {**os.environ, "OSTROBAR_DIR": str(HERE)}
    for name, script in todo:
        path = HERE / "pills" / name / script
        cmd = ["python3", "-I", str(path)] if path.suffix == ".py" else [str(path)]
        # set up already? (the script's --status: one line, exit 0) then only when you ask for it again
        # (no input, a time limit: a script without --status mustn't start asking)
        try:
            r = subprocess.run(cmd + ["--status"], capture_output=True, text=True, env=env,
                               stdin=subprocess.DEVNULL, timeout=20)
            done = r.returncode == 0 and r.stdout.strip()
        except subprocess.TimeoutExpired:
            done = ""
        if done:
            print("\n  ✓ " + tr("bar.is_set_up", bold=bold(name), splitlines=done.splitlines()[0]))
        if not ask("  " + tr("bar.set_it_up_again") if done else "\n" + tr("bar.set_up_now", bold=bold(name)), default=not done):
            if not done:
                print("  " + tr("bar.later_install_sh_again_or_by", relative_to=path.relative_to(HERE)))
            continue
        subprocess.run(cmd + (["--dry-run"] if dry else []), env=env)


# the text editors a config can be opened in, the simple ones first: command → its Arch package
EDITORS = [("nano", "nano"), ("micro", "micro"), ("vim", "vim"), ("nvim", "neovim"), ("vi", "vi"), ("hx", "helix"),
           ("emacs", "emacs"), ("kak", "kakoune")]


def edit_by_hand(chosen, dry):
    """Without ⚙ (the settings pill) the config is changed by hand: where it is, how to open it, and an
    editor offered when there's none (nano: simple; vim: powerful, to be learned)."""
    if "settings" in chosen:
        return
    path = home_path(needs.XDG_CONFIG)
    print("\n" + bold(tr("bar.your_settings_by_hand")) + ": " + tr("bar.without_the_bar_has_no_settings", path=path, home_path=home_path(HERE / "config.default.json")))
    have = next((e for e in [os.environ.get("VISUAL", ""), os.environ.get("EDITOR", "")] if e and shutil.which(e.split()[0])), "") \
        or next((cmd for cmd, _pkg in EDITORS if shutil.which(cmd)), "")
    if have:
        print("  " + tr("bar.open_it_with", path=f"{have} {path}"))
        return
    print("  " + tr("bar.there_s_no_text_editor_here"))
    pick = choose_one([("nano", tr("bar.simple_ctrl_o_saves_ctrl_x")),
                       ("vim", tr("bar.powerful_but_it_has_to_be")),
                       ("–", tr("bar.not_now_2"))], "nano", tr("bar.which_editor_to_install"))
    if pick == "–":
        print("  " + tr("bar.later_by_hand", nano="sudo pacman -S nano"))
        return
    if run(["sudo", "pacman", "-S", "--needed", pick], dry) or dry:
        print("  " + tr("bar.open_it_with", path=f"{pick} {path}"))


def step_done(config, chosen, dry, own, access):
    heading(7, tr("bar.the_check_and_starting_the_bar"))
    need = {**needs.needed(config, chosen, own), **a11y_packages(access)}
    missing = needs.missing_packages(need) or {}
    fonts = needs.missing_fonts(needs.fonts_of(config))
    if missing:
        print(tr("bar.still_missing"), ", ".join(sorted(missing)))
    if fonts:
        print(tr("bar.fonts_the_theme_uses_that_aren"), ", ".join(fonts))
    if not missing and not fonts:
        print(tr("bar.nothing_missing"))
    hypr_first_config(dry)
    hypr_basics(config, chosen, dry)
    hook_apps(config, chosen, dry)
    clipboard_history(chosen, dry)
    bar_key(dry)
    input_method(dry)
    accessibility(access, dry)
    mozilla_apps(config, dry)
    other_notifier(config, dry)
    other_bars(dry)
    lock_keys(config, dry)
    capture_plugin(config, dry)
    mac_fn_keys(dry)
    autostart(dry)
    screen = login_screen(config, dry, access)
    at_login = screen or login_start(dry)
    running = subprocess.run(["qs", "list", "--all"], capture_output=True, text=True).stdout if shutil.which("qs") else ""
    if str(TARGET / "shell.qml") in running or str(HERE / "shell.qml") in running:
        print("\n" + tr("bar.the_bar_is_running_it_follows"))
    elif os.environ.get("HYPRLAND_INSTANCE_SIGNATURE") and shutil.which("qs") and ask("\n" + tr("bar.start_the_bar_now")):
        run(["hyprctl", "dispatch", f'hl.dsp.exec_cmd("qs -p {TARGET}")'], dry)
    elif not os.environ.get("HYPRLAND_INSTANCE_SIGNATURE") and shutil.which("Hyprland"):
        # not in Hyprland (a text console, ssh): how to get there; the bar starts with it (autostart above)
        print("\n" + bold(tr("bar.into_hyprland")) + ": " + (
            tr("bar.restart_the_computer_sudo_reboot_the") if screen
            else tr("bar.log_out_exit_and_in_again") if at_login
            else tr("bar.type_on_a_text_console_after", hyprland="start-hyprland")))
    else:
        print("\n" + tr("bar.start_it_with", target=f"qs -p {TARGET}"))
    a11y_keys(access)
    edit_by_hand(chosen, dry)
    print("\n" + tr("bar.next_readme_md_and_pills_name"))


CONFIG = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")
THEME_OUT = STATE / "theme"             # where theming/apply.py writes the apps' theme files


def home_path(path, style="~"):
    """path as written in a config: ~/… ("~"), ${HOME}/… ("$"), or Lua os.getenv("HOME") .. "/…" ("lua")."""
    if not path.is_relative_to(Path.home()):
        return f'"{path}"' if style == "lua" else str(path)
    rel = path.relative_to(Path.home())
    return {"~": f"~/{rel}", "$": f"${{HOME}}/{rel}", "lua": f'os.getenv("HOME") .. "/{rel}"'}[style]


# ── what the installer changes in your own files: each run's changes are recorded (with a copy of
# every file before it), so `./install.sh --undo` can take exactly them back ──
RUNS = STATE / "installer"
_run = {}                                           # this run: its folder, the files backed up


def _dir():
    """This run's folder, made at its first change."""
    if "dir" not in _run:
        d = RUNS / dt.datetime.now().strftime("%Y%m%d-%H%M%S")
        d.mkdir(parents=True, exist_ok=True)
        _run.update(dir=d, saved={})
    return _run["dir"]


def _record(entry):
    log = _dir() / "changes.json"
    entries = json.loads(log.read_text()) if log.exists() else []
    entries.append(entry)
    log.write_text(json.dumps(entries, indent=2, ensure_ascii=False))


def _backup(conf, text):
    """A copy of conf as it was before this run first changed it; its path."""
    _dir()
    if str(conf) not in _run["saved"]:
        b = _run["dir"] / "backups" / f"{len(_run['saved']) + 1}-{conf.name}"
        b.parent.mkdir(parents=True, exist_ok=True)
        b.write_text(text)
        _run["saved"][str(conf)] = str(b)
    return _run["saved"][str(conf)]


def said(what):
    """a change's "what" from the installer's journal, in the bar's language: kept as the language of
    its run had it; an older run kept the English, said again through its key (bar.* in languages/)"""
    for k, v in texts("bar", "en").items():
        if v == what:
            return tr("bar." + k)
    return what


def create_file(conf, text, what):
    conf.parent.mkdir(parents=True, exist_ok=True)
    conf.write_text(text)
    _record({"kind": "created", "what": what, "file": str(conf), "text": text})
    print(f"  {what}: " + tr("bar.made_2", conf=conf))


def append_to(conf, block, what):
    old = conf.read_text()
    added = block if old.endswith("\n") or not old else "\n" + block
    backup = _backup(conf, old)
    with open(conf, "a") as f:                     # appended in place: a watcher on the file keeps it
        f.write(added)
    _record({"kind": "appended", "what": what, "file": str(conf), "text": added, "backup": backup})
    print(f"  {what}: " + tr("bar.added_to", conf=conf))


def replace_lines(conf, old, new, pairs, what):
    """conf's text old → new, where pairs [(line before, line after)] are what changed."""
    backup = _backup(conf, old)
    with open(conf, "w") as f:                      # in place: Hyprland's watcher keeps the file
        f.write(new)
    _record({"kind": "replaced", "what": what, "file": str(conf), "pairs": pairs, "backup": backup})
    print(f"  {what}: " + tr("bar.changed_in", conf=conf))
    settle_hyprland([conf])


def settle_hyprland(files):
    """Hyprland reloads its config by itself when the file changes, and a file written in place is
    empty for a moment: a reload then can read half of it and show an error that stays until the
    next reload. So, once the writing is done, one more reload, of the whole file."""
    if any(Path(f).name.startswith("hyprland.") for f in files) and \
            os.environ.get("HYPRLAND_INSTANCE_SIGNATURE") and shutil.which("hyprctl"):
        subprocess.run(["hyprctl", "reload"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def preview(text, limit=12):
    lines = text.strip("\n").splitlines()
    for line in lines[:limit]:
        print("    " + bold("+ " + line))
    if len(lines) > limit:
        print(dim("    " + tr("bar.more_lines", limit=len(lines) - limit)))


def carry_out(plan, dry):
    """plan: [(what, conf, block, new_text)]: block goes at the end of conf, or conf is made with
    new_text (or block) when it doesn't exist. Asked once for all of them, or one by one."""
    if not plan:
        return []
    print("\n" + tr("bar.these_get_a_line_or_are"))
    for what, conf, block, new_text in plan:
        new = not conf.exists()
        n = len((new_text or block if new else block).strip("\n").splitlines())
        print(f"  {what:28} {home_path(conf)}  {dim(tr('bar.new_file') if new else tr('bar.lines_at_the_end', n=n))}")
    print(dim("  " + tr("bar.each_file_is_copied_first_install")))
    if dry:
        for what, conf, block, new_text in plan:
            print(f"\n  {what}:")
            preview(new_text or block if not conf.exists() else block)
        print(tr("bar.dry_run_not_written"))
        return []
    choice = ""
    while choice not in ("a", "o", "n"):
        choice = (answer(tr("bar.all_of_them_a_one_by")).lower() or "a")[:1]
    done = []
    for what, conf, block, new_text in plan:
        if choice == "n":
            break
        if choice == "o":
            print(f"\n  {what}, {conf}:")
            preview(new_text or block if not conf.exists() else block)
            if not ask("  " + tr("bar.add_it")):
                continue
        if conf.exists():
            append_to(conf, block, what)
        else:
            create_file(conf, new_text or block.lstrip("\n"), what)
        done.append(what)
    if choice == "n" or len(done) < len(plan):
        print("  " + tr("bar.the_ones_left_out_docs_reference"))
    return done


# the apps the bar themes by itself, no line in their config needed: themeApps name → (command, name)
# (the titles go through tr: "GTK apps" is in languages/*.json, the rest are names)
BY_ITSELF = {"gtk": (None, "bar.gtk_apps"),       # (a title: a key, or a name as it is)
             "yazi": ("yazi", "yazi"), "thunderbird": ("thunderbird", "Thunderbird"),
             "firefox": ("firefox", "Firefox"), "zen": ("zen-browser", "Zen"), "librewolf": ("librewolf", "LibreWolf"),
             "floorp": ("floorp", "Floorp"), "waterfox": ("waterfox", "Waterfox"), "chromium": ("chromium", "Chromium"),
             "chrome": ("google-chrome-stable", "Chrome"), "brave": ("brave", "Brave"),
             "edge": ("microsoft-edge-stable", "Edge"), "snaps": ("snaps", "Snaps")}


def theme_app_on(config, app, only=None):
    """themeApps has the app on (one it doesn't name follows), and it's among only (if given)."""
    apps = config.get("themeApps", {})
    on = (app in apps) if isinstance(apps, list) else apps.get(app, True) is not False
    return on and (only is None or app in only)


def hook_apps(config, chosen, dry, only=None):
    """The bar writes each app's theme file (theming/apply.py), but the app has to read it: a line in
    its own config. Only for the apps that are on and installed (and among only, if given); what's
    there already is ticked off, and the ones the bar themes by itself are named."""
    on = lambda app: theme_app_on(config, app, only)
    hypr = hypr_config()
    plan, notes = [], []
    print(f"\n{bold(tr('bar.the_apps_that_follow_the_theme'))}: " + tr("bar.most_read_the_theme_s_file"))
    itself = [tr(title) for app, (cmd, title) in BY_ITSELF.items() if on(app) and (cmd is None or shutil.which(cmd))
              and (app != "gtk" or app_installed("gtk"))]
    if itself:
        print("  ✓ " + tr("bar.nothing_to_add_the_bar_puts", apps=', '.join(itself)))

    def want(what, conf, marker, block, new_text=None):
        if conf.exists() and marker and marker in conf.read_text(errors="replace"):
            print("  ✓ " + tr("bar.has_it_already", what=what, file=home_path(conf)))
        else:
            plan.append((what, conf, block, new_text))

    if on("kitty") and shutil.which("kitty"):
        want("kitty", CONFIG / "kitty/kitty.conf", "ostrobar/theme/kitty.conf",
             f"\n# the bar's theme (ostrobar, themeApps \"kitty\"): its colours over the ones above\n"
             f"include {home_path(THEME_OUT / 'kitty.conf', '$')}\n",
             f"# kitty's own settings go above this line; the bar's theme (ostrobar, themeApps \"kitty\")\n"
             f"# comes last, so its colours win (put a colour of your own below it to keep that one)\n"
             f"include {home_path(THEME_OUT / 'kitty.conf', '$')}\n")

    if hypr is not None and on("hyprland"):
        want(tr("bar.hyprland_s_borders"), hypr, "ostrobar/theme/hyprland.lua",
             f"\n-- the bar's theme (ostrobar, themeApps \"hyprland\"): window borders and groups in its colours\n"
             f"pcall(dofile, {home_path(THEME_OUT / 'hyprland.lua', 'lua')})\n")

    if hypr is not None and on("cursor"):
        want(tr("bar.the_cursor"), hypr, '"ostrobar-cursor"',
             '\n-- the cursor in the bar\'s theme (ostrobar, themeApps "cursor"): after any cursor theme above\n'
             'hl.env("XCURSOR_THEME", "ostrobar-cursor")\nhl.env("HYPRCURSOR_THEME", "ostrobar-cursor")\n')

    if hypr is not None and on("qt") and shutil.which("qt5ct"):
        want(tr("bar.qt_apps"), hypr, "QT_QPA_PLATFORMTHEME",
             ('\n-- Qt apps in the bar\'s theme (ostrobar, themeApps "qt"): Qt 5 loads qt5ct, Qt 6 qt6ct-kde\n'
              'hl.env("QT_QPA_PLATFORMTHEME", "qt5ct")\n'))

    hyprpaper = on("wallpaper") and shutil.which("hyprpaper")
    if hyprpaper:
        wall = home_path(THEME_OUT / "wallpaper")
        want(tr("bar.the_wallpaper_hyprpaper"), CONFIG / "hypr/hyprpaper.conf", "ostrobar/theme/wallpaper",
             f"\n# the bar's wallpaper (ostrobar, themeApps \"wallpaper\"): a link it keeps pointing at the\n"
             f"# theme's picture, on every monitor (take out a wallpaper block of your own)\n"
             f"wallpaper {{\n    monitor =\n    path = {wall}\n    fit_mode =\n}}\n",
             f"# hyprpaper: the bar's wallpaper (ostrobar, themeApps \"wallpaper\"): a link it keeps pointing\n"
             f"# at the theme's picture\nwallpaper {{\n    monitor =\n    path = {wall}\n    fit_mode =\n}}\n\nsplash = false\n")
        if hypr is not None:
            starts = re.compile(r'exec_cmd\(\s*"hyprpaper|^\s*exec(-once)?\s*=\s*hyprpaper', re.M)
            if starts.search(hypr.read_text()):
                print("  ✓ " + tr("bar.hyprpaper_at_login_starts_it_already", name=hypr.name))
            else:
                want(tr("bar.hyprpaper_at_login"), hypr, None,
                     ('\n-- hyprpaper, the wallpaper (added by ostrobar\'s installer)\n'
                      'hl.on("hyprland.start", function ()\n    hl.exec_cmd("hyprpaper")\nend)\n'))

    # the power pill locks with hyprlock: without a hyprlock.conf it's a bare screen
    if shutil.which("hyprlock") and ("power" in chosen or on("hyprlock")):
        conf = CONFIG / "hypr/hyprlock.conf"
        if not conf.exists():
            plan.append((tr("bar.the_lock_screen_hyprlock"), conf, "",
                         (HERE / "theming/apps/hyprlock/hyprlock.conf").read_text()
                         .replace("~/.local/state/ostrobar/theme/hyprlock.conf", home_path(THEME_OUT / "hyprlock.conf"))))
        elif on("hyprlock") and "ostrobar/theme/hyprlock.conf" not in conf.read_text(errors="replace"):
            notes.append(tr("bar.the_lock_screen_your_hyprlock_conf", home_path=home_path(THEME_OUT / 'hyprlock.conf')))
        else:
            print("  ✓ " + tr("bar.the_lock_screen_hyprlock_is_there", home_path=home_path(conf)))

    if on("cava") and shutil.which("cava"):
        conf = CONFIG / "cava/config"
        text = conf.read_text(errors="replace") if conf.exists() else ""
        if re.search(r"^\s*theme\s*=\s*'ostrobar'", text, re.M):
            print("  ✓ " + tr("bar.has_it_already", what="cava", file=home_path(conf)))
        elif re.search(r"^\s*\[color\]", text, re.M) or re.search(r"^\s*theme\s*=", text, re.M):
            notes.append(tr("bar.cava_in_under_color_set_theme", home_path=home_path(conf)))
        else:
            want("cava", conf, None, "\n# the bar's theme (ostrobar, themeApps \"cava\")\n[color]\ntheme = 'ostrobar'\n")

    # fastfetch: the bar links its config in when you have none (theming/apply.py)
    if on("fastfetch") and shutil.which("fastfetch"):
        own = [c for c in (CONFIG / "fastfetch/config.jsonc", CONFIG / "fastfetch/config.json")
               if c.exists() and not c.is_symlink()]
        if own and "ostrobar/theme/fastfetch" not in own[0].read_text(errors="replace"):
            notes.append(tr("bar.fastfetch_is_a_config_of_your", yours=home_path(own[0]), ours=home_path(THEME_OUT / "fastfetch.jsonc")))
        else:
            print("  ✓ " + tr("bar.nothing_to_add_the_bar_puts", apps="fastfetch"))

    if on("mpv") and shutil.which("mpv"):
        want("mpv", CONFIG / "mpv/mpv.conf", "ostrobar/theme/mpv.conf",
             f"\n# the OSD in the bar's theme (ostrobar, themeApps \"mpv\")\ninclude=\"{home_path(THEME_OUT / 'mpv.conf')}\"\n")

    if on("qutebrowser") and shutil.which("qutebrowser"):
        src = home_path(THEME_OUT / "qutebrowser.py")
        block = (f"# the bar's theme (ostrobar, themeApps \"qutebrowser\"): its colours, when the bar has written them\n"
                 f"import os\n_ostrobar = os.path.expanduser(\"{src}\")\n"
                 f"if os.path.exists(_ostrobar):\n    config.source(_ostrobar)\n")
        want("qutebrowser", CONFIG / "qutebrowser/config.py", "ostrobar/theme/qutebrowser.py", "\n" + block,
             "# qutebrowser's config. The settings you change in qutebrowser itself (:set) are kept in\n"
             "# autoconfig.yml, read here first; your own settings go between the two parts.\n"
             "config.load_autoconfig()\n\n" + block)

    if on("swayimg") and shutil.which("swayimg"):
        conf = CONFIG / "swayimg/init.lua"
        line = f"pcall(dofile, {home_path(THEME_OUT / 'swayimg.lua', 'lua')})"
        if conf.exists():
            want("swayimg", conf, "ostrobar/theme/swayimg.lua", f"\n-- the bar's theme (ostrobar, themeApps \"swayimg\")\n{line}\n")
        else:
            notes.append(tr("bar.swayimg_with_an_init_lua_of", home_path=home_path(conf), line=line))

    # these two depend on your shell and your plugins: the line, for you to put in
    def has(files, marker):
        return any(f.exists() and marker in f.read_text(errors="replace") for f in files)
    shells = [Path.home() / f for f in (".bash_profile", ".bashrc", ".profile", ".zshrc", ".zprofile")] + [CONFIG / "fish/config.fish"]
    if on("starship") and shutil.which("starship"):
        if has(shells, "ostrobar/theme/starship.toml"):
            print("  ✓ " + tr("bar.starship_your_shell_s_startup_file"))
        else:
            notes.append(tr("bar.starship_in_your_shell_s_startup", toml=f"export STARSHIP_CONFIG={home_path(THEME_OUT / 'starship.toml')}"))
    if on("nvim") and shutil.which("nvim"):
        if has([CONFIG / "nvim/init.lua"], "ostrobar/theme/nvim.lua"):
            print("  ✓ " + tr("bar.nvim_your_init_lua_has_it"))
        else:
            notes.append(tr("bar.nvim_at_the_end_of_your", lua=f"pcall(dofile, {home_path(THEME_OUT / 'nvim.lua', 'lua')})"))

    done = carry_out(plan, dry)
    for n in notes:
        print(f"\n{n}")
    if tr("bar.qt_apps") in done and "QT_QPA_PLATFORMTHEME" not in os.environ:
        print("\n" + tr("bar.qt_apps_follow_the_theme_after"))
    if hyprpaper and not dry and os.environ.get("HYPRLAND_INSTANCE_SIGNATURE") and \
            subprocess.run(["pgrep", "-x", "hyprpaper"], capture_output=True).returncode != 0 and \
            (CONFIG / "hypr/hyprpaper.conf").exists() and ask("\n" + tr("bar.start_hyprpaper_the_wallpaper_now")):
        run(["hyprctl", "dispatch", 'hl.dsp.exec_cmd("hyprpaper")'], dry)


def clipboard_history(chosen, dry):
    """The launcher's Clipboard tab needs cliphist recording what's copied: its two watchers started at
    login (a line in hyprland.lua, asked), and the history best kept in RAM, not on disk unencrypted for
    good: db-path in the runtime folder (/run/user/<id>, emptied at logout) in cliphist's own config.
    A history already on disk can be moved there (its disk copy deleted, which --undo can't bring back)."""
    if "launcher" not in chosen or not shutil.which("cliphist"):
        return
    hypr = hypr_config()
    print(f"\n{bold(tr('bar.the_clipboard_history'))}: " + tr("bar.the_launcher_s_clipboard_tab_shows"))
    # 1. recording it, from login on
    if hypr is not None:
        if "cliphist store" in hypr.read_text(errors="replace"):
            print("  ✓ " + tr("bar.starts_recording_it_already", name=hypr.name))
        else:
            block = ('\n-- the clipboard history for the bar\'s Clipboard tab (added by ostrobar\'s installer)\n'
                     'hl.on("hyprland.start", function ()\n'
                     '    hl.exec_cmd("wl-paste --type text --watch cliphist store")\n'
                     '    hl.exec_cmd("wl-paste --type image --watch cliphist store")\nend)\n')
            print("  " + tr("bar.to_record_it_from_every_login", hypr=hypr))
            preview(block)
            if dry:
                print("  " + tr("bar.dry_run_not_written"))
            elif ask("  " + tr("bar.add_it")):
                append_to(hypr, block, tr("bar.the_clipboard_history"))
                if os.environ.get("HYPRLAND_INSTANCE_SIGNATURE") and \
                        subprocess.run(["pgrep", "-f", "cliphist store"], capture_output=True).returncode != 0:
                    for kind in ("text", "image"):
                        run(["hyprctl", "dispatch", f'hl.dsp.exec_cmd("wl-paste --type {kind} --watch cliphist store")'], dry)
    # 2. in RAM
    runtime = Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}")
    ram_db = runtime / "cliphist/db"
    conf = CONFIG / "cliphist/config"
    text = conf.read_text(errors="replace") if conf.exists() else ""
    m = re.search(r"^\s*db-path\s+(\S+)", text, re.M)
    if m and Path(m.group(1)).is_relative_to(runtime):
        print("  ✓ " + tr("bar.it_s_kept_in_ram_already", group=m.group(1)))
        in_ram = True
    elif m:
        print("  " + tr("bar.your_keeps_it_at_left_as", home_path=home_path(conf), group=m.group(1)))
        in_ram = False
    else:
        line = (f"# the clipboard history in RAM, not on disk (ostrobar's installer): {runtime} is\n"
                f"# emptied when you log out\ndb-path {ram_db}\n")
        print("  " + tr("bar.cliphist_keeps_everything_you_copy_in", get=home_path(Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "cliphist/db")))
        if dry:
            preview(line)
            print("  " + tr("bar.dry_run_not_written"))
            in_ram = False
        elif ask("  " + tr("bar.keep_it_in_ram")):
            if conf.exists():
                append_to(conf, "\n" + line, tr("bar.the_clipboard_history_in_ram"))
            else:
                create_file(conf, line, tr("bar.the_clipboard_history_in_ram"))
            in_ram = True
        else:
            in_ram = False
    # 3. a history left on disk
    old = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "cliphist/db"
    if in_ram and old.exists() and not dry:
        print("  " + tr("bar.there_s_a_history_on_disk", home_path=home_path(old)))
        if ask("  " + tr("bar.move_it_into_ram_and_delete")):
            ram_db.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
            if not ram_db.exists():
                shutil.copy2(old, ram_db)
                ram_db.chmod(0o600)
            if subprocess.run(["shred", "-u", str(old)], capture_output=True).returncode != 0:
                old.unlink(missing_ok=True)
            try:
                old.parent.rmdir()
            except OSError:
                pass
            print("  " + tr("bar.moved_into_ram_the_copy_on"))


def bar_key(dry):
    """The keyboard on the bar (Super+B: ipc call bar nav), for everyone who can't or won't use the
    mouse, a screen reader's user above all: a line in hyprland.lua, asked. Hyprland's example config
    leaves Super+B free; when it's taken, another key is left to you (docs/reference/keys.md)."""
    conf = hypr_config()
    if conf is None:
        return
    text = conf.read_text(errors="replace")
    print(f"\n{bold(tr('bar.the_keyboard_on_the_bar'))}: " + tr("bar.super_b_then_the_arrows_enter"))
    if "ipc call bar nav" in text:
        print("  ✓ " + tr("bar.has_the_key_already", name=conf.name))
        return
    mod = "mainMod .. \"" if re.search(r"^local\s+mainMod\s*=", text, re.M) else "\"SUPER"
    if re.search(r'(mainMod\s*\.\.\s*"|"SUPER)\s*\+\s*B"', text):
        print("  " + tr("bar.super_b_is_taken_in_bind", name=conf.name, nav=f"{bar_command()} ipc call bar nav"))
        return
    block = (f"\n-- the keyboard on the bar (added by ostrobar's installer): Super+B, then the arrows, Enter and Esc\n"
             f'hl.bind({mod} + B", hl.dsp.exec_cmd("{bar_command()} ipc call bar nav"))\n')
    print("  " + tr("bar.this_goes_at_the_end_of", conf=conf))
    preview(block)
    if dry:
        print("  " + tr("bar.dry_run_not_written"))
    elif ask("  " + tr("bar.add_it")):
        append_to(conf, block, tr("bar.the_keyboard_on_the_bar"))


def input_method(dry):
    """An input method (fcitx5, IBus: Japanese, Chinese, Korean …) reaches Qt apps under Hyprland, the
    bar too, only through QT_IM_MODULES: Qt doesn't use Wayland's text input by itself. With one
    installed and Hyprland's config not naming it: those lines, and starting it at login (asked)."""
    conf = hypr_config()
    if conf is None:
        return
    im = "fcitx5" if shutil.which("fcitx5") else "ibus" if shutil.which("ibus-daemon") else None
    if im is None:
        return
    text = conf.read_text(errors="replace")
    name, start = ("fcitx", "fcitx5 -d") if im == "fcitx5" else ("ibus", "ibus-daemon -drx")
    print(f"\n{bold(tr('bar.input_method'))}: " + tr("bar.is_installed_for_typing_japanese_chinese", im=im))
    if "QT_IM_MODULE" in text:
        print("  ✓ " + tr("bar.sets_it_up_already", name=conf.name))
        return
    block = (f"\n-- the input method ({im}) for every app, the bar too (added by ostrobar's installer): Qt apps over\n"
             f"-- Wayland's text input (else {im}'s own module), X apps through it\n"
             f'hl.env("QT_IM_MODULES", "wayland;{name}")\n'
             f'hl.env("XMODIFIERS", "@im={name}")\n')
    if not re.search(rf'exec_cmd\(\s*"{re.escape(start.split()[0])}', text):
        block += f'hl.on("hyprland.start", function ()\n    hl.exec_cmd("{start}")\nend)\n'
    print("  " + tr("bar.to_reach_the_apps_and_the", conf=conf))
    preview(block)
    if dry:
        print("  " + tr("bar.dry_run_not_written"))
        return
    if ask("  " + tr("bar.add_it")):
        append_to(conf, block, tr("bar.input_method"))
        print("  " + tr("bar.it_takes_effect_when_you_log"))


# ── accessibility aids: asked first (default no); then which needs, grouped and named as GNOME's
# Accessibility settings do (the common convention), each mapped to what Arch and Hyprland really
# have. Hearing (visual alerts), sticky or slow keys and click assist have no tool under Hyprland,
# so they aren't offered. What's set up already is ticked; what's installed already isn't asked about.
A11Y_NEEDS = [  # key, group, label (keys)
    ("screenReader", "bar.a11y_group.seeing", "bar.a11y.screenReader"),
    ("zoom", "bar.a11y_group.seeing", "bar.a11y.zoom"),
    ("largeText", "bar.a11y_group.seeing", "bar.a11y.largeText"),
    ("highContrast", "bar.a11y_group.seeing", "bar.a11y.highContrast"),
    ("reduceMotion", "bar.a11y_group.seeing", "bar.a11y.reduceMotion"),
    ("bigCursor", "bar.a11y_group.seeing", "bar.a11y.bigCursor"),
    ("osk", "bar.a11y_group.typing", "bar.a11y.osk"),
]
# terminals a screen reader can read: GTK 3's VTE (heard with Orca 51: the prompt line on focus, new
# output after each key). Not kitty, foot, alacritty …, and not GNOME Console: GTK 4's VTE gives Orca
# nothing (silent, not even the prompt). GNOME Terminal first.
A11Y_TERMINALS = [("gnome-terminal", "gnome-terminal", "GNOME Terminal"), ("xfce4-terminal", "xfce4-terminal", "Xfce Terminal")]
# (espeakup: speech on the text console, where you log in and run this; Orca is for the desktop)
A11Y_PACKAGES = {"screenReader": ["orca", "speech-dispatcher", "espeak-ng", "at-spi2-core", "espeakup"], "osk": ["squeekboard"]}
A11Y_SCALE = 125                     # large text: GNOME's text scaling factor 1.25, the bar's Size alike
A11Y_CURSOR = 48                     # large cursor: GNOME's "Large" cursor size
A11Y_GSETTINGS = {                   # need → [(schema, key, value)]
    "screenReader": [("org.gnome.desktop.a11y.applications", "screen-reader-enabled", "true"),
                     ("org.gnome.desktop.interface", "toolkit-accessibility", "true")],
    "osk": [("org.gnome.desktop.a11y.applications", "screen-keyboard-enabled", "true")],
    "largeText": [("org.gnome.desktop.interface", "text-scaling-factor", "1.25")],
    "highContrast": [("org.gnome.desktop.a11y.interface", "high-contrast", "true")],
    "reduceMotion": [("org.gnome.desktop.interface", "enable-animations", "false")],
    "bigCursor": [("org.gnome.desktop.interface", "cursor-size", str(A11Y_CURSOR))],
}


def _hypr_env(text, var):
    m = re.search(rf'^[ \t]*hl\.env\(\s*"{var}"\s*,\s*"([^"]*)"', text, re.M)
    return m[1] if m else None


def console_reader():
    """A screen reader running on the text console (espeakup: speech; brltty: braille), the way Arch's
    install medium with speech sets one up: then whoever runs this uses one."""
    if not shutil.which("systemctl"):
        return None
    for svc in ("espeakup", "brltty"):
        if subprocess.run(["systemctl", "is-active", "--quiet", f"{svc}.service"], capture_output=True).returncode == 0:
            return svc
    return None


def a11y_on(config, text):
    """The needs set up already (in Hyprland's config text and the bar's config)."""
    on = set()
    if re.search(r'exec_cmd\(\s*"orca', text):
        on.add("screenReader")
    if "zoom_factor" in text:
        on.add("zoom")
    if (config.get("look") or {}).get("scale", 100) >= A11Y_SCALE:
        on.add("largeText")
    if str(config.get("theme", "")).startswith("highcontrast/"):
        on.add("highContrast")
    if config.get("reduceMotion") is True:
        on.add("reduceMotion")
    size = _hypr_env(text, "XCURSOR_SIZE")
    if size and size.isdigit() and int(size) >= A11Y_CURSOR:
        on.add("bigCursor")
    if re.search(r'exec_cmd\(\s*"squeekboard', text):
        on.add("osk")
    return on


def step_access(config, first=True):
    """Accessibility aids: asked once, default no (yes when some are set up already); then which ones
    (first=False, from the bar's settings: straight to which ones). Returns {"needs": [...], "terminal":
    cmd or None, "browser": bool, "was": the needs set up before}."""
    hypr = hypr_config()
    text = hypr.read_text(errors="replace") if hypr else ""
    on = a11y_on(config, text)
    print(f"\n{bold(tr('bar.accessibility_3'))}: " + tr("bar.a_screen_reader_zoom_large_text"))
    reader = console_reader()
    if reader:
        print("  " + tr("bar.is_reading_the_console_a_screen", reader=reader))
    if first and not ask(tr("bar.do_you_use_accessibility_aids"), default=bool(on) or bool(reader)):
        return {"needs": [], "terminal": None, "browser": False, "was": sorted(on)}
    print(tr("bar.what_do_you_need_nothing_is") + "\n")
    needs = choose_many([(key, tr(label), tr(group)) for key, group, label in A11Y_NEEDS],
                        on | ({"screenReader"} if reader else set()), keys=False,
                        question=tr("bar.what_do_you_need"),
                        short={key: tr(label).split(" (")[0] for key, _, label in A11Y_NEEDS})
    print(dim("  " + tr("bar.hearing_visual_alerts_sticky_or_slow")))
    out = {"needs": needs, "terminal": None, "browser": False, "was": sorted(on)}
    if "screenReader" in needs:
        # a terminal Orca can read: the one set as $TERMINAL already, else one installed, else asked
        current = _hypr_env(text, "TERMINAL") or os.environ.get("TERMINAL", "")
        readable = [t for t in A11Y_TERMINALS if shutil.which(t[0])]
        if current.split(" ")[0] in [t[0] for t in A11Y_TERMINALS]:
            print("  ✓ " + tr("bar.the_terminal_works_with_a_screen", current=current))
        elif readable:
            out["terminal"] = readable[0][0]
            print("  ✓ " + tr("bar.is_installed_and_works_with_a", readable=readable[0][2]))
        else:
            print("\n" + tr("bar.a_terminal_that_works_with_a"))
            pick = choose_one([(cmd, f"{name} ({pkg})") for cmd, pkg, name in A11Y_TERMINALS], "gnome-terminal",
                              question=tr("bar.which_terminal"))
            out["terminal"] = pick
        if shutil.which("firefox"):
            print("  ✓ " + tr("bar.firefox_is_installed_of_the_browsers"))
        else:
            out["browser"] = ask("  " + tr("bar.firefox_is_the_browser_orca_reads"))
    return out


def a11y_packages(access):
    """The packages the chosen needs take: {package: ["accessibility"]}."""
    pkgs = [p for need in access["needs"] for p in A11Y_PACKAGES.get(need, [])]
    term = access.get("terminal")
    if term:
        pkgs.append(next(pkg for cmd, pkg, _ in A11Y_TERMINALS if cmd == term))
    if access.get("browser"):
        pkgs.append("firefox")
    return {p: ["accessibility"] for p in pkgs}


def a11y_config(new, config, needs):
    """The bar's own settings for the needs, in your config text."""
    if "largeText" in needs and (config.get("look") or {}).get("scale", 100) < A11Y_SCALE:
        new = configtext.set_member(new, "look", "scale", A11Y_SCALE)
    if "reduceMotion" in needs and config.get("reduceMotion") is not True:
        new = set_key(new, "reduceMotion", "true")
    if "screenReader" in needs and config.get("keyboardPeek") is not False:
        new = set_key(new, "keyboardPeek", "false")     # Super+B: a ring on the pill, read out; no card popping up
    return new


def gsettings_get(schema, key):
    r = subprocess.run(["gsettings", "get", schema, key], capture_output=True, text=True)
    return r.stdout.strip() if r.returncode == 0 else None


def gsettings_set(schema, key, value, what):
    old = gsettings_get(schema, key)
    if subprocess.run(["gsettings", "set", schema, key, value], capture_output=True).returncode != 0:
        print(f"  {what}: " + tr("bar.gsettings_couldn_t_set", key=f"{schema} {key}"))
        return
    _record({"kind": "gsettings", "what": what, "file": f"{schema} {key}", "schema": schema, "key": key,
             "old": old, "new": gsettings_get(schema, key)})


def a11y_keys(access):
    """With a screen reader: the keys to start from, said last (the console reads it out before the
    restart; docs/how-to/accessibility.md has them too)."""
    if "screenReader" not in access.get("needs", []):
        return
    conf = hypr_config()
    text = conf.read_text(errors="replace") if conf else ""
    k = re.search(r'hl\.bind\(\s*(mainMod\s*\.\.\s*)?"([^"]*)"\s*,\s*hl\.dsp\.exec_cmd\(\s*terminal\s*\)', text)
    term = key_name(("SUPER" if k[1] else "") + k[2]) if k else None
    print("\n" + bold(tr("bar.with_the_screen_reader")) + ": " + tr("bar.in_hyprland_orca_starts_by_itself"))
    print("  " + tr("bar.super_b_the_bar_between_the"))
    if term:
        print("  " + tr("bar.a_terminal", term=term))
    print("  " + tr("bar.super_alt_s_orca_off_and"))
    if "zoom" in access["needs"]:
        print("  " + tr("bar.super_alt_8_zoom_on_and"))


def key_name(keys):
    """Hyprland's "SUPER + SHIFT + return" as people write it: Super+Shift+Return."""
    names = {"SUPER": "Super", "ALT": "Alt", "SHIFT": "Shift", "CTRL": "Ctrl", "CONTROL": "Ctrl"}
    return "+".join(names.get(p.upper(), p[:1].upper() + p[1:]) for p in (s.strip() for s in keys.split("+")) if p)


def accessibility(access, dry):
    """What the chosen needs take outside the bar: Hyprland's config (a block at the end, and the
    terminal on Super+Return), the GNOME settings GTK, Qt and Orca read (gsettings), Chromium's flag.
    Each shown and asked; what's there already is ticked off; ./install.sh --undo takes it back."""
    needs = access["needs"]
    if not needs:
        return
    print(f"\n{bold(tr('bar.accessibility_3'))}:")
    conf = hypr_config()
    text = conf.read_text(errors="replace") if conf else ""
    mod = "mainMod .. \"" if re.search(r"^local\s+mainMod\s*=", text, re.M) else "\"SUPER"
    parts, pairs = [], []
    term = access.get("terminal")
    if "screenReader" in needs:
        cur = _hypr_env(text, "TERMINAL")
        if term and cur is None:
            parts.append(f'-- the terminal the bar (and apps that ask for one) opens: one Orca can read\nhl.env("TERMINAL", "{term}")')
        elif term and cur.split(" ")[0] != term:        # one Orca can't read (GNOME Console, kitty …)
            m = _lua_line(text, r'[ \t]*hl\.env\(\s*"TERMINAL"')
            pairs.append([m[0], f'hl.env("TERMINAL", "{term}") -- one a screen reader can read (ostrobar\'s installer; was "{cur}")\n'])
        elif cur:
            print("  ✓ " + tr("bar.sets_the_terminal_already", name=conf.name, cur=cur))
        if re.search(r'exec_cmd\(\s*"orca', text):
            print("  ✓ " + tr("bar.starts_orca_already", name=conf.name))
        else:
            parts.append('-- the screen reader at login; Super+Alt+S turns it off and on (GNOME\'s key)\n'
                         'hl.on("hyprland.start", function ()\n    hl.exec_cmd("orca")\nend)')
            if re.search(r'ALT \+ S"', text):
                print("  " + tr("bar.super_alt_s_is_taken_in", name=conf.name))
            else:
                parts.append(f'hl.bind({mod} + ALT + S", hl.dsp.exec_cmd("pkill -x orca || orca"))')
    if "zoom" in needs:
        if "zoom_factor" in text:
            print("  ✓ " + tr("bar.has_zoom_keys_already", name=conf.name))
        else:
            parts.append(
                "-- zoom on GNOME's keys: Super+Alt+8 on and off, Super+Alt+= closer, Super+Alt+- further\n"
                "local function zoom(f) hl.config({ cursor = { zoom_factor = math.max(1, math.min(10, f)) } }) end\n"
                f'hl.bind({mod} + ALT + 8", function () zoom(hl.get_config("cursor.zoom_factor") > 1 and 1 or 2) end)\n'
                "-- (and Super+Alt++: on many layouts = takes Shift)\n"
                f'for _, key in ipairs({{ "equal", "plus" }}) do\n'
                f'    hl.bind({mod} + ALT + " .. key, function () zoom(hl.get_config("cursor.zoom_factor") + 0.5) end, {{ repeating = true }})\nend\n'
                f'hl.bind({mod} + ALT + minus", function () zoom(hl.get_config("cursor.zoom_factor") - 0.5) end, {{ repeating = true }})')
    if "bigCursor" in needs:
        for var in ("XCURSOR_SIZE", "HYPRCURSOR_SIZE"):
            m = _lua_line(text, rf'[ \t]*hl\.env\(\s*"{var}"\s*,\s*"(\d+)"\s*\)')
            if m and int(m[1]) < A11Y_CURSOR:
                pairs.append([m[0], m[0].replace(f'"{m[1]}"', f'"{A11Y_CURSOR}"').rstrip("\n") + " -- large (ostrobar's installer)\n"])
            elif not m:
                parts.append(f'hl.env("{var}", "{A11Y_CURSOR}")      -- a large cursor')
    if "reduceMotion" in needs:
        if re.search(r"animations\s*=\s*\{[^}]*enabled\s*=\s*false", text):
            print("  ✓ " + tr("bar.has_the_animations_off_already", name=conf.name))
        else:
            parts.append("-- no animations\nhl.config({ animations = { enabled = false } })")
    if "osk" in needs:
        if re.search(r'exec_cmd\(\s*"squeekboard', text):
            print("  ✓ " + tr("bar.starts_the_on_screen_keyboard_already", name=conf.name))
        else:
            parts.append('-- the on-screen keyboard: shows itself when you type in a text field\n'
                         'hl.on("hyprland.start", function ()\n    hl.exec_cmd("squeekboard")\nend)')
            im = "fcitx5" if shutil.which("fcitx5") else "IBus" if shutil.which("ibus-daemon") else None
            if im:
                print("  " + tr("bar.is_installed_too_hyprland_lets_one", im=im))
    if conf is not None and parts:
        block = "\n-- accessibility (added by ostrobar's installer)\n" + "\n".join(parts) + "\n"
        print("  " + tr("bar.this_goes_at_the_end_of", conf=conf))
        preview(block, limit=30)
        if dry:
            print("  " + tr("bar.dry_run_not_written"))
        elif ask("  " + tr("bar.add_it")):
            append_to(conf, block, tr("bar.accessibility_3"))
    if conf is not None and pairs:
        show_pairs(pairs)
        if dry:
            print("  " + tr("bar.dry_run_not_written"))
        elif ask("  " + tr("bar.do_it")):
            old = conf.read_text()
            new = old
            for before, after in pairs:
                new = new.replace(before, after, 1)
            replace_lines(conf, old, new, pairs, tr("bar.accessibility_3"))
    # the terminal key (Hyprland's example: Super+Q; often Super+Return): the terminal Orca can read
    if conf is not None and term:
        now = conf.read_text()
        m = _lua_line(now, r'(local\s+terminal\s*=\s*)"([^"]*)"')
        if m and m[2].split(" ")[0] != term:
            pair = [m[0], f'{m[1]}"{term}" -- one a screen reader can read (ostrobar\'s installer; was "{m[2]}")\n']
            k = re.search(r'hl\.bind\(\s*(?:mainMod\s*\.\.\s*)?"([^"]*)"\s*,\s*hl\.dsp\.exec_cmd\(\s*terminal\s*\)', now)
            key = key_name(("SUPER" if "mainMod" in k[0] else "") + k[1]) if k else None
            print("\n  " + (tr("bar.opens_which_a_screen_reader_can", key=key, m=m[2], term=term) if key
                            else tr("bar.your_terminal_isn_t_one_a", m=m[2], term=term)))
            show_pairs([pair])
            if dry:
                print("  " + tr("bar.dry_run_not_written"))
            elif ask("  " + tr("bar.do_it")):
                old = conf.read_text()
                replace_lines(conf, old, old.replace(pair[0], pair[1], 1), [pair], tr("bar.the_terminal"))
    # speech on the text console too (espeakup, Arch's console screen reader): where you log in, and
    # where this runs on a fresh system
    if "screenReader" in needs and shutil.which("systemctl"):
        if subprocess.run(["systemctl", "is-enabled", "--quiet", "espeakup.service"], capture_output=True).returncode == 0:
            print("  ✓ " + tr("bar.espeakup_reads_the_text_console_the"))
        elif dry:
            print("  " + tr("bar.the_text_console_espeakup_started_at"))
        elif ask("\n  " + tr("bar.speech_on_the_text_console_too")):
            if run(["sudo", "systemctl", "enable", "--now", "espeakup.service"], dry):
                print("  " + tr("bar.off_again_sudo_systemctl_disable_now"))
    # the GNOME settings GTK, Qt, Orca and squeekboard read
    if shutil.which("gsettings"):
        now = {(s, k): gsettings_get(s, k) for need in needs for s, k, _ in A11Y_GSETTINGS.get(need, [])}
        todo = [(s, k, v) for need in needs for s, k, v in A11Y_GSETTINGS.get(need, [])
                if now[s, k] is not None and now[s, k] != v]
        if todo:
            print("\n  " + tr("bar.the_settings_gtk_and_qt_apps"))
            for s, k, v in todo:
                print(f"    {s} {k}: {now[s, k]} → {bold(v)}")
            if dry:
                print("  " + tr("bar.dry_run_not_set"))
            elif ask("  " + tr("bar.set_them")):
                for s, k, v in todo:
                    gsettings_set(s, k, v, tr("bar.accessibility_3"))
                print("  " + tr("bar.set"))
        else:
            print("  ✓ " + tr("bar.the_gnome_accessibility_settings_are_set"))
    # Chromium shows its pages to a screen reader only with this flag (Arch's chromium-flags.conf)
    if "screenReader" in needs and shutil.which("chromium"):
        flags = CONFIG / "chromium-flags.conf"
        have = flags.read_text() if flags.exists() else ""
        if "--force-renderer-accessibility" in have:
            print("  ✓ " + tr("bar.chromium_shows_its_pages_to_the"))
        elif dry:
            print("  " + tr("bar.chromium_force_renderer_accessibility_in_dry", home_path=home_path(flags)))
        elif ask("\n  " + tr("bar.chromium_shows_its_pages_to_a", home_path=home_path(flags))):
            line = "--force-renderer-accessibility\n"
            if flags.exists():
                append_to(flags, line, "Chromium")
            else:
                create_file(flags, line, "Chromium")
    print("  " + tr("bar.it_takes_effect_when_you_log"))


def access_status():
    """--access --status: the needs set up now, for the bar's settings."""
    hypr = hypr_config()
    return {"on": sorted(a11y_on(configtext.merged(configtext.read()), hypr.read_text(errors="replace") if hypr else "")),
            "hyprland": hypr is not None}


def access_only(dry):
    """--access: the accessibility step by itself (the bar's settings open it in a terminal): which
    needs, the bar's settings for them, their packages, the rest. What's unticked stays: --undo."""
    text = configtext.read()
    config = configtext.merged(text)
    access = step_access(config, first=False)
    chosen = access["needs"]          # (not "needs": that is the module, asked for packages below)
    new = a11y_config(text, config, chosen)
    theme = config.get("theme", "everforest/dark")
    if "highContrast" in chosen and not theme.startswith("highcontrast/"):
        new = set_key(new, "theme", json.dumps("highcontrast/light" if theme.endswith("/light") else "highcontrast/dark"))
    if new != text:
        print()
        configtext.write(text, new, dry, lambda q: ask("\n" + q),
                         show=lambda l: print(bold(l) if l[:3] in ("  +", "  -") and l[:5] not in ("  +++", "  ---") else l))
    missing = needs.missing_packages(a11y_packages(access))
    if missing:
        print("\n" + bold(tr("bar.packages")))
        install_packages(missing, dry)
    accessibility(access, dry)
    off = [n for n in access.get("was", []) if n not in chosen]
    if off:
        labels = {k: tr(label) for k, _, label in A11Y_NEEDS}
        print("\n" + tr("bar.unticked_but_left_as_they_are", needs="; ".join(labels[n] for n in off)))
    return 0


def bar_command():
    """How the bar is started (qs -p …), with ~ when it's in your home."""
    target = "~/" + str(TARGET.relative_to(Path.home())) if TARGET.is_relative_to(Path.home()) else str(TARGET)
    return f"qs -p {target}"


def _lua_line(text, pattern):
    """The whole line (with its line ending) that pattern finds, as a match; groups as in pattern."""
    return re.search(rf"^{pattern}[^\n]*\n", text, re.M)


def show_pairs(pairs):
    """Each change as the lines that go (-) and the lines that come (+)."""
    for before, after in pairs:
        b, a = before.splitlines(), after.splitlines()
        for line in b:
            if line not in a:
                print("    " + dim("- " + line))
        for line in a:
            if line not in b:
                print("    " + bold("+ " + line))


def console_layout(status=None):
    """The console's keymap (localectl's VC Keymap) as a desktop layout, by systemd's own table
    (/usr/share/systemd/kbd-model-map: sv-latin1 → se, pc105, options terminate:ctrl_alt_bksp):
    {kb_layout, kb_model, kb_variant, kb_options}, or {}."""
    out = status if status is not None else subprocess.run(["localectl", "status"], capture_output=True, text=True).stdout
    keymap = (re.search(r"VC Keymap:\s*(\S+)", out) or [None, ""])[1]
    try:
        rows = [l.split() for l in Path("/usr/share/systemd/kbd-model-map").read_text().splitlines()
                if l.strip() and not l.startswith("#")]
    except OSError:
        return {}
    row = next((r for r in rows if r[0] == keymap and len(r) >= 5), None)
    if not row:
        return {}
    return {"kb_layout": row[1], "kb_model": row[2], "kb_variant": "" if row[3] == "-" else row[3],
            "kb_options": "" if row[4] == "-" else row[4]}


def system_keyboard():
    """kb_layout, kb_variant, kb_options as the system has them (localectl's X11 ones; on a fresh install
    the console's keymap, as systemd maps it), or {}."""
    if not shutil.which("localectl"):
        return {}
    out = subprocess.run(["localectl", "status"], capture_output=True, text=True).stdout
    system = {key: (re.search(rf"X11 {label}:\s*(\S+)", out) or [None, ""])[1]
              for key, label in (("kb_layout", "Layout"), ("kb_variant", "Variant"), ("kb_options", "Options"))}
    system = {k: "" if v == "(unset)" else v for k, v in system.items()}
    if not system["kb_layout"]:
        c = console_layout(out)
        system = {k: c[k] for k in ("kb_layout", "kb_variant", "kb_options")} if c else {}
    return system


def keyboard_pairs(text):
    """kb_layout, kb_variant, kb_options as the system has them (localectl), where they differ."""
    system = system_keyboard()
    if not system:
        return []
    pairs = []
    for key, want in system.items():
        m = _lua_line(text, rf'([ \t]*{key}\s*=\s*)"([^"]*)",?')
        if m and m[2] != want:
            pairs.append([m[0], f'{m[1]}"{want}", -- as the system has it (localectl)\n'])
    return pairs


def edid_size(name):
    """The monitor's size in cm (width, height) from its EDID, or None (a virtual machine's screen
    has a made-up one)."""
    if name.startswith("Virtual"):
        return None
    for edid in Path("/sys/class/drm").glob(f"card*-{name}/edid"):
        try:
            b = edid.read_bytes()
        except OSError:
            continue
        if len(b) > 22 and b[21] and b[22]:
            return b[21], b[22]
    return None


def suggest_scale(name, w, h):
    """A scale for a w×h screen: from its dots per inch when its size is known (about 105 dpi on
    screen, as a 27" 1440p shows at 1), else the largest that leaves 2560 px of width (the room the
    bar is made for). Only scales that divide the screen evenly (Hyprland wants whole logical pixels)."""
    even = lambda s: (w / s).is_integer() and (h / s).is_integer()
    scales = [s for s in (2, 1.75, 1.6, 1.5, 1.25, 1) if even(s)]
    size = edid_size(name)
    if size:
        dpi = w / (size[0] / 2.54)
        return next((s for s in scales if s <= dpi / 105), 1)
    return next((s for s in scales if w / s >= 2560), 1)


def screen_pairs(text):
    """Per monitor: a resolution (Enter keeps it), then a scale (suggested, Enter takes it). Each
    becomes an hl.monitor line after the autogenerated catch-all one."""
    catch_all = re.search(r'^hl\.monitor\(\{[^}]*output\s*=\s*""[^}]*\}\)\n', text, re.M)
    if not catch_all or not os.environ.get("HYPRLAND_INSTANCE_SIGNATURE") or not shutil.which("hyprctl"):
        return []
    try:
        monitors = json.loads(subprocess.run(["hyprctl", "monitors", "-j"], capture_output=True, text=True).stdout)
    except ValueError:
        return []
    lines = []
    for mon in monitors:
        name, cur_w, cur_h = mon["name"], mon["width"], mon["height"]
        best = {}                               # (w, h) → the highest refresh rate
        for mode in mon.get("availableModes", []):
            m = re.match(r"(\d+)x(\d+)@([\d.]+)", mode)
            if m:
                w, h, hz = int(m[1]), int(m[2]), float(m[3])
                best[(w, h)] = max(best.get((w, h), 0), hz)
        best.setdefault((cur_w, cur_h), mon["refreshRate"])
        modes = sorted(best, key=lambda r: (r[0] * r[1], r[0]), reverse=True)[:14]
        if (cur_w, cur_h) not in modes:
            modes.append((cur_w, cur_h))
        print(f"\n  {bold(name)} ({mon.get('description', '').strip()}): " + tr("bar.now_scale", cur_h=f"{cur_w}x{cur_h}", g=f"{mon['scale']:g}"))
        for n, (w, h) in enumerate(modes, 1):
            mark = "→" if (w, h) == (cur_w, cur_h) else " "
            print(f"  {n:3} {mark} {w}x{h}  {dim(f'{best[(w, h)]:.0f} Hz')}")
        pick = answer("  " + tr("bar.a_number_or_widthxheight_enter_keep", cur_h=f"{cur_w}x{cur_h}"))
        w, h = cur_w, cur_h
        if pick.isdigit() and 1 <= int(pick) <= len(modes):
            w, h = modes[int(pick) - 1]
        elif re.fullmatch(r"\d+x\d+", pick):
            w, h = map(int, pick.split("x"))
        hz = best.get((w, h), 60)
        scale = suggest_scale(name, w, h)
        size = edid_size(name)
        why = (tr("bar.dpi_on_a_cm_screen", f=f"{w / (size[0] / 2.54):.0f}", count=f"{size[0]}x{size[1]}") if size
               else tr("bar.no_screen_size_known_as_close"))
        print("  " + tr("bar.scale_would_show_it_as", g=f"{scale:g}", f=f"{w / scale:.0f}x{h / scale:.0f}", why=why))
        typed = answer("  " + tr("bar.scale_e_g_1_1_25", g=f"{scale:g}")).replace(",", ".")
        try:
            if typed and 0.5 <= float(typed) <= 4:
                scale = float(typed)
        except ValueError:
            pass
        if (w, h) == (cur_w, cur_h) and abs(scale - mon["scale"]) < 0.01:
            continue
        rate = f"{hz:.2f}".rstrip("0").rstrip(".")
        lines.append(f'hl.monitor({{ output = "{name}", mode = "{w}x{h}@{rate}", position = "auto", scale = {scale:g} }})'
                     f" -- chosen in ostrobar's installer\n")
    return [[catch_all[0], catch_all[0] + "".join(lines)]] if lines else []


def app_pairs(text, chosen):
    """Programs the autogenerated config names that aren't installed, ostrobar's launcher and media
    keys, and a quieter start (no anime wallpaper, logo or update news)."""
    pairs = []

    def program(var, options, note):
        m = _lua_line(text, rf'(local\s+{var}\s*=\s*)"([^"]*)"')
        if m and not shutil.which(m[2].split()[0] if m[2] else ""):
            found = next((o for o in options if shutil.which(o.split()[0])), None)
            if found:
                pairs.append([m[0], f'{m[1]}"{found}" -- {note}\n'])
    program("terminal", ("kitty", "foot", "alacritty", "wezterm", "ghostty", "konsole", "gnome-terminal"), "installed")
    program("fileManager", ("nautilus", "thunar", "dolphin", "nemo", "pcmanfm-qt", "pcmanfm", "caja"), "installed")
    if "launcher" in chosen:
        m = _lua_line(text, r'(local\s+menu\s*=\s*)"([^"]*)"')
        if m and "ipc call launcher" not in m[2]:
            pairs.append([m[0], f'{m[1]}"{bar_command()} ipc call launcher toggle" -- ostrobar\'s launcher\n'])
    m = _lua_line(text, r"([ \t]*force_default_wallpaper\s*=\s*)-1,?")
    if m:
        pairs.append([m[0], f"{m[1]}0, -- no anime mascot (ostrobar's installer)\n"])
    m = _lua_line(text, r"([ \t]*disable_hyprland_logo\s*=\s*)false,?")
    if m:
        pairs.append([m[0], f"{m[1]}true, -- no logo either\n"])
    m = re.search(r"^hl\.config\(\{\n([ \t]*)misc\s*=\s*\{\n", text, re.M)
    if m and "no_update_news" not in text:
        pairs.append([m[0], f"hl.config({{\n{m[1]}ecosystem = {{ no_update_news = true, no_donation_nag = true }}, -- a quiet start\n"
                            f"{m[1]}misc = {{\n"])
    if "music" in chosen:
        for key, call in (("XF86AudioNext", "next"), ("XF86AudioPause", "playPause"),
                          ("XF86AudioPlay", "playPause"), ("XF86AudioPrev", "previous")):
            m = _lua_line(text, rf'(hl\.bind\("{key}",\s*hl\.dsp\.exec_cmd\()"playerctl[^"]*"(\),\s*)')
            if m:
                pairs.append([m[0], f'{m[1]}"{bar_command()} ipc call music {call}"{m[2]}'
                                    f'{m[0][m.end(2) - m.start(0):].rstrip()} -- the player the bar shows\n'])
    if "brightness" in chosen:
        # the brightness keys through the bar (it shows the level), and the keyboard's light when there's one
        for key, call in (("XF86MonBrightnessUp", "up"), ("XF86MonBrightnessDown", "down")):
            m = _lua_line(text, rf'(hl\.bind\("{key}",\s*hl\.dsp\.exec_cmd\()"brightnessctl[^"]*"(\),\s*)')
            if not m:
                continue
            after = (f'{m[1]}"{bar_command()} ipc call brightness {call}"{m[2]}'
                     f'{m[0][m.end(2) - m.start(0):].rstrip()} -- the level shows on the bar\n')
            if call == "down" and keyboard_light() and "XF86KbdBrightness" not in text:
                for kkey, kcall in (("XF86KbdBrightnessUp", "keyboardUp"), ("XF86KbdBrightnessDown", "keyboardDown")):
                    after += (f'hl.bind("{kkey}", hl.dsp.exec_cmd("{bar_command()} ipc call brightness {kcall}"), '
                              f'{{ locked = true, repeating = true }}) -- the keyboard\'s light\n')
            pairs.append([m[0], after])
    return pairs


def keyboard_light():
    """The keyboard has a light the bar can set (a laptop's: /sys/class/leds/…kbd_backlight)."""
    return any(Path("/sys/class/leds").glob("*kbd_backlight*"))


def apple_keyboard():
    """An Apple keyboard is here: the Mac's own (a MacBook, through the T2 too) or a Magic Keyboard,
    which Linux drives with hid_apple (vendor 05AC)."""
    try:
        if Path("/sys/class/dmi/id/sys_vendor").read_text().strip() == "Apple Inc.":
            return True
    except OSError:
        pass
    return any(Path("/sys/bus/hid/devices").glob("*:05AC:*"))


def mac_keyboard_pairs(text):
    """An Apple keyboard: the layout's Mac variant (se → se(mac): the keys as printed on it, @ on ⌥2),
    when the layout has one and no variant is chosen."""
    if not apple_keyboard():
        return []
    # the layout it will have: the system's (the keyboard layout step before this one puts it in), else the file's
    system = system_keyboard()
    lay = _lua_line(text, r'[ \t]*kb_layout\s*=\s*"([^",]*)"')
    var = _lua_line(text, r'([ \t]*kb_variant\s*=\s*)"([^"]*)",?')
    if not lay or not var or var[2] or system.get("kb_variant"):
        return []
    layout = system.get("kb_layout") or lay[1] or "us"
    if "," in layout:           # more than one layout: left to you
        return []
    try:
        symbols = Path(f"/usr/share/X11/xkb/symbols/{layout}").read_text(errors="replace")
    except OSError:
        return []
    if not re.search(r'xkb_symbols\s+"mac"', symbols):
        return []
    return [[var[0], f'{var[1]}"mac", -- an Apple keyboard: the keys as printed on it\n']]


HID_PARAM = Path("/sys/module/hid_apple/parameters/fnmode")
HID_CONF = Path("/etc/modprobe.d/hid_apple.conf")


def mac_fn_keys(dry):
    """An Apple keyboard's top row: the media keys first (as on macOS; F1–F12 with fn) or F1–F12 first
    (hid_apple's fnmode: 1 or 2), for now and from the next start (/etc/modprobe.d)."""
    param = HID_PARAM
    if not apple_keyboard() or not param.exists():
        return
    try:
        now = param.read_text().strip()
    except OSError:
        return
    conf = HID_CONF
    print("\n" + bold(tr("bar.the_mac_s_top_row")) + ": " + (
        tr("bar.f1_f12_first_brightness_sound_and") if now == "2"
        else tr("bar.brightness_sound_and_music_first_as")))
    want = "1" if now == "2" else "2"
    question = tr("bar.f1_f12_first_instead_hyprland_s") if want == "2" \
        else tr("bar.brightness_sound_and_music_first_instead")
    if not ask(question, default=False):
        return
    print(tr("bar.it_goes_into_the_system_s", conf=f"sudo rm {conf}"))
    print("  " + bold(f"+ options hid_apple fnmode={want}") + f"  ({conf})")
    if dry:
        return
    new = STATE / "hid_apple.conf"
    new.parent.mkdir(parents=True, exist_ok=True)
    text = ("# an Apple keyboard's top row (ostrobar's installer): 1 = media keys first, 2 = F1-F12 first\n"
            f"options hid_apple fnmode={want}\n")
    new.write_text(text)
    # a file of yours there: a copy first (--undo puts it back)
    try:
        old = conf.read_text() if conf.exists() else None
    except OSError:
        old = None
    backup = _backup(conf, old) if old is not None else None
    if run(["sudo", "install", "-m", "644", str(new), str(conf)], dry):
        _record({"kind": "system", "what": tr("bar.the_mac_s_top_row"), "file": str(conf), "text": text, "backup": backup})
        if run(["sudo", "sh", "-c", f"echo {want} > {param}"], dry):
            print("  " + tr("bar.done_now_and_after_a_restart"))


def special_pairs(text, config, chosen):
    """Signal and the music client on special workspaces of their own, with a key each, in place of
    the example scratchpad (Super+S, "magic")."""
    m = re.search(r'^hl\.bind\([^\n]*toggle_special\("magic"\)\)\n(hl\.bind\([^\n]*special:magic[^\n]*\n)?', text, re.M)
    if not m:
        return []
    after = ""
    if "signal" in chosen:
        after += ('-- Signal on its own special workspace (ostrobar\'s signal pill): Super+S shows it\n'
                  'hl.bind(mainMod .. " + S",         hl.dsp.workspace.toggle_special("signal"))\n'
                  'hl.bind(mainMod .. " + SHIFT + S", hl.dsp.window.move({ workspace = "special:signal" }))\n'
                  'hl.window_rule({ name = "signal-workspace", match = { class = "signal" }, workspace = "special:signal silent" })\n')
    else:
        after += m[0]
    if "musicClient" in chosen:
        ws = (config.get("musicClient") or {}).get("workspace") or "music"
        after += (f'-- the music client on special:{ws} (ostrobar\'s musicClient pill starts it there): Super+Shift+M shows it\n'
                  f'hl.bind(mainMod .. " + SHIFT + M", hl.dsp.workspace.toggle_special("{ws}"))\n')
    return [[m[0], after]] if after != m[0] else []


def hypr_basics(config, chosen, dry):
    """Hyprland's own example config (it writes one when there's none, with a warning over the top
    of the screen): offered a few settings that suit it, each group asked for, and undoable."""
    conf = hypr_config()
    if conf is None:
        return
    text = conf.read_text()
    banner = _lua_line(text, r"[ \t]*hl\.config\(\{\s*autogenerated\s*=\s*true\s*\}\)")
    untouched = HYPR_EXAMPLE.exists() and text.strip() == HYPR_EXAMPLE.read_text().strip()
    if not banner and not untouched:
        return
    print(f"\n{bold('Hyprland')}: " + (tr("bar.is_the_example_hyprland_wrote_itself", home_path=home_path(conf))
                                       if banner else tr("bar.is_hyprland_s_own_example_as", home_path=home_path(conf))))
    print(tr("bar.a_few_settings_to_go_with"))
    groups = ([(tr("bar.the_warning_at_the_top"), [[banner[0], f"-- the autogenerated-config warning, off (ostrobar's installer): "
                                                        f"{banner[0].split('--')[0].strip()}\n"]])] if banner else []) + [
              (tr("bar.the_keyboard_layout"), keyboard_pairs(text)),
              (tr("bar.a_mac_s_keyboard"), mac_keyboard_pairs(text)),
              (tr("bar.the_screen"), None),                # asked as it comes: it has questions of its own
              (tr("bar.apps_keys_and_a_quiet_start"), app_pairs(text, chosen)),
              (tr("bar.special_workspaces"), special_pairs(text, config, chosen))]
    for what, pairs in groups:
        if pairs is None:
            if not os.environ.get("HYPRLAND_INSTANCE_SIGNATURE"):
                continue            # (outside Hyprland there are no monitors to ask about: Hyprland picks; from inside, this asks)
            if not ask(f"\n{bold(what)}: " + tr("bar.choose_each_monitor_s_resolution_and")):
                continue
            pairs = screen_pairs(conf.read_text())
            if not pairs:
                print("  " + tr("bar.left_as_it_is"))
                continue
        if not pairs:
            continue
        print(f"\n{bold(what)}:")
        show_pairs(pairs)
        if dry:
            print("  " + tr("bar.dry_run_not_written"))
            continue
        if not ask("  " + tr("bar.do_it")):
            continue
        old = conf.read_text()
        new = old
        for before, after in pairs:
            new = new.replace(before, after, 1)
        if new != old:
            replace_lines(conf, old, new, [p for p in pairs if p[0] in old], what)


HYPR_EXAMPLE = Path("/usr/share/hypr/hyprland.lua")     # Hyprland's example: what it copies at its first start


def hypr_first_config(dry):
    """Hyprland installed and never started (a clean system): no hyprland.lua yet, so nothing of the
    bar's (its start at login, the borders in its theme, the keys) has anywhere to go. Made from
    Hyprland's own example when you say so, as Hyprland would at its first start."""
    conf = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "hypr/hyprland.lua"
    if conf.exists() or not HYPR_EXAMPLE.exists() or not shutil.which("Hyprland"):
        return
    print(f"\n{bold('Hyprland')}: " + tr("bar.there_s_no_yet_hyprland_makes", home_path=home_path(conf)))
    print(tr("bar.made_now_from_hyprland_s_own"))
    if dry:
        print(tr("bar.dry_run_not_written"))
        return
    if ask(tr("bar.make_it")):
        create_file(conf, HYPR_EXAMPLE.read_text(), tr("bar.hyprland_s_config"))


SDDM_THEME = HERE / "theming/apps/sddm"


def dm_now():
    """The login screen that starts at boot (display-manager.service's program: "sddm", "gdm" …), or ""."""
    try:
        return Path("/etc/systemd/system/display-manager.service").resolve().stem
    except OSError:
        return ""


def login_screen(config, dry, access=None):
    """ostrobar's login screen: SDDM with the bar's theme (theming/apps/sddm, its install.sh run with
    sudo; then the bar keeps it in its theme, themeApps "sddm"). With SDDM in use: its theme offered.
    With no login screen at all: SDDM offered, enabled from the next start. Whether it's the login
    screen now (from the next start)."""
    if not theme_app_on(config, "sddm"):
        return False
    dm = dm_now() if Path("/etc/systemd/system/display-manager.service").exists() else ""
    if dm and dm != "sddm":
        return False                            # GDM, LightDM …: left as they are
    installed = (Path("/usr/share/sddm/themes/ostrobar/Main.qml").exists()
                 and Path("/usr/share/sddm/themes/ostrobar/Main.qml").read_bytes() == (SDDM_THEME / "ostrobar/Main.qml").read_bytes())
    if "screenReader" in (access or {}).get("needs", []):
        # SDDM has no screen reader: logging in on the text console (espeakup reads it) instead
        if dm == "sddm":
            print("\n" + bold(tr("bar.the_login_screen")) + ": " + tr("bar.sddm_can_t_be_read_by"))
        else:
            print("\n" + bold(tr("bar.the_login_screen")) + ": " + tr("bar.none_as_sddm_can_t_be"))
        return False
    if dm == "sddm" and installed:
        print("\n  ✓ " + tr("bar.the_login_screen_sddm_in_the"))
        login_keyboard(dry)
        return True
    print("\n" + bold(tr("bar.the_login_screen")) + ": " + (
        tr("bar.sddm_in_the_bar_s_look") if dm == "sddm"
        else tr("bar.there_s_none_you_log_in")))
    print(tr("bar.it_goes_into_the_system_s_2", sh="theming/apps/sddm/install.sh", remove="install.sh --remove"))
    if not ask(tr("bar.use_it"), default=True):
        return False
    if not shutil.which("sddm") and not run(["sudo", "pacman", "-S", "--needed", "sddm"], dry):
        return False
    if not run(["sudo", str(SDDM_THEME / "install.sh")], dry):
        return False
    if dm != "sddm" and not run(["sudo", "systemctl", "enable", "sddm.service"], dry):
        return False
    login_keyboard(dry)
    return True


LOCK_KEYS = HERE / "pills/lockKey/install.sh"


CAPTURE_PLUGIN = HERE / "elements/scripts/capture-plugin.sh"
CAPTURE_SO = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share") / "ostrobar/capture/ostrobar-capture.so"


def capture_plugin(config, dry, alone=False):
    """The capture plugin (ostrobar-capture): what config "captures" leaves out of
    screenshots, recordings and screen sharing is left out, instead of painted black by Hyprland.
    Built here (git, make, a C++ compiler, Hyprland's headers), loaded from hyprland.lua; the bar
    builds it again after a Hyprland update (elements/scripts/capture-plugin.sh). Asked: no by
    default, yes when "captures" leaves something out already; alone (--capture): just done."""
    conf = hypr_config()
    if conf is None:
        return
    text = conf.read_text(errors="replace")
    # a line that loads it (not one commented out with --)
    loads = re.search(r"^(?:[^-\n]|-(?!-))*" + re.escape(CAPTURE_SO.name), text, re.M) is not None
    print("\n" + bold(tr("bar.captures_without_the_bar")) + ": " + tr("bar.screenshots_recordings_and_screen_sharing_can", captures='"captures"', name=conf.name))
    if loads and CAPTURE_SO.exists():
        print("  ✓ " + tr("bar.loads_it_already", name=conf.name))
        return
    leaves_out = config.get("captures", {}).get("noBar") is True or config.get("captures", {}).get("noNotifications") is True
    if not alone and not ask(tr("bar.build_and_load_it"), default=leaves_out):
        return
    tools = {"git": "git", "make": "make", "c++": "gcc", "pkg-config": "pkgconf"}
    missing = sorted({pkg for cmd, pkg in tools.items() if not shutil.which(cmd)})
    if missing:
        print("  " + tr("bar.to_build_it", packages=", ".join(missing)))
        if not run(["sudo", "pacman", "-S", "--needed", *missing], dry) and not dry:
            return
    if dry:
        print("  $ " + home_path(CAPTURE_PLUGIN) + " build  " + dim(tr("bar.dry_run_not_written")))
    else:
        r = subprocess.run(["sh", str(CAPTURE_PLUGIN), "build"], capture_output=True, text=True)
        if r.returncode != 0:
            print("  " + bold(tr("bar.the_build_failed", splitlines=(r.stderr.strip().splitlines() or ["?"])[-1])))
            return
        print("  " + tr("bar.built_in", home_path=home_path(CAPTURE_SO.parent)))
    if loads:
        return
    block = (f"\n-- ostrobar: what the bar leaves out of screen captures is left out, not painted black (added by\n"
             f"-- ostrobar's installer; the bar builds it again after a Hyprland update)\n"
             f"pcall(hl.plugin.load, {home_path(CAPTURE_SO, 'lua')})\n")
    print("  " + tr("bar.this_goes_at_the_end_of", conf=conf))
    preview(block)
    if dry:
        print("  " + tr("bar.dry_run_not_written"))
    else:
        append_to(conf, block, tr("bar.captures_without_the_bar"))


def lock_keys(config, dry):
    """Switching Num/Caps Lock from the bar (the lockKey pills): an opt-in, as it lets your programs
    press keys on your keyboards (write-only access for a group you're put in; pills/lockKey/install.sh,
    run with sudo). Asked only with a lockKey pill on the bar; without it the pills show the state."""
    if "lockKey" not in needs.used_pills(config):
        return
    if Path("/etc/udev/rules.d/70-ostrobar-keys.rules").exists():
        print("\n  ✓ " + tr("bar.lock_keys_a_click_on_num"))
        return
    print("\n" + bold(tr("bar.lock_keys")) + ": " + tr("bar.the_num_lock_and_caps_lock"))
    print(tr("bar.it_goes_into_the_system_s_2", sh="pills/lockKey/install.sh", remove="sudo pills/lockKey/install.sh --remove"))
    if not ask(tr("bar.switch_them_from_the_bar"), default=False):
        return
    if run(["sudo", str(LOCK_KEYS)], dry):
        print("  " + tr("bar.from_your_next_login_a_click"))


def login_keyboard(dry):
    """The login screen types with the system's desktop layout (X11), which a fresh install leaves unset
    (then it's "us": a password with å, ä, ö or symbols elsewhere couldn't be typed): the console's."""
    out = subprocess.run(["localectl", "status"], capture_output=True, text=True).stdout if shutil.which("localectl") else ""
    x11 = (re.search(r"X11 Layout:\s*(\S+)", out) or [None, ""])[1]
    if out and x11 in ("", "(unset)"):
        k = console_layout(out)
        if k and k["kb_layout"] != "us":
            print(tr("bar.the_login_screen_s_keyboard_as", kb_layout=k["kb_layout"]))
            run(["sudo", "localectl", "set-x11-keymap", k["kb_layout"], k["kb_model"], k["kb_variant"], k["kb_options"]], dry)


def login_start(dry):
    """No login screen (no display manager): you log in on a text console and type start-hyprland. Offered:
    Hyprland right after logging in on the first console (tty1), a line in the shell's login file.
    Whether Hyprland starts at login that way now (or already did)."""
    if not shutil.which("Hyprland") or subprocess.run(["systemctl", "is-enabled", "display-manager.service"],
                                                      capture_output=True).returncode == 0:
        return False
    shell = Path(os.environ.get("SHELL", "/bin/bash")).name
    profile = {"bash": Path.home() / ".bash_profile", "zsh": Path.home() / ".zprofile"}.get(shell)
    start = "start-hyprland" if shutil.which("start-hyprland") else "Hyprland"
    if profile is None:
        print("\n" + tr("bar.no_login_screen_here_type_after", start=start))
        return False
    if profile.exists() and start in profile.read_text(errors="replace"):
        return True
    block = (f'\n# Hyprland right after logging in on the first console (added by ostrobar\'s installer)\n'
             f'if [ -z "$WAYLAND_DISPLAY" ] && [ "$(tty)" = /dev/tty1 ]; then exec {start}; fi\n')
    print("\n" + bold(tr("bar.no_login_screen")) + ": " + tr("bar.you_log_in_on_a_text", home_path=home_path(profile)))
    for line in block.strip("\n").splitlines():
        print("  " + bold("+ " + line))
    if dry:
        print(tr("bar.dry_run_not_written"))
        return False
    if not ask(tr("bar.add_it")):
        print(tr("bar.left_as_it_is"))
        return False
    if profile.exists():
        append_to(profile, block, tr("bar.hyprland_at_login"))
    else:
        create_file(profile, block.lstrip("\n"), tr("bar.hyprland_at_login"))
    return True


def undo():
    """Take back what one run of the installer changed in your files: the lines it added come out, the
    files it made go (if they're as it made them), the lines it commented out come back. Anything
    changed since is left as it is, and said so; the copies from before stay in the run's folder."""
    runs = sorted((d for d in RUNS.glob("*") if "." not in d.name and (d / "changes.json").exists()),
                  reverse=True) if RUNS.exists() else []
    if not runs:
        print(tr("bar.the_installer_hasn_t_changed_any"))
        return 0
    print(bold(tr("bar.what_the_installer_changed_newest_first")))
    for n, d in enumerate(runs, 1):
        when = dt.datetime.strptime(d.name, "%Y%m%d-%H%M%S")
        print(f"\n  {n}  {when:%Y-%m-%d %H:%M}")
        for e in json.loads((d / "changes.json").read_text()):
            verb = {"created": "bar.journal.made", "appended": "bar.journal.added_to", "replaced": "bar.journal.changed_in",
                    "gsettings": "bar.journal.set", "linked": "bar.journal.linked",
                    "system": "bar.journal.changed_in"}[e["kind"]]
            where = e["file"] if e["kind"] == "gsettings" else home_path(Path(e["file"]))
            print(f"       {said(e['what'])}: " + tr(verb, file=where))
    pick = answer("\n" + tr("bar.which_run_to_undo_a_number")) or "1"
    if not pick.isdigit() or not 1 <= int(pick) <= len(runs):
        print(tr("bar.nothing_undone"))
        return 1
    d = runs[int(pick) - 1]
    if not ask(tr("bar.undo_it")):
        print(tr("bar.nothing_undone"))
        return 0
    left = 0
    written = []
    for e in reversed(json.loads((d / "changes.json").read_text())):
        if e["kind"] == "gsettings":            # a GNOME setting: back to what it was, if it's still as set
            now = gsettings_get(e["schema"], e["key"])
            if e["old"] is None or now != e["new"]:
                print(f"  {said(e['what'])}: " + tr("bar.has_changed_since_left_as_it", file=e["file"]))
                left += 1
            else:
                subprocess.run(["gsettings", "set", e["schema"], e["key"], e["old"]], capture_output=True)
                print(f"  {said(e['what'])}: " + tr("bar.back_to", file=e["file"], old=e["old"]))
            continue
        if e["kind"] == "linked":               # a link of ours (the command): taken away while it's still ours
            link = Path(e["file"])
            if link.is_symlink() and os.readlink(link) == e["target"]:
                link.unlink()
                print(f"  {said(e['what'])}: " + tr("bar.removed", link=link))
            else:
                print(f"  {said(e['what'])}: " + tr("bar.is_gone_already", link=link))
            continue
        if e["kind"] == "system":               # a system file (sudo): your copy back, or ours taken out, while it's ours
            conf = Path(e["file"])
            try:
                text = conf.read_text() if conf.exists() else None
            except OSError:
                text = None
            if text != e["text"]:
                print(f"  {said(e['what'])}: " + tr("bar.has_changed_since_left_as_it", file=conf))
                left += 1
                continue
            back = ["sudo", "install", "-m", "644", e["backup"], str(conf)] if e.get("backup") else ["sudo", "rm", "-f", str(conf)]
            if subprocess.run(back).returncode == 0:
                print(f"  {said(e['what'])}: " + (tr("bar.back_as_it_was_in", conf=conf) if e.get("backup") else tr("bar.removed", link=conf)))
            else:
                left += 1
            continue
        conf = Path(e["file"])
        text = conf.read_text() if conf.exists() else None
        if e["kind"] == "created":
            if text is None:
                print(f"  {said(e['what'])}: " + tr("bar.is_gone_already", link=conf))
            elif text == e["text"]:
                conf.unlink()
                try:
                    conf.parent.rmdir()                 # its folder too, if that's empty now
                except OSError:
                    pass
                print(f"  {said(e['what'])}: " + tr("bar.removed", link=conf))
            else:
                print(f"  {said(e['what'])}: " + tr("bar.has_changed_since_left_as_it", file=conf))
                left += 1
            continue
        if text is None:
            print(f"  {said(e['what'])}: " + tr("bar.is_gone_nothing_to_take_out", conf=conf))
            continue
        if e["kind"] == "appended":
            if e["text"] in text:
                i = text.rindex(e["text"])
                new = text[:i] + text[i + len(e["text"]):]
            else:
                new = None
        else:                                       # replaced: each line back as it was
            new = text
            for before, after in e["pairs"]:
                new = new.replace(after, before, 1) if after in new else None
                if new is None:
                    break
        if new is None:
            print(f"  {said(e['what'])}: " + tr("bar.what_was_added_to_has_changed", conf=conf, backup=e['backup']))
            left += 1
            continue
        with open(conf, "w") as f:                  # in place: a watcher on the file keeps it
            f.write(new)
        written.append(conf)
        print(f"  {said(e['what'])}: " + (tr("bar.taken_out_of", conf=conf) if e["kind"] == "appended" else tr("bar.back_as_it_was_in", conf=conf)))
    settle_hyprland(written)
    d.rename(d.with_name(d.name + ".undone"))
    print("\n" + tr("bar.done") + (" " + tr("bar.left_as_they_are_see_above", left=left) if left else "") + " " + tr("bar.the_copies_from_before_are_in", undone=f"{d}.undone"))
    return 0

# the browsers the autoconfig goes into: themeApps name → (install folder, title). Not LibreWolf: it
# has an autoconfig of its own (a browser takes one), so it gets a new theme at its next start.
AUTOCONFIG_BROWSERS = {"firefox": (Path("/usr/lib/firefox"), "Firefox"),          # Arch's firefox
                       "zen": (Path("/opt/zen-browser-bin"), "Zen"),              # the AUR's zen-browser-bin
                       "floorp": (Path("/usr/lib/floorp"), "Floorp"),             # the AUR's floorp-bin
                       "waterfox": (Path("/opt/waterfox"), "Waterfox")}           # the AUR's waterfox-bin
AUTOCONFIG = HERE / "theming/apps/autoconfig"
# where autoconfig/install.sh puts each file (root's copies)
AUTOCONFIG_INSTALLED = {"ostrobar.cfg": Path("/usr/local/share/ostrobar-autoconfig/ostrobar.cfg"),
                        "autoconfig.js": Path("/usr/local/share/ostrobar-autoconfig/autoconfig.js"),
                        "put-in.sh": Path("/usr/local/share/ostrobar-autoconfig/put-in.sh"),
                        "ostrobar-autoconfig.hook": Path("/etc/pacman.d/hooks/ostrobar-autoconfig.hook")}
OLD_AUTOCONFIG = [Path("/usr/local/share/ostrobar-zen"), Path("/etc/pacman.d/hooks/ostrobar-zen.hook")]   # Zen-only, before


def profiles_in(xdg, old):
    """Like theming/apply.py's: the XDG folder (under ~/.config) when it has a profiles.ini, else ~/<old>."""
    new = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / xdg
    return new if (new / "profiles.ini").exists() else Path.home() / old


def mozilla_apps(config, dry, only=None):
    """The Firefox-based apps take the theme through their profile (theming/apply.py links it in),
    which they make at their first start; the browsers' colours change live only with the autoconfig,
    which only root can put into their folders: explained, and run with sudo when you say so (only
    for a browser that's on, installed, and among only, if given)."""
    for app, base, title, cmd in (("firefox", profiles_in("mozilla/firefox", ".mozilla/firefox"), "Firefox", "firefox"),
                                  ("librewolf", profiles_in("librewolf/librewolf", ".librewolf"), "LibreWolf", "librewolf"),
                                  ("floorp", profiles_in("floorp", ".floorp"), "Floorp", "floorp"),
                                  ("waterfox", profiles_in("waterfox", ".waterfox"), "Waterfox", "waterfox"),
                                  ("zen", profiles_in("zen", ".zen"), "Zen", "zen-browser"),
                                  ("thunderbird", profiles_in("thunderbird", ".thunderbird"), "Thunderbird", "thunderbird")):
        if not theme_app_on(config, app, only) or not shutil.which(cmd):
            continue
        if not (base / "profiles.ini").exists():
            print("\n" + tr("bar.hasn_t_been_started_yet_start", title=title))
            print(tr("bar.next_start_or_theme_switch_then", title=title))
    browsers = [(d, t) for app, (d, t) in AUTOCONFIG_BROWSERS.items()
                if theme_app_on(config, app, only) and (d / "defaults/pref").is_dir()]
    if not browsers:
        return
    def same(name, installed):
        try:
            return installed.read_bytes() == (AUTOCONFIG / name).read_bytes()
        except OSError:
            return False
    def put_in(d):
        return all((d / f).exists() for f in ("ostrobar.cfg", "defaults/pref/ostrobar-autoconfig.js"))
    current = all(same(n, p) for n, p in AUTOCONFIG_INSTALLED.items())
    names = tr("bar.and").join(t for _, t in browsers)
    if current and all(put_in(d) for d, _ in browsers):
        print("\n  ✓ " + tr("bar.live_colours_ostrobar_s_autoconfig_is", names=names))
        return
    one = len(browsers) == 1
    # what's there now, in words
    if any(p.exists() for p in OLD_AUTOCONFIG):
        now = tr("bar.the_one_installed_now_is_an")
    elif any(p.exists() for p in AUTOCONFIG_INSTALLED.values()):
        now = (tr("bar.an_earlier_version_of_it_is")
               if not current else tr("bar.it_s_installed_but_not_in", bar=tr("bar.and").join(t for d, t in browsers if not put_in(d))))
    else:
        now = ""
    print("\n" + bold(tr("bar.live", names=names)) + ": " + (tr("bar.without_more_takes_a_new_theme", names=names) if one
                                                    else tr("bar.without_more_take_a_new_theme", names=names)))
    print(tr("bar.ostrobar_s_autoconfig_theming_apps_autoconfig", names=names))
    print(tr("bar.the_bar_s_colour_file_again") if one
          else tr("bar.the_bar_s_colour_file_again_2"))
    print(tr("bar.which_only_root_can_change_with", folders=', '.join(str(d) for d, _ in browsers)))
    print(tr("bar.after_every_upgrade_all_it_does"))
    if now:
        print(now)
    script = AUTOCONFIG / "install.sh"
    if ask(tr("bar.install_it_now_sudo_asks_for"), default=False):
        if run(["sudo", str(script)], dry):
            print("  " + tr("bar.restart_2", names=names))
    else:
        print("  " + tr("bar.later", script=f"sudo {script}"))


def other_notifier(config, dry):
    """The bar is the notification daemon: another one (mako, dunst, swaync …) can't share that.
    Without the notification pill (on a bar or as a background service) the other one is yours: fine."""
    if "notification" not in needs.used_pills(config):
        return
    bus = ["busctl", "--user", "call", "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus"]
    if not shutil.which("busctl"):
        return
    r = subprocess.run(bus + ["GetConnectionUnixProcessID", "s", "org.freedesktop.Notifications"], capture_output=True, text=True)
    if r.returncode != 0 or not r.stdout.split()[1:]:
        return                                      # nobody handles notifications now: fine
    pid = r.stdout.split()[1]
    try:
        name = Path(f"/proc/{pid}/comm").read_text().strip()
    except OSError:
        return
    if name in ("qs", "quickshell"):
        return
    print("\n" + tr("bar.handles_notifications_now_process_ostrobar_does", bold=bold(name), pid=pid))
    print(tr("bar.program_can_take_out_of_your", name=name))
    print(tr("bar.service_or_the_bar_s_notifications", name=f"systemctl --user disable --now {name}"))
    if ask(tr("bar.stop_now", name=name), default=False):
        run(["kill", pid], dry)


# bars and shells that would sit where ostrobar does (their program names)
OTHER_BARS = ("waybar", "polybar", "eww", "ags", "hyprpanel", "nwg-panel", "yambar", "ironbar", "sfwbar",
              "gBar", "tint2", "lemonbar")


def hypr_config():
    """Hyprland's config, or None. Hyprland 0.57 reads only hyprland.lua (hyprland.conf is gone)."""
    conf = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "hypr/hyprland.lua"
    return conf if conf.exists() else None


def other_bars(dry):
    """Another bar (waybar …) or Quickshell shell running, started at login, or as a service: two bars
    on one edge. Each is pointed out, with an offer to stop it (no by default)."""
    running = {}
    for proc in Path("/proc").iterdir():
        if not proc.name.isdigit():
            continue
        try:
            argv = (proc / "cmdline").read_bytes().split(b"\0")
        except OSError:
            continue
        # the program, or the script a runtime runs (ags and HyprPanel run under gjs)
        names = {Path(a.decode(errors="replace")).name for a in argv[:2] if a}
        for bar in OTHER_BARS:
            if bar in names or bar.lower() in {n.lower() for n in names}:
                running.setdefault(bar, proc.name)
    for bar, pid in sorted(running.items()):
        print("\n" + tr("bar.is_running_process_a_bar_of", bold=bold(bar), pid=pid))
        if ask(tr("bar.stop_now", name=bar), default=False):
            run(["kill", pid], dry)

    if shutil.which("qs"):
        listing = subprocess.run(["qs", "list", "--all"], capture_output=True, text=True).stdout
        mine = {str(TARGET / "shell.qml"), str(HERE / "shell.qml")}
        for path in sorted({l.split(":", 1)[1].strip() for l in listing.splitlines() if l.strip().startswith("Config path:")} - mine):
            print("\n" + tr("bar.another_quickshell_shell_is_running_if", path=path))

    for bar in OTHER_BARS:
        unit = f"{bar}.service"
        if subprocess.run(["systemctl", "--user", "is-enabled", unit], capture_output=True, text=True).stdout.strip() == "enabled":
            print("\n" + tr("bar.is_started_at_login_as_a", bold=bold(bar), unit=unit))
            if ask(tr("bar.switch_that_off", unit=f"systemctl --user disable --now {unit}"), default=False):
                run(["systemctl", "--user", "disable", "--now", unit], dry)

    conf = hypr_config()
    if conf is None:
        return
    text = conf.read_text()
    starts = re.compile(r"^\s*hl\.exec_cmd\(", re.I)
    found = [(i, line) for i, line in enumerate(text.splitlines()) if starts.search(line)
             and any(re.search(rf"\b{re.escape(b)}\b", line, re.I) for b in OTHER_BARS)]
    if not found:
        return
    print("\n" + tr("bar.starts_another_bar_at_login", name=conf.name))
    lines = text.splitlines(keepends=True)
    mark = "-- "
    pairs = []
    for i, _ in found:
        line = lines[i]                             # with its line ending
        print(f"  {bold('- ' + line.rstrip())}")
        indent = len(line) - len(line.lstrip())
        lines[i] = line[:indent] + mark + line[indent:]
        pairs.append([line, lines[i]])
        print(f"  {bold('+ ' + lines[i].rstrip())}")
    if dry:
        print(tr("bar.dry_run_not_written"))
        return
    if not ask(tr("bar.comment_it_out_it_s_kept"), default=False):
        print(tr("bar.left_as_it_is"))
        return
    replace_lines(conf, text, "".join(lines), pairs, tr("bar.another_bar_at_login_commented_out"))


def autostart(dry):
    """Starting the bar at every login: a line in Hyprland's config, added when you say so (backed up first)."""
    if os.environ.get("OSTROBAR_WM", "hyprland") != "hyprland":
        return
    conf = hypr_config()
    hypr = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "hypr"
    home_target = "~/" + str(TARGET.relative_to(Path.home())) if TARGET.is_relative_to(Path.home()) else str(TARGET)
    if conf is None:
        print("\n" + tr("bar.no_hyprland_config_found_in_to", hypr=hypr, home_target=f"qs -p {home_target}"))
        return
    text = conf.read_text()
    # `qs -p <the bar>` on a line that doesn't call it (ipc: the launcher on Super+R, media keys)
    starts = re.compile(rf"qs\s+(-p|--path)\s+({re.escape(home_target)}|{re.escape(str(TARGET))})/?[\"'\s)](?![^\n]*\bipc\b)")
    if any(starts.search(line) for line in text.splitlines() if not line.lstrip().startswith("--")):
        print("\n" + tr("bar.starts_the_bar_at_login_already", name=conf.name))
        return
    block = (f'\n-- ostrobar, the bar: started at login (added by ostrobar\'s installer)\n'
             f'hl.on("hyprland.start", function ()\n    hl.exec_cmd("qs -p {home_target}")\nend)\n')
    print("\n" + tr("bar.to_start_the_bar_at_every", conf=conf))
    for line in block.strip("\n").splitlines():
        print("  " + bold("+ " + line))
    if dry:
        print(tr("bar.dry_run_not_written"))
        return
    if not ask(tr("bar.add_it")):
        print(tr("bar.left_as_it_is"))
        return
    append_to(conf, block, tr("bar.the_bar_at_login"))


# ── the bar asks about an app installed later (elements/Installs.qml): --apps --status lists the ones
# that are on in themeApps, installed, and new: not in KNOWN_APPS yet. The first time (no file) every
# one installed counts as known, so only later installs are asked about. An app hooked up already is
# known too. "known" is added to when you set one up (--apps <app>) or leave it out (--apps-off).

KNOWN_APPS = STATE / "apps.json"
# the apps the bar watches for: themeApps name → (command, name, (its files, the line that hooks it
# up) or None when the bar themes it by itself). The markers are the ones hook_apps looks for.
WATCHED_APPS = {
    "kitty": ("kitty", "kitty", ([CONFIG / "kitty/kitty.conf"], "ostrobar/theme/kitty.conf")),
    "mpv": ("mpv", "mpv", ([CONFIG / "mpv/mpv.conf"], "ostrobar/theme/mpv.conf")),
    "swayimg": ("swayimg", "swayimg", ([CONFIG / "swayimg/init.lua"], "ostrobar/theme/swayimg.lua")),
    "qutebrowser": ("qutebrowser", "qutebrowser", ([CONFIG / "qutebrowser/config.py"], "ostrobar/theme/qutebrowser.py")),
    "cava": ("cava", "cava", ([CONFIG / "cava/config"], "theme = 'ostrobar'")),
    "fastfetch": ("fastfetch", "fastfetch", ([CONFIG / "fastfetch/config.jsonc"], "ostrobar/theme/fastfetch")),
    "nvim": ("nvim", "Neovim", ([CONFIG / "nvim/init.lua"], "ostrobar/theme/nvim.lua")),
    "starship": ("starship", "starship", ([Path.home() / f for f in (".bash_profile", ".bashrc", ".profile", ".zshrc", ".zprofile")]
                                          + [CONFIG / "fish/config.fish"], "ostrobar/theme/starship.toml")),
    **{app: (cmd, title, None) for app, (cmd, title) in BY_ITSELF.items() if cmd},
}


# the program that shows an app is installed (on PATH): every app the bar watches, and a few more;
# an app not here (gtk, hyprland) always counts as there
APP_COMMANDS = {**{app: cmd for app, (cmd, _, _) in WATCHED_APPS.items()},
                "hyprlock": "hyprlock", "wallpaper": "hyprpaper", "qt": "qt5ct", "sddm": "sddm"}


def app_installed(app):
    """Its command on the PATH; an app without one (gtk): its packages, as the app menu checks them."""
    cmd = APP_COMMANDS.get(app)
    if cmd is not None:
        return shutil.which(cmd) is not None
    pkgs = parse(HERE / "dependencies.json").get("themeApps", {}).get(app, [])
    return not needs.missing_packages({p: [] for p in pkgs})


def own_theme_apps(text):
    """themeApps in your own config (not the defaults), as { app: True/False }."""
    try:
        apps = configtext.loads(text).get("themeApps", {})
    except ValueError:
        return {}
    return {a: True for a in apps} if isinstance(apps, list) else dict(apps)


def with_theme_apps(text, changes):
    """Your config with these themeApps choices, each entry changed on its own (the rest of the file
    stays as it is): it lists only the apps there are (one that's off and not installed is left out,
    the default then; one chosen to be installed stays)."""
    own = own_theme_apps(text)
    try:
        as_list = isinstance(configtext.loads(text).get("themeApps"), list)
    except ValueError:
        as_list = False
    if as_list:                                 # the older form, a list: written anew as an object
        apps = {**own, **changes}
        keep = {a: v for a, v in apps.items() if app_installed(a) or (v is True and a in changes)}
        return set_key(text, "themeApps", apps_text(keep) if keep else "{}")
    new = text
    for a, v in changes.items():
        if not app_installed(a) and v is not True:
            if a in own:
                new = configtext.set_member(new, "themeApps", a, None)
        elif own.get(a) != v or a not in own:
            new = configtext.set_member(new, "themeApps", a, v)
    for a in own:                               # in yours, but not installed (any more)
        if a not in changes and not app_installed(a):
            new = configtext.set_member(new, "themeApps", a, None)
    return new


def watch_state():
    try:
        return json.loads(KNOWN_APPS.read_text())
    except (OSError, ValueError):
        return None


def save_watch_state(state):
    KNOWN_APPS.parent.mkdir(parents=True, exist_ok=True)
    KNOWN_APPS.write_text(json.dumps(state, sort_keys=True) + "\n")


def known_apps():
    state = watch_state()
    return None if state is None else set(state.get("known", []))


def add_known(apps, drop=()):
    state = watch_state() or {}
    have = set(state.get("known", []))
    new = (have | set(apps)) - set(drop)
    if new != have or "known" not in state:
        save_watch_state({**state, "known": sorted(new)})


def pills_missing(config):
    """{ pill: [packages it needs that aren't installed] } for the pills on the bar."""
    need = {}
    for pill in needs.used_pills(config):
        for p in needs.pill_config(pill).get("dependencies", []):
            need.setdefault(p, []).append(pill)
    missing = needs.missing_packages(need) or {}
    out = {}
    for pkg, pills in missing.items():
        for pill in pills:
            out.setdefault(pill, []).append(pkg)
    return {pill: sorted(pkgs) for pill, pkgs in out.items()}


def apps_status(tidy=False):
    """What changed since the bar last looked: { new: [{app, title, line}] (on, installed, not known:
    the bar asks), gone: [title] (taken out of your themeApps, with tidy: their program is gone),
    pills: [{pill, packages}] (on the bar, a package they need gone; not the ones you keep) }."""
    text = configtext.read()
    config = configtext.merged(text)
    first = watch_state() is None
    gone = []
    if tidy:
        own = own_theme_apps(text)
        gone = [a for a in own if not app_installed(a)]
        if gone:
            configtext.write(text, with_theme_apps(text, {}), False, lambda q: True, show=lambda *_: None)
            add_known([], drop=gone)          # back again later: asked again
            config = configtext.merged(configtext.read())
    installed = {}
    for app, (cmd, title, hook) in WATCHED_APPS.items():
        if theme_app_on(config, app) and shutil.which(cmd):
            files, marker = hook or ([], None)
            hooked = hook is None or any(f.exists() and marker in f.read_text(errors="replace") for f in files)
            installed[app] = (title, hook is not None, hooked)
    missing = pills_missing(config)
    titles = {app: title for app, (_, title, _) in WATCHED_APPS.items()}
    if first:                               # the first time: what's there now is known, kept
        save_watch_state({"known": sorted(installed), "keepPills": missing})
        return {"new": [], "gone": [titles.get(a, a) for a in gone], "pills": []}
    add_known(a for a, (_, line, hooked) in installed.items() if line and hooked)
    # a known app that's gone (on by the defaults alone too, so not in "gone"): back again later, asked again
    add_known([], drop=[a for a, (cmd, _, _) in WATCHED_APPS.items() if not shutil.which(cmd)])
    state = watch_state()
    known = set(state.get("known", []))
    # a pill you keep stays kept while the same packages are missing; whole again, it's forgotten
    keep = {p: pk for p, pk in state.get("keepPills", {}).items() if missing.get(p) == pk}
    if keep != state.get("keepPills", {}):
        save_watch_state({**state, "keepPills": keep})
    return {"new": [{"app": a, "title": t, "line": line} for a, (t, line, hooked) in installed.items()
                    if a not in known and not (line and hooked)],
            "gone": [titles.get(a, a) for a in gone],
            "pills": [{"pill": p, "packages": pk} for p, pk in sorted(missing.items()) if keep.get(p) != pk]}


def apps_off(names, dry):
    """--apps-off: these apps keep their own colours (themeApps false), and the bar asks no more."""
    text = own_config_ok(configtext.read(), dry)
    if text is None:
        return 1
    known = parse(HERE / "dependencies.json").get("themeApps", {})
    configtext.write(text, with_theme_apps(text, {n: False for n in names if n in known}), dry, lambda q: True)
    if not dry:
        add_known(names)
    return 0


def pills_remove(names, dry):
    """--pills-remove: these pills off the bar ("bar" and "monitors") and out of the background
    services, whatever the reason (the bell's "take the pill off": another notification daemon kept)."""
    text = own_config_ok(configtext.read(), dry)
    if text is None:
        return 1
    config = configtext.merged(text)
    on_bar = needs.names_in([config.get("bar"), config.get("monitors")], set(names))
    if on_bar:
        if pills_off(sorted(on_bar), dry, missing_only=False):
            return 1
    if set(names) & set(needs.service_pills(config)):
        return services_off(names, dry)
    if not on_bar:
        print(tr("bar.nothing_to_change"))
    return 0


def pills_off(names, dry, missing_only=True):
    """--pills-off: these pills off the bar (a package they need is gone). Your config is copied first.
    missing_only False: these whatever the reason (pills_remove)."""
    text = own_config_ok(configtext.read(), dry)
    if text is None:
        return 1
    PILLS.update(pill_names())
    config = configtext.merged(text)
    # only the ones still missing a package (an old notification's button may come late)
    if missing_only:
        names = [n for n in names if n in pills_missing(config)]
    if not names:
        print(tr("bar.nothing_to_take_off_their_packages"))
        return 0
    if configtext.find_key(text, "bar") is None:    # the bar's rows are the defaults': yours now, then less
        default = needs.DEFAULT_CONFIG.read_text()
        span = configtext.find_key(default, "bar")
        text_with = set_key(text, "bar", default[span[0]:span[1]])
    else:
        text_with = text
    configtext.write(text, configtext.remove_pills(text_with, names), dry, lambda q: True)
    return 0


def services_add(names, dry):
    """--services-add: these pills' services kept without them on the bar (config.json "services"):
    fetched if this install doesn't hold them, their packages, their set-up."""
    print(bold(tr("bar.ostrobar_adding_the_background_services_of", pills=", ".join(names))) + (dim("  " + tr("bar.dry_run_nothing_is_changed")) if dry else ""))
    unknown = [n for n in names if n not in needs.known_pills()]
    if unknown:
        print(tr("bar.there_s_no_pill", pills=", ".join(unknown)))
        return 1
    idle = [n for n in names if not needs.service_of(n).get("gives")]
    if idle:
        print(tr("bar.has_no_background_services", pills=", ".join(idle)))
        return 1
    for n in names:
        print("  " + bold(n) + "  " + pill_config_text(n, "gives", needs.service_of(n)["gives"]))
    heading(1, tr("bar.downloading_2"))
    if fetch_pills(names, dry):
        return 1
    heading(2, tr("bar.your_config", config_path=configtext.config_path()))
    text = own_config_ok(configtext.read(), dry)
    if text is None:
        return 1
    config = configtext.merged(text)
    have = needs.service_pills(config)
    entries = services_entries(config, have + [n for n in names if n not in have])
    if entries != needs.service_entries(config):
        # (its extras are what it does then: turned on with it)
        new = set_key(text, "services", "[" + ", ".join(inline(e) for e in entries) + "]")
        new = set_key(new, "extras", extras_text(config, {x: True for n in names for x in needs.extras_of(n)}))
        configtext.write(text, new, dry, lambda q: True)
    else:
        print(tr("bar.nothing_to_change"))
    heading(3, tr("bar.packages"))
    need = {p: [f"pill {n}"] for n in names for p in pill_config(n).get("dependencies", [])}
    missing = needs.missing_packages(need) if need else {}
    if missing is None:
        print(tr("bar.no_pacman_here_the_names_are"), ", ".join(sorted(need)))
    elif not missing:
        print(tr("bar.all_packages_are_installed", count=len(need)))
    else:
        install_packages(missing, dry)
    step_setup(names, dry, number=4)
    return 0


def services_off(names, dry):
    """--services-off: these pills' services no longer kept without them (their folders go at the next
    start of the bar, unless they're on it)."""
    text = own_config_ok(configtext.read(), dry)
    if text is None:
        return 1
    config = configtext.merged(text)
    entries = services_entries(config, [n for n in needs.service_pills(config) if n not in names])
    if entries == needs.service_entries(config):
        print(tr("bar.nothing_to_change"))
        return 0
    configtext.write(text, set_key(text, "services", "[" + ", ".join(inline(e) for e in entries) + "]"), dry, lambda q: True)
    return 0


def sparse():
    """This install holds only some pills (a sparse checkout: elements/Pillset.qml)."""
    r = subprocess.run(["git", "-C", str(HERE), "config", "--bool", "core.sparseCheckout"], capture_output=True, text=True)
    return r.stdout.strip() == "true"


def pills_add(names, row, dry, bar="main", monitor=None, mode=None):
    """--pills-add (Settings → Pills → Add): these pills fetched if this install doesn't hold them
    (a sparse checkout: git fetches their files, so it needs the network), put at the end of a row
    of the bar ("left", "center", "right"), their packages installed when you say so, and their
    set-up run. The bar sees the new folder and reloads with it (elements/scripts/pillset.py)."""
    print(bold(tr("bar.ostrobar_adding", pills=", ".join(names))) + (dim("  " + tr("bar.dry_run_nothing_is_changed")) if dry else ""))
    catalog = parse(HERE / "pills" / "catalog.json")
    unknown = [n for n in names if n not in catalog and not (HERE / "pills" / n).is_dir()]
    if unknown:
        print(tr("bar.there_s_no_pill", pills=", ".join(unknown)))
        return 1
    try:                                    # a place that can't take it: said before anything is fetched
        configtext.add_pill(configtext.read(), names[0], row, bar=bar, monitor=monitor, mode=mode)
    except ValueError as e:
        print(bold(str(e)))
        return 1
    # 1. its files
    heading(1, tr("bar.downloading_2"))
    absent = [n for n in names if not (HERE / "pills" / n).is_dir()]
    if not absent:
        print(tr("bar.already_here"))
    elif not sparse():
        print(tr("bar.this_install_has_no_folder_for", pills=", ".join(absent)))
        return 1
    elif not run(["git", "-C", str(HERE), "sparse-checkout", "add", *[f"pills/{n}" for n in absent]], dry):
        print(bold(tr("bar.couldn_t_download_it_is_the")))
        return 1
    # 2. on the bar
    heading(2, tr("bar.on_the_bar_3"))
    text = own_config_ok(configtext.read(), dry)
    if text is None:
        return 1
    PILLS.update(pill_names() + names)
    config = configtext.merged(text)
    # already on that bar (the same monitor's or mode's): not twice
    node = (((config.get("modes") or {}).get(mode) or {}).get("bar") if mode
            else (config.get("monitors") or {}).get(monitor) if monitor else config.get("bar"))
    on = needs.names_in(node, set(names)) if isinstance(node, dict) else set()
    new = text
    try:
        for n in names:
            if n in on:
                print(tr("bar.is_on_that_bar_already", n=n))
            else:
                new = configtext.add_pill(new, n, row, bar=bar, monitor=monitor, mode=mode)
    except ValueError as e:
        print(bold(str(e)))
        return 1
    if new != text:
        configtext.write(text, new, dry, lambda q: True)
    # 3. its packages, 4. its set-up
    heading(3, tr("bar.packages"))
    need = {p: [f"pill {n}"] for n in names for p in pill_config(n).get("dependencies", [])}
    missing = needs.missing_packages(need) if need else {}
    if missing is None:
        print(tr("bar.no_pacman_here_the_names_are"), ", ".join(sorted(need)))
    elif not missing:
        print(tr("bar.all_packages_are_installed", count=len(need)))
    else:
        install_packages(missing, dry)
    step_setup(names, dry, number=4)
    if not dry:
        subprocess.run(["python3", "-I", str(HERE / "elements/scripts/pillset.py")], capture_output=True)
    return 0


def packages_remove(pkgs, dry):
    """--packages-remove: packages the installer put there for pills that are gone (the bar asks when it
    takes those pills away), removed with pacman after you say yes; only ones the log has (needs.PACKAGE_LOG)."""
    log = needs.installed_by_us()
    pkgs = [p for p in pkgs if p in log]
    if not pkgs:
        print(tr("bar.nothing_to_remove_the_installer_didn"))
        return 0
    print(bold(tr("bar.ostrobar_packages_the_removed_pills_needed")))
    for p in pkgs:
        print(f"  {p:24} {dim(tr('bar.for', who=', '.join(tr_who(w) for w in log[p])))}")
    if not (dry or ask("\n" + tr("bar.remove_the_with_pacman_asks_for", count=len(pkgs)), default=False)):
        return 0
    if not run(["sudo", "pacman", "-R", *pkgs], dry):
        print(bold(tr("bar.pacman_removed_nothing_an_error_one")))
        return 1
    if not dry:
        packages_keep(pkgs)                 # out of the log: gone
    return 0


def packages_keep(pkgs):
    """--packages-keep: these stay installed and leave the log (yours now: never asked about again)."""
    log = needs.installed_by_us()
    for p in pkgs:
        log.pop(p, None)
    needs.PACKAGE_LOG.parent.mkdir(parents=True, exist_ok=True)
    needs.PACKAGE_LOG.write_text(json.dumps(log, indent=1, ensure_ascii=False))
    return 0


def pills_keep(names):
    """--pills-keep: the bar asks no more about these pills while the same packages are missing."""
    state = watch_state() or {}
    missing = pills_missing(configtext.merged(configtext.read()))
    keep = {**state.get("keepPills", {}), **{n: missing[n] for n in names if n in missing}}
    save_watch_state({**state, "keepPills": keep})
    return 0


def apps_only(names, dry):
    """--apps: only the theme's apps: the ones named (turned on if they're off), or a choice of all of
    them; your config updated if that changes, then each one hooked up (a line in its config, the
    browsers' autoconfig), and the bar asked to write the theme files again. Nothing else."""
    print(bold(tr("bar.ostrobar_the_apps_that_follow_the")) + (dim("  " + tr("bar.dry_run_nothing_is_changed")) if dry else ""))
    text = own_config_ok(configtext.read(), dry)
    if text is None:
        return 1
    config = configtext.merged(text)
    known = parse(HERE / "dependencies.json").get("themeApps", {})
    unknown = [n for n in names if n not in known]
    if unknown:
        print(tr("bar.not_an_app_the_theme_reaches", apps=', '.join(unknown), known=', '.join(known)))
        return 2
    now = {app: theme_app_on(config, app) for app in known}
    wanted = {**now, **{n: True for n in names}} if names else choose_apps(config, own_theme_apps(text))
    new = with_theme_apps(text, {a: v for a, v in wanted.items() if v != now[a] or a in names})
    if new != text:
        print()
        text = configtext.write(text, new, dry, lambda q: ask("\n" + q))
        config = configtext.merged(text)
    # hooked up: the ones named, else the ones just switched on (else every one that's on)
    only = set(names) or {a for a, on in wanted.items() if on and not now[a]} or {a for a, on in wanted.items() if on}
    need = {}
    for a in sorted(only):
        for p in known[a]:
            need.setdefault(p, []).append(f"themeApps {a}")
    missing = needs.missing_packages(need)
    if missing:
        print("\n" + tr("bar.not_installed_yet"))
        install_packages(missing, dry)
    hook_apps(config, [], dry, only=only)
    mozilla_apps(config, dry, only=only)
    if "sddm" in names:                         # the login screen: its theme installed with sudo
        login_screen(config, dry)
    if not dry:
        add_known(a for a in only if a in WATCHED_APPS)
    if not dry and shutil.which("qs") and str(TARGET / "shell.qml") in \
            subprocess.run(["qs", "list", "--all"], capture_output=True, text=True).stdout:
        subprocess.run(["qs", "-p", str(TARGET), "ipc", "call", "theme", "apply"], capture_output=True)
        print("\n" + tr("bar.the_bar_has_written_the_theme"))
    return 0


SDDM_STATE_CONF = Path("/var/lib/ostrobar-sddm/theme.conf.user")


def login_dm_ok():
    """The login screen is SDDM, or there's none (ostrobar's can be it): not GDM, LightDM …"""
    dm = dm_now() if Path("/etc/systemd/system/display-manager.service").exists() else ""
    return dm in ("", "sddm")


# the names of the apps the bar themes that aren't programs of their own
OTHER_TITLES = {"hyprland": "Hyprland", "qt": "bar.qt_apps_title", "hyprlock": "bar.hyprlock_title",
                "wallpaper": "bar.wallpaper_title", "sddm": "bar.sddm_title"}       # (tr: a key, or a name as it is)


def apps_list():
    """The apps that can follow the theme and are installed (⚙ All settings → Apps), in
    dependencies.json's order: [{ app, title, on, line, hooked, file }] (line: it reads the theme through a
    line in its own config; hooked: that line is there; file: that config, "~/…", "" for none)."""
    config = configtext.merged(configtext.read())
    deps = parse(HERE / "dependencies.json").get("themeApps", {})
    out = []
    for app in deps:
        if not app_installed(app):
            continue
        cmd_title_hook = WATCHED_APPS.get(app)
        title = cmd_title_hook[1] if cmd_title_hook else BY_ITSELF.get(app, (None, None))[1] or OTHER_TITLES.get(app, app)
        hook = cmd_title_hook[2] if cmd_title_hook else None
        files, marker = hook or ([], None)
        hooked = hook is None or any(f.exists() and marker in f.read_text(errors="replace") for f in files)
        line = hook is not None
        if app == "sddm":                       # the login screen: ostrobar's SDDM theme installed (sudo)
            line, hooked = True, (SDDM_STATE_CONF.exists() and login_dm_ok())
        # on: on in themeApps and actually reached (an app without its line, or SDDM without the
        # theme, counts as off: turning it on sets it up)
        file = str(files[0]).replace(str(Path.home()), "~", 1) if files else ""
        out.append({"app": app, "title": tr(title), "on": theme_app_on(config, app) and hooked, "line": line, "hooked": hooked, "file": file})
    return out


def main():
    ap = argparse.ArgumentParser(description="ostrobar's install helper")
    ap.add_argument("--dry-run", action="store_true", help="ask everything, change nothing")
    ap.add_argument("--undo", action="store_true", help="take back what a run changed in your files")
    ap.add_argument("--apps", nargs="*", metavar="APP",
                    help="only the apps that follow the theme: these (e.g. qutebrowser), or choose")
    ap.add_argument("--status", action="store_true",
                    help="with --apps: the apps installed lately that the theme doesn't reach yet, as JSON; "
                         "with --access: the aids set up")
    ap.add_argument("--list", action="store_true",
                    help="with --apps: the installed apps that can follow the theme, as JSON")
    ap.add_argument("--tidy", action="store_true",
                    help="with --apps --status: apps whose program is gone are taken out of your config")
    ap.add_argument("--access", action="store_true",
                    help="only the accessibility aids (with --status: the ones set up, as JSON)")
    ap.add_argument("--capture", action="store_true",
                    help="only the capture plugin: what the bar leaves out of captures isn't painted black")
    ap.add_argument("--apps-off", nargs="+", metavar="APP", help="these apps keep their own colours")
    ap.add_argument("--pills-off", nargs="+", metavar="PILL", help="these pills off the bar (a package they need is gone)")
    ap.add_argument("--pills-remove", nargs="+", metavar="PILL", help="these pills off the bar and out of the background services")
    ap.add_argument("--pills-add", nargs="+", metavar="PILL",
                    help="these pills onto the bar (fetched first if this install doesn't hold them), with their packages")
    ap.add_argument("--services-add", nargs="+", metavar="PILL",
                    help="these pills' services kept without them on the bar (config.json \"services\"), with their packages")
    ap.add_argument("--services-off", nargs="+", metavar="PILL", help="these pills' services no longer kept without them")
    ap.add_argument("--row", choices=list(configtext.ROWS + configtext.SIDE_ROWS), default=None,
                    help="with --pills-add: which row (default right; on a side bar: top, middle, bottom; default bottom)")
    ap.add_argument("--bar", choices=list(configtext.BARS), default="main",
                    help="with --pills-add: the main rows, an edge's own (top, bottom) or a side bar's")
    ap.add_argument("--monitor", metavar="NAME", help="with --pills-add: that monitor's own rows")
    ap.add_argument("--mode", metavar="NAME", help="with --pills-add: that mode's bar (game, …)")
    ap.add_argument("--packages-remove", nargs="+", metavar="PKG",
                    help="packages the installer put there for pills that are gone: removed, when you say yes")
    ap.add_argument("--packages-keep", nargs="+", metavar="PKG",
                    help="these packages stay, and the bar asks no more about them")
    ap.add_argument("--slim", action="store_true",
                    help="this install keeps only the core and the pills your config uses (git sparse checkout)")
    ap.add_argument("--full", action="store_true", help="every folder again (the opposite of --slim)")
    ap.add_argument("--docs", action="store_true", help="a slim install with the docs")
    ap.add_argument("--dev", action="store_true", help="a slim install with the docs, the tests and devtools")
    ap.add_argument("--no-docs", action="store_true", help="the docs out of a slim install again")
    ap.add_argument("--no-dev", action="store_true", help="the tests and devtools (and docs) out again")
    ap.add_argument("--places", action="store_true",
                    help="every bar a pill can go on (main, edges, side bars, monitors, modes), as JSON")
    ap.add_argument("--pills-keep", nargs="+", metavar="PILL",
                    help="the bar asks no more about these pills while the same packages are missing")
    args = ap.parse_args()
    # a question alone is no install: --list and --status answer only with what they go with (alone,
    # they used to fall through to a whole run that changed things)
    if args.list and args.apps is None:
        print(tr("bar.list_goes_with_apps"), file=sys.stderr)
        return 2
    if args.status and args.apps is None and not args.access:
        print(tr("bar.status_goes_with_apps_or_access"), file=sys.stderr)
        return 2
    # (the same for what only goes with another: --tidy with --apps --status, a row with --pills-add)
    if args.tidy and not (args.apps is not None and args.status):
        print(tr("bar.goes_with", option="--tidy", **{"with": "--apps --status"}, example="./install.sh --apps --status --tidy"), file=sys.stderr)
        return 2
    for opt, given in (("--row", args.row), ("--monitor", args.monitor), ("--mode", args.mode)):
        if given and not args.pills_add:
            print(tr("bar.goes_with", option=opt, **{"with": "--pills-add"}, example=f"./install.sh --pills-add weather {opt} {given}"), file=sys.stderr)
            return 2
    if args.undo:
        return undo()
    dry = args.dry_run
    if args.apps_off:
        return apps_off(args.apps_off, dry)
    if args.pills_off:
        return pills_off(args.pills_off, dry)
    if args.pills_remove:
        return pills_remove(args.pills_remove, dry)
    if args.pills_keep:
        return pills_keep(args.pills_keep)
    if args.packages_remove:
        return packages_remove(args.packages_remove, dry)
    if args.packages_keep:
        return packages_keep(args.packages_keep)
    if args.full:
        return make_full(dry)
    if args.slim:
        return make_slim(dry, args.docs, args.dev)
    if args.docs or args.dev or args.no_docs or args.no_dev:
        return extras([e for e in ("docs", "dev") if getattr(args, e)],
                      [e for e in ("docs", "dev") if getattr(args, "no_" + e)], dry)
    if args.places:
        print(json.dumps(configtext.places(configtext.merged(configtext.read()))))
        return 0
    if args.services_add:
        return services_add(args.services_add, dry)
    if args.services_off:
        return services_off(args.services_off, dry)
    if args.pills_add:
        row = args.row or ("bottom" if args.bar.startswith("side-") else "right")
        return pills_add(args.pills_add, row, dry, args.bar, args.monitor, args.mode)
    if args.apps is not None and args.list:
        print(json.dumps(apps_list(), ensure_ascii=False))
        return 0
    if args.apps is not None and args.status:
        PILLS.update(pill_names())
        print(json.dumps(apps_status(args.tidy)))
        return 0
    if args.apps is not None:
        return apps_only(args.apps, dry)
    if args.access and args.status:
        print(json.dumps(access_status()))
        return 0
    if args.access:
        return access_only(dry)
    if args.capture:
        capture_plugin(configtext.merged(configtext.read()), dry, alone=True)
        return 0

    print(bold(tr("bar.ostrobar_s_install_helper")) + (dim("  " + tr("bar.dry_run_nothing_is_changed")) if dry else ""))
    print(tr("bar.enter_keeps_what_s_there_nothing"))
    if not shutil.which("pacman"):
        print(tr("bar.this_isn_t_arch_linux_the"))
    own_folder(dry)                         # ~/.config/ostrobar: there from the start, apart from the bar
    text = own_config_ok(configtext.read(), dry)   # yours (new and empty if you have none), readable
    if text is None:
        return 1
    config = configtext.merged(text)        # what the bar uses: the defaults with yours over them
    # the pills there listed for the bar, and your own (~/.config/ostrobar/pills) linked in, so they're among the choices
    found = subprocess.run(["python3", "-I", str(HERE / "elements/scripts/pillset.py")] + (["--dry-run"] if dry else []),
                           capture_output=True, text=True).stdout
    try:
        for p in json.loads(found).get("problems", []):
            print(tr("bar.one_of_your_pills", problem=tr(p["text"], **p.get("vars", {}))))
    except ValueError:
        pass
    PILLS.update(pill_names())

    access = step_access(config)
    chosen = step_pills(config)
    services = step_services(config, chosen)
    fetch_pills(chosen + services, dry)     # a slim install: the chosen ones that aren't here yet
    extras = step_extras(config, chosen + services)
    theme_apps, theme, lang, vim, hover = step_look(config, access, chosen, own_theme_apps(text))
    text = step_config(text, config, chosen, theme_apps, theme, lang, vim, hover, access, dry, services, extras)
    config = configtext.merged(text)
    if not dry and keys.path().exists():    # your keys file there already: vim's h / j / k / l in or out
        keys.write(keys.with_vim(keys.synced(keys.path().read_text()), vim))   # (none yet: the bar makes it from the preset)
    step_packages(config, chosen + services, dry, configtext.loads(text), access)
    step_link(dry)
    link_command(dry)
    step_setup(chosen + services, dry)
    step_done(config, chosen, dry, configtext.loads(text), access)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        print("\n" + tr("bar.stopped_what_was_done_stays_done"))
        sys.exit(130)
