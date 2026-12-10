#!/usr/bin/env python3
"""The bar's Python scripts all take their text from elements/scripts/language.py: the pill's own
languages/<code>.json first, then the bar's, English for the rest; no script reads the language
files on its own.

    python3 tests/language_test.py      (exit 1 on a failure)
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

    # a pill of its own (run from where it is): its keys from its languages/, English where its
    # language lacks one, the bar's words as bar.*, a plural's form with the decimal mark; a text
    # that's no key as it is; an unknown key as the key
    pill = tmp / "mypill"
    (pill / "languages").mkdir(parents=True)
    (pill / "languages/en.json").write_text(json.dumps({"text": {
        "mail": "Mail", "only_en": "Only in English", "in_min": {"one": "in {count} minute", "other": "in {count} minutes"}}}))
    (pill / "languages/sv.json").write_text('{\n  // a pill of its own\n  "text": { "mail": "Brev", "only_en": "",'
                                            ' "in_min": { "one": "om {count} minut", "other": "om {count} minuter" } }\n}\n')
    (pill / "pill.py").write_text(
        f"import sys; sys.path.insert(0, {str(HERE / 'elements/scripts')!r})\n"
        "from language import tr\n"
        "for x in (tr('mypill.mail'), tr('mypill.only_en'), tr('bar.close'), tr('mypill.in_min', count=2.5),"
        " tr('mypill.in_min', count=1), tr('kitty'), tr('mypill.nope')): print(x)\n")
    got = run(["python3", "-I", str(pill / "pill.py")], dict(base, OSTROBAR_LANG="sv")).stdout.splitlines()
    check("a pill's own key", got[:1] == ["Brev"], got)
    check("English where its language lacks one", got[1:2] == ["Only in English"], got)
    check("the bar's word by bar.*", got[2:3] == ["Stäng"], got)
    check("a plural: its form, the decimal mark", got[3:5] == ["om 2,5 minuter", "om 1 minut"], got)
    check("no key: as it is; an unknown key: the key", got[5:] == ["kitty", "mypill.nope"], got)

    # a Python pill (ostrobar.Pill) the same way
    (pill / "p2.py").write_text(
        f"import sys; sys.path.insert(0, {str(HERE / 'elements/scripts')!r})\n"
        "import ostrobar\np = ostrobar.Pill()\nprint(p.t('mypill.mail')); print(p.t('mypill.in_min', count=1))\n")
    got = run(["python3", "-I", str(pill / "p2.py")], dict(base, OSTROBAR_LANG="sv")).stdout.splitlines()
    check("Pill.t through language.py", got == ["Brev", "om 1 minut"], got)

    # the text console can't show every script: a language with "console": false says English there
    code = f"import sys; sys.path.insert(0, {str(HERE / 'elements/scripts')!r})\nimport language; print(language.tr('bar.close'))"
    got = [run(["python3", "-I", "-c", code], dict(base, OSTROBAR_LANG="ja", TERM=t)).stdout.strip() for t in ("linux", "xterm")]
    check("the text console: English for a language it can't show", got[0] == "Close" and got[1] not in ("", "Close"), got)

    # the language as the user's config says when nothing passes one (and English if it's no file)
    (tmp / "config/ostrobar").mkdir(parents=True)
    (tmp / "config/ostrobar/config.json").write_text(json.dumps({"language": "de"}))
    got = run(["python3", "-I", "-c", f"import sys; sys.path.insert(0, {str(HERE / 'elements/scripts')!r})\n"
               "import language; print(language.current()); language.use('../x'); print(language.current())"], base).stdout.split()
    check("the config's language; a bad name → English", got == ["de", "en"], got)

# a shell script's text: language.py say KEY [name=value] (pills/lockKey/install.sh), numbers as numbers
env = {"HOME": "/nonexistent", "PATH": "/usr/bin:/bin", "OSTROBAR_LANG": "sv"}
got = run(["python3", "-I", str(HERE / "elements/scripts/language.py"), "say", "updates.notification.count", "count=3"], env).stdout.strip()
check("language.py say: a pill's key, with a number", got == "3 uppdateringar", got)
got = run(["python3", "-I", str(HERE / "elements/scripts/language.py"), "say", "lockKey.install.need_sudo"], env).stdout.strip()
check("language.py say: lockKey's install text", got == "kör det med sudo", got)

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
import language as langpy  # noqa: E402
sv = langpy.texts("bar", "sv")
check("install.sh's T: the language, English, else the key; no \"from\" mark as text",
      got == [sv["unknown_option_try_help"].replace("{option}", "--x"), sv["an_aur_helper"], "An AUR helper",
              "bar.no_such_key", "nohash"], got)

# a pill's Config.json words (its service's "gives"): its languages/<code>.json config.*, else the English
code = (f"import sys; sys.path.insert(0, {str(HERE / 'elements/scripts')!r})\n"
        "import language; print(language.pill_config_text('clock', 'gives', 'X')); print(language.pill_config_text('clock', 'extra.none', 'English'))")
got = run(["python3", "-I", "-c", code], env).stdout.splitlines()
check("a pill's Config.json words in the language, else as given", got[:1] and got[0].startswith("Larm:") and got[1:] == ["English"], got)

code = (f"import sys; sys.path.insert(0, {str(HERE / 'commands')!r}); sys.path.insert(0, {str(HERE / 'elements/scripts')!r})\n"
        "import install; print(install.said('The lock screen (hyprlock)')); print(install.said('kitty'))")
got = run(["python3", "-I", "-c", code], env).stdout.splitlines()
check("the installer's journal: an older run's English said in the language", got == ["Låsskärmen (hyprlock)", "kitty"], got)

# a pill's words (from its en.json, two words or more) never written out in its code: shown as they
# are, they'd stay English (agenda.py's "(no title)" did). Comments and a shell say's English for
# when python can't answer (say KEY "English") are fine.
import needs  # noqa: E402
written = []
for d in sorted((HERE / "pills").iterdir()):
    if not (d / "languages/en.json").exists():
        continue
    words = {v for v in needs.parse(d / "languages/en.json").get("text", {}).values() if isinstance(v, str) and " " in v.strip()}
    for f in [p for e in ("qml", "py", "js", "sh") for p in d.rglob(f"*.{e}")]:
        for line in f.read_text(encoding="utf-8").splitlines():
            code = re.split(r"(?:^|\s)(?://|#)", line, maxsplit=1)[0]
            code = re.sub(r'\bsay \w+ "[^"]*"', "", code)
            written += [f"{f.relative_to(HERE)}: {v}" for v in words if f'"{v}"' in code or f"'{v}'" in code]
check("no pill writes out its own words (they'd stay English)", not written, written)

# no script reads the language files' text by itself, and no old two-language t("en", "sv") calls
own = []
for p in list(HERE.glob("pills/**/*.py")) + list(HERE.glob("elements/scripts/*.py")) + list(HERE.glob("commands/*.py")):
    if p.name == "language.py":
        continue
    s = p.read_text(encoding="utf-8")
    if re.search(r"""(\.get\(|\[)\s*["']strings["']""", s):
        own.append(str(p.relative_to(HERE)))
    if re.search(r"""\bt\(\s*"[^"%]*",\s*"[^"%]*"\s*\)""", s):
        own.append(f"{p.relative_to(HERE)} (t with two texts)")
check("every script's text through language.py", not own, ", ".join(own))

print(f"\n{'all passed' if not bad else f'{bad} failed'}")
sys.exit(1 if bad else 0)
