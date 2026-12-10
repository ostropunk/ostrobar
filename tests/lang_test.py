#!/usr/bin/env python3
"""The bar's Python scripts all take their text from elements/scripts/lang.py: the pill's own
languages/<code>.json first, then the bar's, English for the rest; no script reads the language
files on its own.

    python3 tests/lang_test.py      (exit 1 on a failure)
"""
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parents[1]
bad = 0


def check(name, ok, detail=""):
    global bad
    print(f"{'ok  ' if ok else 'FAIL'} {name}" + (f": {detail}" if detail and not ok else ""))
    bad += not ok


def run(args, env, **kw):
    return subprocess.run(args, capture_output=True, text=True, timeout=60, env=env, **kw)


with tempfile.TemporaryDirectory() as tmp:
    tmp = Path(tmp)
    base = {"HOME": str(tmp), "PATH": f"{tmp}/bin:/usr/bin:/bin", "XDG_CACHE_HOME": str(tmp / "cache"),
            "XDG_CONFIG_HOME": str(tmp / "config"), "LANG": "C"}

    # the updates pill's notification in the bar's language (its words used to stay English: it read
    # the language files as plain JSON, and they have // comments)
    (tmp / "bin").mkdir()
    (tmp / "bin/checkupdates").write_text("#!/bin/sh\necho 'firefox 1.0-1 -> 2.0-1'\necho 'zsh 5.9-1 -> 5.9-2'\n")
    (tmp / "bin/notify-send").write_text(f"#!/bin/sh\nprintf '%s\\n' \"$@\" > {tmp}/notified\n")
    for f in ("checkupdates", "notify-send"):
        (tmp / "bin" / f).chmod(0o755)
    r = run(["python3", "-I", str(HERE / "pills/updates/scripts/updates.py"), "check", "--helper", "none", "--lang", "sv"], base)
    said = (tmp / "notified").read_text() if (tmp / "notified").exists() else ""
    check("updates: the notification in the bar's language", "2 uppdateringar" in said, said or r.stderr[-300:])

    # a pill's own words win over the bar's, the bar's fill in, English for the rest
    pill = tmp / "mypill"
    (pill / "languages").mkdir(parents=True)
    (pill / "languages/sv.json").write_text('{\n  // a pill of its own\n  "strings": { "Mail": "Brev", "Hello pill": "Hej pill" }\n}\n')
    (pill / "pill.py").write_text(
        f"import sys; sys.path.insert(0, {str(HERE / 'elements/scripts')!r})\n"
        "from lang import tr, n\n"
        "print(tr('Mail')); print(tr('Hello pill')); print(tr('1 update')); print(tr('Not translated %1', 'x'))\n"
        "print(n({'one': 'in %1 minute', 'other': 'in %1 minutes'}, 2.5))\n")
    got = run(["python3", "-I", str(pill / "pill.py")], dict(base, OSTROBAR_LANG="sv")).stdout.splitlines()
    check("a pill's own word wins", got[:1] == ["Brev"], got)
    check("a pill's own word that the bar lacks", got[1:2] == ["Hej pill"], got)
    check("the bar's word where the pill has none", got[2:3] == ["1 uppdatering"], got)
    check("English where none has it", got[3:4] == ["Not translated x"], got)
    check("n: forms and decimal mark", got[4:5] == ["om 2,5 minuter"], got)

    # a Python pill (ostrobar.Pill) the same way
    (pill / "p2.py").write_text(
        f"import sys; sys.path.insert(0, {str(HERE / 'elements/scripts')!r})\n"
        "import ostrobar\np = ostrobar.Pill()\nprint(p.t('Mail')); print(p.n({'one': 'in %1 minute', 'other': 'in %1 minutes'}, 1))\n")
    got = run(["python3", "-I", str(pill / "p2.py")], dict(base, OSTROBAR_LANG="sv")).stdout.splitlines()
    check("Pill.t / Pill.n through lang.py", got == ["Brev", "om 1 minut"], got)

    # the language as the user's config says when nothing passes one (and English if it's no file)
    (tmp / "config/ostrobar").mkdir(parents=True)
    (tmp / "config/ostrobar/config.json").write_text(json.dumps({"language": "de"}))
    got = run(["python3", "-I", "-c", f"import sys; sys.path.insert(0, {str(HERE / 'elements/scripts')!r})\n"
               "import lang; print(lang.current()); lang.use('../x'); print(lang.current())"], base).stdout.split()
    check("the config's language; a bad name → English", got == ["de", "en"], got)

# a shell script's text: lang.py say KEY [name=value] (pills/lockKey/install.sh), numbers as numbers
env = {"HOME": "/nonexistent", "PATH": "/usr/bin:/bin", "OSTROBAR_LANG": "sv"}
got = run(["python3", "-I", str(HERE / "elements/scripts/lang.py"), "say", "updates.notification.count", "count=3"], env).stdout.strip()
check("lang.py say: a pill's key, with a number", got == "3 uppdateringar", got)
got = run(["python3", "-I", str(HERE / "elements/scripts/lang.py"), "say", "lockKey.install.need_sudo"], env).stdout.strip()
check("lang.py say: lockKey's install text", got == "kör det med sudo", got)

# install.sh's own reader (bash, before python is there): its read_words, use_language and T as they are
sh = (HERE / "install.sh").read_text()
start = sh.index("declare -A WORDS=()")
part = sh[start:sh.index('\nfor a in "$@"; do', start)]
script = (f'HERE={str(HERE)!r}; lang=sv; TERM=xterm\n{part}\n'
          'T "bar.unknown_option_try_help" option=--x; echo\n'       # the language, a value filled in
          'T "bar.an_aur_helper"; echo\n'
          'WORDS=(); T "bar.an_aur_helper"; echo\n'                  # the language lacks it: English
          'T "bar.no_such_key"; echo\n'                              # nothing has it: the key
          'use_language sv; [ "${WORDS[an_aur_helper]}" = "${WORDS[an_aur_helper]#[0-9a-f][0-9a-f][0-9a-f][0-9a-f]}" ] && echo nohash\n')
got = run(["bash", "-c", script], env).stdout.splitlines()
sys.path.insert(0, str(HERE / "elements/scripts"))
import lang as langpy  # noqa: E402
sv = langpy.texts("bar", "sv")
check("install.sh's T: the language, English, else the key; no \"from\" mark as text",
      got == [sv["unknown_option_try_help"].replace("{option}", "--x"), sv["an_aur_helper"], "An AUR helper",
              "bar.no_such_key", "nohash"], got)

# a pill's Config.json words (its service's "gives"): its languages/<code>.json config.*, else the English
code = (f"import sys; sys.path.insert(0, {str(HERE / 'elements/scripts')!r})\n"
        "import lang; print(lang.pill_config_text('clock', 'gives', 'X')); print(lang.pill_config_text('clock', 'extra.none', 'English'))")
got = run(["python3", "-I", "-c", code], env).stdout.splitlines()
check("a pill's Config.json words in the language, else as given", got[:1] and got[0].startswith("Larm:") and got[1:] == ["English"], got)

code = (f"import sys; sys.path.insert(0, {str(HERE / 'commands')!r}); sys.path.insert(0, {str(HERE / 'elements/scripts')!r})\n"
        "import install; print(install.said('The lock screen (hyprlock)')); print(install.said('kitty'))")
got = run(["python3", "-I", "-c", code], env).stdout.splitlines()
check("the installer's journal: an older run's English said in the language", got == ["Låsskärmen (hyprlock)", "kitty"], got)

# no script reads the language files' text by itself, and no old two-language t("en", "sv") calls
own = []
for p in list(HERE.glob("pills/**/*.py")) + list(HERE.glob("elements/scripts/*.py")) + list(HERE.glob("commands/*.py")):
    if p.name == "lang.py":
        continue
    s = p.read_text(encoding="utf-8")
    if re.search(r"""(\.get\(|\[)\s*["']strings["']""", s):
        own.append(str(p.relative_to(HERE)))
    if re.search(r"""\bt\(\s*"[^"%]*",\s*"[^"%]*"\s*\)""", s):
        own.append(f"{p.relative_to(HERE)} (t with two texts)")
check("every script's text through lang.py", not own, ", ".join(own))

print(f"\n{'all passed' if not bad else f'{bad} failed'}")
sys.exit(1 if bad else 0)
