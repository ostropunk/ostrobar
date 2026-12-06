#!/usr/bin/env python3
"""Check the translations in languages/ against the code.

    devtools/lang-check.py [code …]      every language file, or only these (e.g. sv)

For each language it lists:
  missing   text the code shows (L.t(text) in QML, self.t(text) in the Python scripts, tr(text) in the
            install helper and the setups, T text in install.sh) that the file
            doesn't translate yet: copy the printed lines into its "strings"
  empty     entries that are there but still "" (shown in English)
  unused    entries whose English isn't in the code any more: the text changed or went away

Text that reaches L.t through a variable (weather descriptions, power labels …) can't be seen
as a call, so an entry counts as used when its English appears anywhere in the code as a string;
the missing list therefore also takes such entries from the other languages' files.
Exit status 1 when anything is missing (for a check before a commit).
"""
import json
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "elements", "scripts"))
import needs  # noqa: E402  (the bar's JSON reader: needs.loads)

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LANG_DIR = os.path.join(ROOT, "languages")
STRING = r'"((?:[^"\\\n]|\\.)*)"'
CALLS = [re.compile(r"\bL\.t\(\s*" + STRING),                          # QML
         re.compile(r"\b(?:self|mail|pill)\.t\(\s*" + STRING),          # Python (pill.t: a Python pill), double quotes
         re.compile(r"\b(?:self|mail|pill)\.t\(\s*'((?:[^'\\\n]|\\.)*)'"),  # Python, single quotes
         re.compile(r"\btr\(\s*" + STRING),                            # the install helper, the setups (elements/scripts/lang.py)
         re.compile(r"\btr\(\s*'((?:[^'\\\n]|\\.)*)'"),
         re.compile(r"(?:^|[\s(])T\s+" + STRING, re.M),                # install.sh's T function
         re.compile(r"\bL\.n\(\s*\{[^}]*?\bother\s*:\s*" + STRING)]     # QML plurals: L.n with its forms' other text
# the plural forms each language's rule uses (elements/L.qml pluralOf); a plural entry needs all of them
FORMS = {"ja": {"other"}, "pl": {"one", "few", "many"}, "ro": {"one", "few", "other"}}


def unescape(s):
    try:
        return json.loads('"' + s + '"')
    except ValueError:
        return s

def code_files():
    for d, dirs, files in os.walk(ROOT):
        dirs[:] = [x for x in dirs if x not in (".git", "languages", "__pycache__", "tests", "demo")]
        for f in files:
            if f == "ostrobar.py":      # the Python pills' helper: its pill.t(…) are examples, not text
                continue
            if f.endswith(".qml") or f == "pill.py" or (f.endswith(".py") and (os.sep + "scripts" in d or d.endswith((os.sep + "commands", os.sep + "devtools", os.sep + "theming")))) \
                    or (f.endswith(".sh") and d == ROOT):
                yield os.path.join(d, f)


def main():
    called, literals = set(), set()
    for path in code_files():
        src = open(path, encoding="utf-8").read()
        for rx in CALLS:
            called.update(unescape(m) for m in rx.findall(src))
        literals.update(unescape(m) for m in re.findall(STRING, src))
        literals.update(unescape(m) for m in re.findall(r"'((?:[^'\\\n]|\\.)*)'", src))

    # the pills' descriptions in the install helper (their <Name>Config.json comment): looked up as they are
    sys.path.insert(0, os.path.join(ROOT, "commands"))
    import install
    for name in install.pill_names():
        d = install.describe(name, translate=False)
        if d:
            called.add(d)
            literals.add(d)
        # and what it gives as a service ("service": { "gives" }: the installer, ⚙)
        g = (needs.pill_config(name).get("service") or {}).get("gives")
        if g:
            called.add(g)
            literals.add(g)
        # and its extras, each a sentence ("extras": { "weather.now": "…" }: the installer, ⚙)
        for e in (needs.pill_config(name).get("extras") or {}).values():
            called.add(e)
            literals.add(e)

    literals |= called                  # a call is a use (install.sh's quotes inside $(T …) pair up oddly for the scan above)

    langs = {}
    for f in sorted(os.listdir(LANG_DIR)):
        if f.endswith(".json"):
            try:
                langs[f[:-5]] = needs.loads(open(os.path.join(LANG_DIR, f), encoding="utf-8").read())
            except ValueError as e:
                print(f"languages/{f}: not valid JSON: {e}")
    wanted = set(called)
    for spec in langs.values():
        wanted |= {k for k in spec.get("strings", {}) if k in literals}

    only = sys.argv[1:]
    missing_any = False
    for code, spec in langs.items():
        if only and code not in only:
            continue
        # a Python pill's own languages/<code>.json (pill.t looks there first) counts too
        own = {}
        for f in sorted(Path(ROOT, "pills").glob(f"*/languages/{code}.json")):
            try:
                own.update(needs.loads(f.read_text(encoding="utf-8")).get("strings", {}))
            except ValueError as e:
                print(f"{f.relative_to(ROOT)}: not valid JSON: {e}")
        strings = {**own, **spec.get("strings", {})}
        mine = spec.get("strings", {})
        if code == "en" and not mine:
            print(f"en ({spec.get('name', '')}): the code's own language, nothing to translate\n")
            continue
        missing = sorted(wanted - set(strings))
        empty = sorted(k for k, v in mine.items() if v == "")
        # a plural entry (an object of forms) with a form its language needs left out
        need = FORMS.get(code.split("_")[0], {"one", "other"})
        forms = sorted(f"{k}: {', '.join(sorted(need - set(v)))}" for k, v in mine.items() if isinstance(v, dict) and need - set(v))
        if forms:
            print(f"  {code}: plural forms missing: " + "; ".join(forms))
            missing_any = True
        unused = sorted(k for k in mine if k not in literals)
        missing_any |= bool(missing)
        print(f"{code} ({spec.get('name', '?')}): {len(mine)} entries (+{len(own)} in pills' own files), "
              f"{len(missing)} missing, {len(empty)} empty, {len(unused)} unused")
        if missing:
            print("  missing (add to \"strings\", then translate):")
            for k in missing:
                print(f"        {json.dumps(k, ensure_ascii=False)}: \"\",")
        if empty:
            print("  empty: " + ", ".join(json.dumps(k, ensure_ascii=False) for k in empty))
        if unused:
            print("  unused: " + ", ".join(json.dumps(k, ensure_ascii=False) for k in unused))
        print()
    sys.exit(1 if missing_any else 0)


if __name__ == "__main__":
    main()
